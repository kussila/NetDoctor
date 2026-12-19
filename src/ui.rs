use super::{Action, App, Export, monitor_duration};
use anyhow::{Context, Result};
use netdoctor::{analysis::analyze_in, language::Language, localized, model::*};
use std::io::{self, Write};

pub fn heading(color: bool, title: &str) {
    if color {
        println!("\n\x1b[1;36m{title}\x1b[0m")
    } else {
        println!("\n{title}")
    }
}

pub fn summary(s: &Session, color: bool, details: bool, lang: Language) {
    let a = analyze_in(s, lang);
    if s.meta.mode == "demo" {
        heading(
            color,
            lang.text(
                "DÉMONSTRATION HORS LIGNE   /   DONNÉES FICTIVES",
                "OFFLINE EXAMPLE   /   SIMULATED DATA",
            ),
        )
    }
    heading(
        color,
        &format!(
            "NetDoctor  {}    {}   /   {}",
            s.meta.program,
            netdoctor::summary::span_in(s, lang),
            lang.label(&s.meta.interface)
        ),
    );
    let overview = netdoctor::summary::Summary::in_language(s, &a, lang);
    heading(color, &overview.headline);
    println!(
        "{}",
        localized!(
            lang,
            "{}\n{}\n\nÀ faire\n{}",
            "{}\n{}\n\nNext steps\n{}",
            overview.lead,
            overview.location,
            overview.action
        )
    );
    if let Some(text) = overview.share {
        heading(
            color,
            lang.text("À signaler à votre opérateur", "What to tell your provider"),
        );
        println!("{text}");
    }
    if !details {
        for g in a.failed_checks() {
            println!(
                "{}",
                localized!(
                    lang,
                    "Test en échec • {} vers {} • 0 réussite sur {} essais",
                    "Failed check • {} to {} • 0 of {} attempts succeeded",
                    lang.label(g.method.label()),
                    lang.label(&g.target),
                    g.sent
                )
            );
        }
        return;
    }
    if !a.groups.is_empty() {
        heading(color, lang.text("Mesures détaillées", "Detailed readings"));
        println!(
            "{:<14}{:<15}{:>12}{:>10}{:>9}{:>10}",
            lang.text("Protocole", "Protocol"),
            lang.text("Cible", "Target"),
            "OK / tests",
            lang.text("Moy. ms", "Avg. ms"),
            lang.text("Échec %", "Fail %"),
            lang.text("Gigue ms", "Jitter ms")
        );
        for g in &a.groups {
            println!(
                "{:<14}{:<15}{:>12}{:>10}{:>9}{:>10}",
                lang.label(g.method.label()),
                lang.label(&g.target),
                format!("{}/{}", g.success, g.sent),
                lang.value(g.mean),
                lang.value(g.errors_pct),
                lang.value(g.jitter)
            );
            if let Some(reason) = s
                .rounds
                .iter()
                .flat_map(|r| &r.samples)
                .find(|x| x.method == g.method && x.target == g.target && !x.outcome.success())
            {
                if g.unavailable > 0 {
                    println!(
                        "{}",
                        localized!(
                            lang,
                            "     {} • {} test(s) indisponible(s)",
                            "     {} • {} unavailable",
                            lang.label(&reason.detail),
                            g.unavailable
                        )
                    );
                } else {
                    println!("     {}", lang.label(&reason.detail));
                }
            }
        }
    }
    if s.meta.mode == "trace" {
        for sample in s.rounds.iter().flat_map(|r| &r.samples) {
            println!(
                "{}",
                localized!(
                    lang,
                    "Saut {:>2}    {:<28}  {} ms",
                    "Hop {:>2}    {:<28}  {} ms",
                    sample.ttl.unwrap_or(0),
                    lang.label(&sample.detail),
                    lang.value(sample.ms)
                )
            );
        }
    }
    println!(
        "{}",
        lang.text(
            "\nAlgérie et international : non évalués (aucune cible géolocalisée validée).",
            "\nNo regional comparison is available. No locations have been verified."
        )
    );
    if let Some(v) = a.availability() {
        println!(
            "{}",
            localized!(
                lang,
                "Réponse TCP v4 sur au moins un service : {v:.1} % ({}/{} séries).",
                "At least one TCP v4 service responded in {v:.1}% of checks ({} of {}).",
                a.tcp_ok,
                a.tcp_rounds
            )
        );
    }
    if s.meta.interval_s.is_some() {
        println!(
            "{}",
            localized!(
                lang,
                "Incidents TCP répétés : {}. Intervalles non observés : {}.",
                "Repeated TCP incidents — {}. Gaps in readings — {}.",
                a.incidents(),
                a.events.len() - a.incidents()
            )
        );
    }
    if s.meta.mode == "dns" || s.meta.mode == "check --full" {
        println!(
            "{}",
            lang.text(
                "Le cache et la méthode de résolution influencent les résultats DNS.",
                "Caching and lookup methods affect DNS results."
            )
        );
    }
    heading(
        color,
        lang.text("Interprétation indicative", "Interpreting the results"),
    );
    for n in &a.notes {
        println!("  • {n}")
    }
}

