mod ui;
use anyhow::{Context, Result, bail};
use clap::{Args, CommandFactory, Parser, Subcommand};
use netdoctor::{
    demo,
    engine::{self, Job, Status},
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

fn seconds(v: &str, low: u64, high: u64) -> std::result::Result<u64, String> {
    let scale = match v.as_bytes().last() {
        Some(b's') => 1,
        Some(b'm') => 60,
        Some(b'h') => 3600,
        Some(b'd') => 86400,
        _ => return Err("Unité attendue : s, m, h ou d".into()),
    };
    let digits = &v[..v.len() - 1];
    let n = digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale));
    n.filter(|n| (low..=high).contains(n))
        .ok_or_else(|| format!("Durée attendue entre {low} et {high} secondes"))
}

fn monitor_duration(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 1, 604800)
}

fn history_duration(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 1, 315360000)
}

fn interval(v: &str) -> std::result::Result<u64, String> {
    seconds(v, 10, 86400)
}

struct App {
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
        report::export(s, fmt, &file, e.sha256)?;
        println!("Fichier créé\n{}", file.display());
        if e.sha256 {
            println!("Empreinte enregistrée dans le fichier .sha256 voisin.")
        }
        Ok(())
    }

    async fn execute(&self, action: Action) -> Result<()> {
        match action {
            Action::Config { init } => {
                let p = self.dir.join("config.toml");
                if init {
                    use std::io::Write;
                    std::fs::create_dir_all(&self.dir)?;
                    std::fs::File::create_new(&p)
                        .context("Fichier déjà présent ou dossier inaccessible")?
                        .write_all(DEFAULTS.as_bytes())?;
                }
                println!(
                    "{}\n{}",
                    p.display(),
                    toml::to_string_pretty(&self.config()?)?
                );
                println!("Les champs operator et plan sont repris dans le PDF et le JSON.");
            }
            Action::Demo { export } => {
                let s = demo::fixture()?;
                ui::summary(&s, self.color, !self.interactive);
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
                    println!("Session {id} supprimée. Les exports sont conservés.");
                } else if let Some(id) = session {
                    ui::summary(&db.load(Some(id))?, self.color, !self.interactive);
                } else {
                    let rows = db.history(last.map_or(0, |v| now() - v as i64 * 1000))?;
                    if rows.is_empty() {
                        println!("Aucune session pour cette période.")
                    } else {
                        ui::list(&rows);
                        if self.interactive {
                            println!("Pour un PDF, tapez 7 ou 11, puis le numéro du test.");
                        } else {
                            println!("Détail : netdoctor history --session ID");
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
            _ => bail!("Commande sans mesure"),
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
                            &format!("Session #{id}   /   {}   /   {}", meta.mode, meta.interface),
                        );
                        if job == Job::Local {
                            println!("Passerelle IPv4 uniquement. Aucune sonde Internet.");
                        } else if job == Job::Trace {
                            println!(
                                "Trace vers Google Public DNS. Au plus 20 sauts, adresses masquées."
                            );
                        } else {
                            println!("Références publiques anycast : Cloudflare et Google.");
                        }
                        println!("Ctrl+C pour arrêter et conserver les séries terminées.");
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
                                x.detail,
                                netdoctor::analysis::value(x.ms)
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
                                            "indisponible"
                                        } else {
                                            "échec"
                                        }
                                    ),
                                })
                                .collect();
                            println!(
                                "{}  {}   au moins une réponse {}/{}   +{} s",
                                stamp(r.at_ms + i64::from(meta.offset_s) * 1000),
                                times.join(" / "),
                                tracker.ok,
                                tracker.seen,
                                elapsed
                            );
                        } else {
                            println!("  Série {done}/{total} enregistrée");
                        }
                    }
                },
            )
            .await?;
        println!("Session #{id} {state}.");
        if db.has_rounds(id)? {
            if (!matches!(job, Job::Monitor { .. }) || self.interactive)
                && state == "terminée"
                && job != Job::Trace
            {
                ui::summary(&db.load(Some(id))?, self.color, !self.interactive);
            }
            if self.interactive {
                println!(
                    "Pour le rapport complet, tapez 7 puis {id}. Pour le résumé, tapez 11 puis {id}."
                );
            } else {
                println!("Rapport : netdoctor report --session {id} --pdf");
            }
        } else {
            println!("Aucune série complète. La session reste visible dans l’historique.");
        }
        Ok(())
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    if cli.command.is_none() && !terminal {
        Cli::command().print_help()?;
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
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("Tokio");
    let result = runtime.block_on(run());
    // Do not wait indefinitely on an OS resolver after the user-facing timeout.
    runtime.shutdown_timeout(Duration::from_millis(200));
    if let Err(e) = result {
        eprintln!("Erreur : {e:#}");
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
        Cli::command().debug_assert();
        assert_eq!(monitor_duration("7d").unwrap(), 604800);
        assert!(monitor_duration("9999999999999999999h").is_err());
        assert!(interval("9s").is_err());
        assert!(interval("é").is_err());
        assert!(Cli::try_parse_from(["netdoctor", "history", "--delete", "2"]).is_err());
        assert!(Cli::try_parse_from(["netdoctor", "report", "--csv", "--pdf"]).is_err());
    }
}
