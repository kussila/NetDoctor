mod ui;
use anyhow::{Context, Result, bail};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use netdoctor::{
    demo,
    engine::{self, Job, Status},
    language::Language,
    localized,
    model::*,
    platform,
    report::{self, Format},
    storage::Store,
};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    time::Duration,
};

#[derive(Parser)]
#[command(
    name = "netdoctor",
    version,
    about = "NetDoctor • Diagnostic de connexion et rapports locaux",
    after_help = "Sans argument, le menu s’ouvre dans un terminal interactif.\nExemple hors ligne : netdoctor demo --pdf --out exemple.pdf"
)]
struct Cli {
    /// Langue de la console et des PDF / Language for the console and PDFs
    #[arg(long, global = true, value_enum)]
    lang: Option<Language>,
    /// Dossier de configuration, historique et exports
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Désactiver les couleurs du terminal
    #[arg(long, global = true)]
    no_color: bool,
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Diagnostic rapide, approfondi ou limité à la passerelle
    Check {
        #[arg(long, conflicts_with = "local")]
        full: bool,
        #[arg(long)]
        local: bool,
    },
    /// Mesurer les réponses ICMP IPv4 sous Windows
    Ping {
        #[arg(long,default_value_t=5,value_parser=clap::value_parser!(u8).range(1..=20))]
        count: u8,
    },
    /// Comparer la résolution système à deux services publics
    Dns,
    /// Suivre les sauts vers Google Public DNS sous Windows
    Trace,
    /// Surveiller la connexion au premier plan, Ctrl+C pour arrêter
    Monitor {
        /// De 1 s à 7 j, par exemple 30m, 6h ou 1d
        #[arg(long,default_value="1h",value_parser=monitor_duration)]
        duration: u64,
        /// De 10 s à 24 h, par défaut 30 s
        #[arg(long,value_parser=interval)]
        interval: Option<u64>,
    },
    /// Lister les sessions, afficher une session ou la supprimer
    History {
        #[arg(long,value_parser=history_duration,conflicts_with_all=["session","delete"])]
        last: Option<u64>,
        #[arg(long, conflicts_with = "delete")]
        session: Option<i64>,
        #[arg(long, requires = "yes")]
        delete: Option<i64>,
        #[arg(long, requires = "delete")]
        yes: bool,
    },
    /// Exporter une session, par défaut la dernière avec des mesures
    Report {
        #[arg(long)]
        session: Option<i64>,
        #[command(flatten)]
        export: Export,
    },
    /// Générer un exemple fictif hors ligne, sans modifier l’historique
    Demo {
        #[command(flatten)]
        export: Export,
    },
    /// Afficher les réglages ou créer le fichier TOML
    Config {
        #[arg(long)]
        init: bool,
    },
}

#[derive(Args, Default)]
struct Export {
    /// Rapport A4 de quatre pages (format par défaut)
    #[arg(long,conflicts_with_all=["csv","json"])]
    pdf: bool,
    /// Exporter uniquement la première page, à partager
    #[arg(long,conflicts_with_all=["csv","json"])]
    summary: bool,
    #[arg(long, conflicts_with = "json")]
    csv: bool,
    #[arg(long)]
    json: bool,
    /// Chemin du fichier, sans écrasement
    #[arg(long)]
    out: Option<PathBuf>,
    /// Créer également une empreinte SHA-256
    #[arg(long)]
    sha256: bool,
}

fn seconds(v: &str, low: u64, high: u64, lang: Language) -> std::result::Result<u64, String> {
    let scale = match v.as_bytes().last() {
        Some(b's') => 1,
        Some(b'm') => 60,
        Some(b'h') => 3600,
        Some(b'd') => 86400,
        _ => {
            return Err(lang
                .text(
                    "Unité attendue : s, m, h ou d",
                    "Use s, m, h or d as the time unit",
                )
                .into());
        }
    };
    let digits = &v[..v.len() - 1];
    let n = digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale));
    n.filter(|n| (low..=high).contains(n)).ok_or_else(|| {
        localized!(
            lang,
            "Durée attendue entre {low} et {high} secondes",
            "Enter a duration between {low} and {high} seconds"
        )
    })
}

fn monitor_duration(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 1, 604800, Language::Fr)
}

fn history_duration(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 1, 315360000, Language::Fr)
}

fn interval(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 10, 86400, Language::Fr)
}