fn read(label: &str) -> Result<Option<String>> {
    print!("{label} ");
    io::stdout().flush()?;
    let mut v = String::new();
    if io::stdin().read_line(&mut v)? == 0 {
        return Ok(None);
    }
    Ok(Some(v.trim().into()))
}

fn select(v: &str, lang: Language) -> Result<Action> {
    Ok(match v {
        "1" => Action::Check {
            full: false,
            local: false,
        },
        "2" => Action::Check {
            full: true,
            local: false,
        },
        "3" => Action::Dns,
        "4" => Action::Trace,
        "5" => {
            let d = read(lang.text(
                "Durée (ex. 30m, 1h, 24h, 7d) [1h]",
                "Duration (e.g. 30m, 1h, 24h, 7d) [1h]",
            ))?
            .context(lang.text("Saisie interrompue", "Input cancelled"))?;
            let duration = monitor_duration(if d.is_empty() { "1h" } else { &d })
                .map_err(anyhow::Error::msg)?;
            Action::Monitor {
                duration,
                interval: None,
            }
        }
        "6" => Action::History {
            last: None,
            session: None,
            delete: None,
            yes: false,
        },
        "8" => Action::Config { init: false },
        "9" => Action::Demo {
            export: Export::default(),
        },
        "10" => Action::Check {
            full: false,
            local: true,
        },
        _ => anyhow::bail!("{}", lang.text("Choix inconnu", "Unknown choice")),
    })
}
type Entry = (i64, Meta, String, i64);

fn started(m: &Meta) -> String {
    stamp(m.started_ms.saturating_add(i64::from(m.offset_s) * 1000))
}

pub fn list(rows: &[Entry], lang: Language) {
    println!(
        "{}",
        lang.text(
            "   N°   Début du test          Test                     Relevés   État",
            "   No.  Start time             Test                  Readings   Status"
        )
    );
    for (id, m, state, count) in rows {
        let time = started(m);
        let state = lang.label(state);
        let zone = if m.offset_s == 0 { " UTC" } else { "" };
        println!(
            "{id:>5}   {time}    {:<23}  {count:>5}   {state}{zone}",
            lang.test_name(&m.mode)
        );
    }
}

