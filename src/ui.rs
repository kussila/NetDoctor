use super::{Action, App, Export, monitor_duration};
use anyhow::{Context, Result};
use netdoctor::{
    analysis::{analyze, value},
    model::*,
};
use std::io::{self, Write};

pub fn heading(color: bool, title: &str) {
    if color {
        println!("\n\x1b[1;36m{title}\x1b[0m")
    } else {
        println!("\n{title}")
    }
}

pub fn summary(s: &Session, color: bool, details: bool) {
    let a = analyze(s);
    if s.meta.mode == "demo" {
        heading(color, "DÉMONSTRATION HORS LIGNE   /   DONNÉES FICTIVES")
    }
    heading(
        color,
        &format!(
            "NetDoctor  {}    {}   /   {}",
            s.meta.program,
            netdoctor::summary::span(s),
            s.meta.interface
        ),
    );
    let overview = netdoctor::summary::Summary::build(s, &a);
    heading(color, &overview.headline);
    println!(
        "{}\n{}\n\nÀ faire\n{}",
        overview.lead, overview.location, overview.action
    );
    if let Some(text) = overview.share {
        heading(color, "À signaler à votre opérateur");
        println!("{text}");
    }
    if !details {
        for g in a.failed_checks() {
            println!(
                "Test en échec • {} vers {} • 0 réussite sur {} essais",
                g.method.label(),
                g.target,
                g.sent
            );
        }
        return;
    }
    if !a.groups.is_empty() {
        heading(color, "Mesures détaillées");
        println!(
            "{:<14}{:<15}{:>12}{:>10}{:>9}{:>10}",
            "Protocole", "Cible", "OK / tests", "Moy. ms", "Échec %", "Gigue ms"
        );
        for g in &a.groups {
            println!(
                "{:<14}{:<15}{:>12}{:>10}{:>9}{:>10}",
                g.method.label(),
                g.target,
                format!("{}/{}", g.success, g.sent),
                value(g.mean),
                value(g.errors_pct),
                value(g.jitter)
            );
            if let Some(reason) = s
                .rounds
                .iter()
                .flat_map(|r| &r.samples)
                .find(|x| x.method == g.method && x.target == g.target && !x.outcome.success())
            {
                if g.unavailable > 0 {
                    println!(
                        "     {} • {} test(s) indisponible(s)",
                        reason.detail, g.unavailable
                    );
                } else {
                    println!("     {}", reason.detail);
                }
            }
        }
    }
    if s.meta.mode == "trace" {
        for sample in s.rounds.iter().flat_map(|r| &r.samples) {
            println!(
                "Saut {:>2}    {:<28}  {} ms",
                sample.ttl.unwrap_or(0),
                sample.detail,
                value(sample.ms)
            );
        }
    }
    println!("\nAlgérie et international : non évalués (aucune cible géolocalisée validée).");
    if let Some(v) = a.availability() {
        println!(
            "Réponse TCP v4 sur au moins un service : {v:.1} % ({}/{} séries).",
            a.tcp_ok, a.tcp_rounds
        );
    }
    if s.meta.interval_s.is_some() {
        println!(
            "Incidents TCP répétés : {}. Intervalles non observés : {}.",
            a.incidents(),
            a.events.len() - a.incidents()
        );
    }
    if s.meta.mode == "dns" || s.meta.mode == "check --full" {
        println!("Le cache et la méthode de résolution influencent les résultats DNS.");
    }
    heading(color, "Interprétation indicative");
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

fn select(v: &str) -> Result<Action> {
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
            let d = read("Durée (ex. 30m, 1h, 24h, 7d) [1h]")?.context("Saisie interrompue")?;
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
        _ => anyhow::bail!("Choix inconnu"),
    })
}
type Entry = (i64, Meta, String, i64);

fn test_name(mode: &str) -> &str {
    match mode {
        "check" => "Diagnostic rapide",
        "check --full" => "Diagnostic approfondi",
        "check --local" => "Test de la box",
        "dns" => "Comparaison DNS",
        "monitor" => "Surveillance",
        "trace" => "Trajet",
        "ping" => "Temps de réponse",
        _ => mode,
    }
}

fn started(m: &Meta) -> String {
    stamp(m.started_ms.saturating_add(i64::from(m.offset_s) * 1000))
}

pub fn list(rows: &[Entry]) {
    println!("   N°   Début du test          Test                     Relevés   État");
    for (id, m, state, count) in rows {
        let time = started(m);
        let zone = if m.offset_s == 0 { " UTC" } else { "" };
        println!(
            "{id:>5}   {time}    {:<23}  {count:>5}   {state}{zone}",
            test_name(&m.mode)
        );
    }
}

fn pick_session(
    rows: &[Entry],
    mut ask: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<Option<i64>> {
    if rows.is_empty() {
        println!("Aucun test enregistré avec des mesures. Choisissez 1 pour un diagnostic rapide.");
        return Ok(None);
    }
    list(rows);
    loop {
        let Some(input) = ask(&format!(
            "Numéro du test (colonne N°) • Entrée = {} • 0 = retour >",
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
                println!("Aucun test enregistré à cette date. Choisissez un numéro de la liste.");
            } else {
                println!(
                    "Pour le {}, tapez un de ces numéros puis Entrée – {}",
                    date.format("%d/%m/%Y"),
                    ids.join(", ")
                );
            }
        } else {
            println!(
                "Ce numéro ne figure pas dans la liste. Choisissez le numéro à gauche du test souhaité."
            );
        }
    }
}

fn choose_report(app: &App, summary: bool) -> Result<Option<Action>> {
    let mut rows = app.db()?.history(0)?;
    rows.retain(|r| r.3 > 0);
    heading(
        app.color,
        if summary {
            "Quel test voulez-vous résumer en une page ?"
        } else {
            "Quel test voulez-vous exporter en quatre pages ?"
        },
    );
    Ok(pick_session(&rows, read)?.map(|id| Action::Report {
        session: Some(id),
        export: Export {
            summary,
            ..Export::default()
        },
    }))
}

pub async fn menu(app: &App) -> Result<()> {
    let mut pending = None;
    loop {
        let choice = if let Some(choice) = pending.take() {
            choice
        } else {
            heading(
                app.color,
                &format!("NetDoctor   /   v{VERSION}      Diagnostic de connexion"),
            );
            println!(
                "
  1   Diagnostic rapide           6   Historique local
  2   Diagnostic approfondi       7   Rapport PDF complet
  3   Comparer les DNS            8   Paramètres et dossier
  4   Examiner le trajet          9   Démo PDF hors ligne
  5   Surveillance               10   Tester la box seule
                                 11   PDF résumé sur une page

  0   Quitter

Les choix 1 à 5 utilisent des services publics de Google ou Cloudflare.
Aucune télémétrie. Les résultats restent sur cet ordinateur.\n"
            );
            let Some(choice) = read("Votre choix >")? else {
                break;
            };
            choice
        };
        let action = match choice.as_str() {
            "0" => break,
            "7" | "11" => choose_report(app, choice == "11"),
            _ => select(&choice).map(Some),
        };
        let result = match action {
            Ok(Some(a)) => app.execute(a).await,
            Ok(None) => continue,
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            eprintln!("Erreur : {e:#}")
        }
        let Some(next) = read("\nEntrée pour revenir au menu ou tapez un autre choix >")? else {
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
        pick_session(&rows, |_| Ok(it.next().map(|v| v.to_string()))).unwrap()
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
        assert_eq!(pick_session(&[], |_| panic!("no prompt")).unwrap(), None);
    }
}