struct App {
    language: Language,
    interactive: bool,
    dir: PathBuf,
    color: bool,
}

impl App {
    fn db(&self) -> Result<Store> {
        engine::database(&self.dir)
    }

    fn config(&self) -> Result<Settings> {
        engine::config(&self.dir)
    }

    fn export(&self, s: &Session, e: Export) -> Result<()> {
        let lang = self.language;
        let fmt = if e.summary {
            Format::Summary
        } else if e.csv {
            Format::Csv
        } else if e.json {
            Format::Json
        } else {
            Format::Pdf
        };
        let file = e.out.unwrap_or_else(|| {
            self.dir.join("exports").join(format!(
                "netdoctor-{}-{}.{}",
                s.id,
                now(),
                fmt.extension()
            ))
        });
        report::export_in(s, fmt, &file, e.sha256, lang)?;
        println!(
            "{}",
            localized!(lang, "Fichier créé\n{}", "File saved\n{}", file.display())
        );
        if e.sha256 {
            println!(
                "{}",
                lang.text(
                    "Empreinte enregistrée dans le fichier .sha256 voisin.",
                    "A SHA-256 checksum was saved next to the file."
                )
            )
        }
        Ok(())
    }

    async fn execute(&self, action: Action) -> Result<()> {
        let lang = self.language;
        match action {
            Action::Config { init } => {
                let p = self.dir.join("config.toml");
                if init {
                    use std::io::Write;
                    std::fs::create_dir_all(&self.dir)?;
                    std::fs::File::create_new(&p)
                        .context(lang.text(
                            "Fichier déjà présent ou dossier inaccessible",
                            "The file already exists or the folder is inaccessible",
                        ))?
                        .write_all(DEFAULTS.as_bytes())?;
                }
                println!(
                    "{}\n{}",
                    p.display(),
                    toml::to_string_pretty(&self.config()?)?
                );
                println!(
                    "{}",
                    lang.text(
                        "Les champs operator et plan sont repris dans le PDF et le JSON.",
                        "The operator and plan fields appear in PDF and JSON exports."
                    )
                );
            }
            Action::Demo { export } => {
                let s = demo::fixture()?;
                ui::summary(&s, self.color, !self.interactive, lang);
                self.export(&s, export)?;
            }
            Action::History {
                session,
                delete,
                last,
                ..
            } => {
                let db = self.db()?;
                if let Some(id) = delete {
                    db.delete(id)?;
                    println!(
                        "{}",
                        localized!(
                            lang,
                            "Session {id} supprimée. Les exports sont conservés.",
                            "Session {id} deleted. Existing exports have been kept."
                        )
                    );
                } else if let Some(id) = session {
                    ui::summary(&db.load(Some(id))?, self.color, !self.interactive, lang);
                } else {
                    let rows = db.history(last.map_or(0, |v| now() - v as i64 * 1000))?;
                    if rows.is_empty() {
                        println!(
                            "{}",
                            lang.text(
                                "Aucune session pour cette période.",
                                "No sessions for this period."
                            )
                        )
                    } else {
                        ui::list(&rows, lang);
                        if self.interactive {
                            println!(
                                "{}",
                                lang.text(
                                    "Pour un PDF, tapez 7 ou 11, puis le numéro du test.",
                                    "To create a PDF, choose 7 or 11 and enter the test number."
                                )
                            );
                        } else {
                            println!(
                                "{}",
                                lang.text(
                                    "Détail : netdoctor history --session ID",
                                    "For details, run netdoctor history --session ID"
                                )
                            );
                        }
                    }
                }
            }
            Action::Report { session, export } => {
                self.export(&self.db()?.load(session)?, export)?
            }
            action => self.measure(action).await?,
        }
        Ok(())
    }