fn pick_session(
    rows: &[Entry],
    lang: Language,
    mut ask: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<Option<i64>> {
    if rows.is_empty() {
        println!(
            "{}",
            lang.text(
                "Aucun test enregistré avec des mesures. Choisissez 1 pour un diagnostic rapide.",
                "No tests with readings yet. Choose 1 for a quick check."
            )
        );
        return Ok(None);
    }
    list(rows, lang);
    loop {
        let Some(input) = ask(&localized!(
            lang,
            "Numéro du test (colonne N°) • Entrée = {} • 0 = retour >",
            "Test number • Enter = {} • 0 = back >",
            rows[0].0
        ))?
        else {
            return Ok(None);
        };
        match input.as_str() {
            "0" => return Ok(None),
            "" => return Ok(Some(rows[0].0)),
            _ => (),
        }
        if let Ok(id) = input.parse::<i64>()
            && rows.iter().any(|r| r.0 == id)
        {
            return Ok(Some(id));
        }
        let day = ["%Y-%m-%d", "%d/%m/%Y"]
            .into_iter()
            .find_map(|fmt| chrono::NaiveDate::parse_from_str(&input, fmt).ok());
        if let Some(date) = day {
            let ids = rows
                .iter()
                .filter(|r| started(&r.1).starts_with(&date.to_string()))
                .map(|r| r.0.to_string())
                .collect::<Vec<_>>();
            if ids.is_empty() {
                println!(
                    "{}",
                    lang.text(
                        "Aucun test enregistré à cette date. Choisissez un numéro de la liste.",
                        "No tests on this date. Choose a number from the list."
                    )
                );
            } else {
                println!(
                    "{}",
                    localized!(
                        lang,
                        "Pour le {}, tapez un de ces numéros puis Entrée – {}",
                        "Tests on {} — enter one of these numbers and press Enter – {}",
                        date.format(lang.text("%d/%m/%Y", "%Y-%m-%d")),
                        ids.join(", ")
                    )
                );
            }
        } else {
            println!(
                "{}",
                lang.text(
                    "Ce numéro ne figure pas dans la liste. Choisissez le numéro à gauche du test souhaité.",
                    "This number is not on the list. Enter the number to the left of the test you want.",
                )
            );
        }
    }
}

fn choose_report(app: &App, summary: bool) -> Result<Option<Action>> {
    let lang = app.language;
    let mut rows = app.db()?.history(0)?;
    rows.retain(|r| r.3 > 0);
    heading(
        app.color,
        if summary {
            lang.text(
                "Quel test voulez-vous résumer en une page ?",
                "Which test would you like to summarize on one page?",
            )
        } else {
            lang.text(
                "Quel test voulez-vous exporter en quatre pages ?",
                "Which test would you like to export as a four-page PDF?",
            )
        },
    );
    Ok(pick_session(&rows, lang, read)?.map(|id| Action::Report {
        session: Some(id),
        export: Export {
            summary,
            ..Export::default()
        },
    }))
}

pub async fn menu(app: &App) -> Result<()> {
    let lang = app.language;
    let mut pending = None;
    loop {
        let choice = if let Some(choice) = pending.take() {
            choice
        } else {
            heading(
                app.color,
                &localized!(
                    lang,
                    "NetDoctor   /   v{VERSION}      Diagnostic de connexion",
                    "NetDoctor   /   v{VERSION}      Connection diagnostics"
                ),
            );
            println!(
                "{}",
                lang.text(
                    "
  1   Diagnostic rapide           6   Historique local
  2   Diagnostic approfondi       7   Rapport PDF complet
  3   Comparer les DNS            8   Paramètres et dossier
  4   Examiner le trajet          9   Démo PDF hors ligne
  5   Surveillance               10   Tester la box seule
                                 11   PDF résumé sur une page

  0   Quitter

Les choix 1 à 5 utilisent des services publics de Google ou Cloudflare.
Aucune télémétrie. Les résultats restent sur cet ordinateur.\n",
                    "
  1   Quick check                6   Local history
  2   Detailed check             7   Full PDF report
  3   Compare DNS                8   Settings and data folder
  4   Trace route                9   Offline PDF example
  5   Monitor connection        10   Router only
                                11   One-page PDF summary

  0   Exit

Options 1 to 5 contact public services run by Google or Cloudflare.
No telemetry. Results stay on this computer.\n"
                )
            );
            let Some(choice) = read(lang.text("Votre choix >", "Your choice >"))? else {
                break;
            };
            choice
        };
        let action = match choice.as_str() {
            "0" => break,
            "7" | "11" => choose_report(app, choice == "11"),
            _ => select(&choice, lang).map(Some),
        };
        let result = match action {
            Ok(Some(a)) => app.execute(a).await,
            Ok(None) => continue,
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            eprintln!("{}", lang.error(&e))
        }
        let Some(next) = read(lang.text(
            "\nEntrée pour revenir au menu ou tapez un autre choix >",
            "\nPress Enter to return to the menu or enter another choice >",
        ))?
        else {
            break;
        };
        if !next.is_empty() {
            pending = Some(next);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(inputs: &[&str]) -> Option<i64> {
        let meta = netdoctor::demo::fixture().unwrap().meta;
        let rows = vec![
            (5, meta.clone(), "terminée".into(), 3),
            (4, meta, "terminée".into(), 60),
        ];
        let mut it = inputs.iter();
        pick_session(&rows, Language::Fr, |_| {
            Ok(it.next().map(|v| v.to_string()))
        })
        .unwrap()
    }

    #[test]
    fn date_or_unknown_number_prompts_again() {
        assert_eq!(choice(&["2026-12-18", "11", "4"]), Some(4));
        assert_eq!(choice(&["18/12/2026", "4"]), Some(4));
    }

    #[test]
    fn latest_visible_test_or_cancel() {
        assert_eq!(choice(&[""]), Some(5));
        assert_eq!(choice(&["0"]), None);
        assert_eq!(choice(&[]), None);
        assert_eq!(
            pick_session(&[], Language::Fr, |_| panic!("no prompt")).unwrap(),
            None
        );
    }
}