    async fn measure(&self, action: Action) -> Result<()> {
        let lang = self.language;
        let settings = self.config()?;
        let job = match action {
            Action::Check { local: true, .. } => Job::Local,
            Action::Check { full: true, .. } => Job::Full,
            Action::Check { .. } => Job::Quick,
            Action::Ping { count } => Job::Ping(count),
            Action::Dns => Job::Dns,
            Action::Trace => Job::Trace,
            Action::Monitor { duration, interval } => Job::Monitor {
                duration,
                interval: interval.unwrap_or(settings.interval_s),
            },
            _ => bail!(
                "{}",
                lang.text(
                    "Commande sans mesure",
                    "This command does not take measurements"
                )
            ),
        };
        let db = self.db()?;
        let (id, state) =
            engine::run(
                &db,
                settings,
                job,
                tokio::signal::ctrl_c(),
                |update| match update {
                    Status::Started(id, meta) => {
                        ui::heading(
                            self.color,
                            &format!(
                                "Session #{id}   /   {}   /   {}",
                                meta.mode,
                                lang.label(&meta.interface)
                            ),
                        );
                        let scope = match job {
                        Job::Local => lang.text(
                            "Passerelle IPv4 uniquement. Aucune sonde Internet.",
                            "IPv4 gateway only. No internet probes.",
                        ),
                        Job::Trace => lang.text(
                            "Trace vers Google Public DNS. Au plus 20 sauts, adresses masquées.",
                            "Route to Google Public DNS. Up to 20 hops, with addresses hidden.",
                        ),
                        _ => lang.text(
                            "Références publiques anycast : Cloudflare et Google.",
                            "Public anycast targets include Cloudflare and Google.",
                        ),
                    };
                        let stop = lang.text(
                            "Ctrl+C pour arrêter et conserver les séries terminées.",
                            "Press Ctrl+C to stop and keep completed checks.",
                        );
                        println!("{scope}\n{stop}");
                    }
                    Status::Saved {
                        round: r,
                        total,
                        done,
                        elapsed,
                        tracker,
                        meta,
                    } => {
                        if job == Job::Trace {
                            let x = &r.samples[0];
                            println!(
                                "{:>2}  {:<30}  {} ms",
                                done,
                                lang.label(&x.detail),
                                lang.value(x.ms)
                            );
                        } else if matches!(job, Job::Monitor { .. }) {
                            let times: Vec<_> = r
                                .samples
                                .iter()
                                .filter(|s| s.method == Method::Tcp4)
                                .map(|s| match s.ms {
                                    Some(ms) => format!("{} {ms:.1} ms", s.target),
                                    None => format!(
                                        "{} {}",
                                        s.target,
                                        if s.outcome == Outcome::Unavailable {
                                            lang.text("indisponible", "unavailable")
                                        } else {
                                            lang.text("échec", "failed")
                                        }
                                    ),
                                })
                                .collect();
                            println!(
                                "{}",
                                localized!(
                                    lang,
                                    "{}  {}   au moins une réponse {}/{}   +{} s",
                                    "{}  {}   at least one reply {}/{}   +{} s",
                                    stamp(r.at_ms + i64::from(meta.offset_s) * 1000),
                                    times.join(" / "),
                                    tracker.ok,
                                    tracker.seen,
                                    elapsed
                                )
                            );
                        } else {
                            println!(
                                "{}",
                                localized!(
                                    lang,
                                    "  Série {done}/{total} enregistrée",
                                    "  Check {done}/{total} saved"
                                )
                            );
                        }
                    }
                },
            )
            .await?;
        println!("Session #{id} {}.", lang.label(state));
        if db.has_rounds(id)? {
            if (!matches!(job, Job::Monitor { .. }) || self.interactive)
                && state == "terminée"
                && job != Job::Trace
            {
                ui::summary(&db.load(Some(id))?, self.color, !self.interactive, lang);
            }
            if self.interactive {
                println!(
                    "{}",
                    localized!(
                        lang,
                        "Pour le rapport complet, tapez 7 puis {id}. Pour le résumé, tapez 11 puis {id}.",
                        "For the full report, enter 7 then {id}. For a summary, enter 11 then {id}."
                    )
                );
            } else {
                println!(
                    "{}",
                    localized!(
                        lang,
                        "Rapport : netdoctor report --session {id} --pdf",
                        "For a report, run netdoctor report --session {id} --pdf"
                    )
                );
            }
        } else {
            println!(
                "{}",
                lang.text(
                    "Aucune série complète. La session reste visible dans l’historique.",
                    "No complete readings. The session is still listed in the history."
                )
            );
        }
        Ok(())
    }
}

fn english_arg(arg: clap::Arg) -> clap::Arg {
    let arg = match arg.get_id().as_str() {
        "duration" => arg.value_parser(|v: &str| seconds(v, 1, 604800, Language::En)),
        "interval" => arg.value_parser(|v: &str| seconds(v, 10, 86400, Language::En)),
        "last" => arg.value_parser(|v: &str| seconds(v, 1, 315360000, Language::En)),
        _ => arg,
    };
    let help = match arg.get_id().as_str() {
        "data_dir" => "Folder for settings, history and exports",
        "no_color" => "Disable terminal colors",
        "lang" => "Language for the console and PDF reports",
        "duration" => "From 1 second to 7 days, e.g. 30m, 6h or 1d",
        "interval" => "From 10 seconds to 24 hours. Defaults to 30s",
        "pdf" => "Full four-page A4 report (default)",
        "summary" => "Export just the one-page summary",
        "out" => "Output file. Existing files are never overwritten",
        "sha256" => "Also save a SHA-256 checksum",
        _ => return arg,
    };
    arg.help(help)
}

fn command(lang: Language) -> clap::Command {
    let command = Cli::command();
    if lang == Language::Fr {
        return command;
    }
    let example = "Run without arguments for the interactive menu.\nTry an offline example with netdoctor --lang en demo --out example.pdf";
    command
        .about("NetDoctor • Connection diagnostics and local reports")
        .after_help(example)
        .mut_args(english_arg)
        .mut_subcommands(|cmd| {
            let description = match cmd.get_name() {
                "check" => "Quick, detailed or router-only check",
                "ping" => "Measure IPv4 ICMP replies on Windows",
                "dns" => "Compare system DNS with two public resolvers",
                "trace" => "Trace the route to Google Public DNS on Windows",
                "monitor" => "Monitor your connection until the time is up or you press Ctrl+C",
                "history" => "List, inspect or delete saved sessions",
                "report" => "Export a session. Defaults to the latest one with readings",
                "demo" => "Create an offline example without changing your history",
                "config" => "Show settings or create a TOML configuration file",
                _ => return cmd,
            };
            cmd.about(description).mut_args(english_arg)
        })
}

// Clap handles --help before returning its parsed arguments.
fn help_language(args: &[std::ffi::OsString]) -> Language {
    let mut dir = None;
    let mut it = args.iter().skip(1);
    while let Some(arg) = it.next() {
        if arg == "--" {
            break;
        }
        if arg == "--data-dir" {
            dir = it.next().map(PathBuf::from);
            continue;
        }
        let Some(arg) = arg.to_str() else { continue };
        if let Some(d) = arg.strip_prefix("--data-dir=") {
            dir = Some(PathBuf::from(d));
            continue;
        }
        let code = if arg == "--lang" {
            it.next().and_then(|v| v.to_str())
        } else {
            arg.strip_prefix("--lang=")
        };
        match code {
            Some("en") => return Language::En,
            Some("fr") => return Language::Fr,
            _ => {}
        }
    }
    dir.or_else(|| engine::data_root().ok())
        .map_or_else(Language::default, |p| Language::load(&p))
}

async fn run(cli: Cli, lang: Language) -> Result<()> {
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    if cli.command.is_none() && !terminal {
        command(lang).print_help()?;
        println!();
        return Ok(());
    }
    let dir = match cli.data_dir {
        Some(v) => v,
        None => engine::data_root()?,
    };
    let color = io::stdout().is_terminal()
        && !cli.no_color
        && std::env::var_os("NO_COLOR").is_none()
        && platform::enable_color();
    let app = App {
        language: lang,
        dir,
        color,
        interactive: cli.command.is_none(),
    };
    match cli.command {
        Some(action) => app.execute(action).await,
        None => ui::menu(&app).await,
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let lang = help_language(&args);
    let mut matches = command(lang).get_matches_from(args);
    let cli = Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|e| e.exit());
    let lang = cli.lang.unwrap_or(lang);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("Tokio");
    let result = runtime.block_on(run(cli, lang));
    // Do not wait indefinitely on an OS resolver after the user-facing timeout.
    runtime.shutdown_timeout(Duration::from_millis(200));
    if let Err(e) = result {
        eprintln!("{}", lang.error(&e));
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_cli() {
        command(Language::Fr).debug_assert();
        command(Language::En).debug_assert();
        assert_eq!(monitor_duration("7d").unwrap(), 604800);
        assert!(monitor_duration("9999999999999999999h").is_err());
        assert!(interval("9s").is_err());
        assert!(interval("é").is_err());
        assert!(Cli::try_parse_from(["netdoctor", "history", "--delete", "2"]).is_err());
        assert!(Cli::try_parse_from(["netdoctor", "report", "--csv", "--pdf"]).is_err());
    }
}
