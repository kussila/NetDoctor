use super::*;
use crate::summary::{State, Summary, duration_in, local_stamp, span_in};

impl Sheet {
    fn stroke(&mut self, pts: &[(f32, f32)], w: f32, c: Color) {
        self.0
            .set_stroke_rgb(c.0, c.1, c.2)
            .set_line_width(w)
            .move_to(pts[0].0, 842. - pts[0].1);
        for &(x, y) in &pts[1..] {
            self.0.line_to(x, 842. - y);
        }
        self.0.stroke();
    }

    fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: Color, fill: bool) {
        let (a, b) = (rx * 0.552285, ry * 0.552285);
        let y = 842. - y;
        self.0
            .move_to(x - rx, y)
            .cubic_to(x - rx, y + b, x - a, y + ry, x, y + ry)
            .cubic_to(x + a, y + ry, x + rx, y + b, x + rx, y)
            .cubic_to(x + rx, y - b, x + a, y - ry, x, y - ry)
            .cubic_to(x - a, y - ry, x - rx, y - b, x - rx, y)
            .close_path();
        if fill {
            self.0.set_fill_rgb(c.0, c.1, c.2).fill_nonzero();
        } else {
            self.0
                .set_stroke_rgb(c.0, c.1, c.2)
                .set_line_width(1.45)
                .stroke();
        }
    }

    fn center(&mut self, x: f32, y: f32, size: f32, c: Color, t: &str) {
        self.text(
            x - widths::width(&WINDOWS_1252.encode(t).0, size, true) / 2.,
            y,
            size,
            true,
            c,
            t,
        );
    }

    fn path_picture(&mut self, v: &Summary, y: f32, lang: Language) {
        let left = 100.;
        let middle = 297.;
        let right = 494.;
        // Laptop, router and globe remain legible on a monochrome print.
        self.stroke(
            &[
                (left - 15., y + 7.),
                (left - 15., y - 12.),
                (left + 15., y - 12.),
                (left + 15., y + 7.),
                (left - 15., y + 7.),
            ],
            1.8,
            INK,
        );
        self.stroke(&[(left - 20., y + 11.), (left + 20., y + 11.)], 2.4, INK);
        self.stroke(
            &[
                (middle - 18., y + 9.),
                (middle - 18., y - 1.),
                (middle + 18., y - 1.),
                (middle + 18., y + 9.),
                (middle - 18., y + 9.),
            ],
            1.8,
            INK,
        );
        for dx in [-14., 14.] {
            self.stroke(&[(middle + dx, y - 1.), (middle + dx, y - 12.)], 1.8, INK);
        }
        for dx in [-12., -7., -2.] {
            self.ellipse(middle + dx, y + 4., 1.2, 1.2, INK, true)
        }
        self.ellipse(right, y, 14., 14., INK, false);
        self.ellipse(right, y, 6., 14., INK, false);
        self.stroke(&[(right - 14., y), (right + 14., y)], 1.45, INK);
        for (x, t) in [
            (left, lang.text("Ordinateur", "Computer")),
            (middle, lang.text("Box", "Router")),
            (right, "Internet"),
        ] {
            self.center(x, y + 32., 11.5, INK, t);
        }
        for (x, d) in [
            ((left + middle) / 2., v.local),
            ((middle + right) / 2., v.remote),
        ] {
            let (color, label) = match d {
                State::Responding => (GREEN, lang.text("Réponse reçue", "Responding")),
                State::Problem => (RED, lang.text("Perturbations", "Disruption")),
                State::Unknown => (SUB, lang.text("À vérifier", "Check needed")),
            };
            for sign in [-1., 1.] {
                if d == State::Responding {
                    self.bar(
                        if sign < 0. { x - 62. } else { x + 13. },
                        y - 1.,
                        49.,
                        2.,
                        color,
                    )
                } else {
                    for i in 0..6 {
                        self.bar(
                            x + sign * (17. + 8. * i as f32) - 2.5,
                            y - 0.9,
                            5.,
                            1.8,
                            color,
                        )
                    }
                }
            }
            self.ellipse(x, y, 9., 9., color, true);
            if d == State::Responding {
                self.stroke(
                    &[(x - 4.5, y), (x - 1.5, y + 3.), (x + 4.5, y - 3.5)],
                    1.8,
                    WHITE,
                )
            } else {
                self.center(
                    x,
                    y + 4.,
                    12.,
                    WHITE,
                    if d == State::Problem { "!" } else { "?" },
                )
            }
            self.center(x, y - 18., 10., color, label)
        }
    }

    fn info_rows(&mut self, s: &Session, a: &Analysis, v: &Summary, lang: Language) {
        self.text(
            42.,
            368.,
            16.,
            true,
            INK,
            lang.text("Quand est-ce arrivé ?", "When did it happen?"),
        );
        self.bar(42., 382., 511., 24., LIGHT);
        for (x, col) in [
            (52., lang.text("Observation", "Event")),
            (199., lang.text("Début", "Start")),
            (319., lang.text("Fin observée", "Observed end")),
            (440., lang.text("Durée estimée", "Est. duration")),
        ] {
            self.text(x, 398., 10., true, SUB, col)
        }
        let many_days = local_stamp(s, s.rounds[0].at_ms, "%F")
            != local_stamp(s, s.rounds.last().unwrap().at_ms, "%F");
        let fmt = if many_days {
            lang.text("%d/%m  %H:%M:%S", "%m-%d  %H:%M:%S")
        } else {
            "%H:%M:%S"
        };
        for (i, period) in v.periods.iter().take(3).enumerate() {
            let y = 426. + 29. * i as f32;
            let color = if period.slow { AMBER } else { RED };
            self.ellipse(55., y - 3.8, 3., 3., color, true);
            self.text(
                66.,
                y,
                11.,
                true,
                color,
                if period.slow {
                    lang.text("Ralentissement", "Slowdown")
                } else {
                    lang.text("Interruption", "Interruption")
                },
            );
            self.text(199., y, 11., false, INK, &local_stamp(s, period.start, fmt));
            self.text(
                319.,
                y,
                11.,
                false,
                INK,
                &if period.resumed {
                    local_stamp(s, period.end, fmt)
                } else {
                    lang.text("Inconnue", "Unknown").into()
                },
            );
            let elapsed = duration_in(period.end - period.start, lang);
            self.fit(
                440.,
                y,
                103.,
                11.,
                true,
                INK,
                &if period.resumed {
                    elapsed
                } else {
                    localized!(lang, "Au moins {elapsed}", "At least {elapsed}")
                },
            );
            self.line(y + 9.);
        }
        let gaps: Vec<_> = a.events.iter().filter(|e| e.rounds == 0).collect();
        let mut note = if v.periods.len() > 3 {
            localized!(
                lang,
                "Les 3 premiers épisodes sur {} sont affichés. ",
                "Showing the first 3 of {} events. ",
                v.periods.len()
            )
        } else {
            String::new()
        };
        if let [g] = gaps.as_slice()
            && g.end_ms > g.start_ms
        {
            note += &localized!(
                lang,
                "Aucune mesure entre {} et {}. Cette pause est exclue du bilan.",
                "No readings between {} and {}. This gap is excluded from the results.",
                local_stamp(s, g.start_ms, fmt),
                local_stamp(s, g.end_ms, fmt)
            );
        } else if !gaps.is_empty() {
            note += lang.text(
                "Les pauses de mesure sont exclues du bilan.",
                "Gaps in readings are excluded from the results.",
            )
        } else if let Some(step) = s.meta.interval_s {
            note += &localized!(
                lang,
                "Un contrôle toutes les {step} secondes. Les durées \
                 sont estimées entre deux contrôles.",
                "One check every {step} seconds. Durations are estimates based on the time between checks."
            )
        }
        self.paragraph(42., 512., 511., 10., SUB, &note);
    }

    fn checks(&mut self, s: &Session, a: &Analysis, lang: Language) {
        self.text(
            42.,
            368.,
            16.,
            true,
            INK,
            lang.text("Ce que les tests ont montré", "What the tests showed"),
        );
        let mut list = vec![];
        if let Some(g) = a.get(Method::Icmp4, GATEWAY) {
            list.push((
                lang.text("Réponses de la box", "Router replies").to_owned(),
                ratio(g.success, g.sent, lang),
            ));
        }
        if a.tcp_rounds > 0 {
            for g in &a.groups {
                if g.method == Method::Tcp4 {
                    list.push((
                        localized!(
                            lang,
                            "Connexions réussies à {}",
                            "Successful connections to {}",
                            g.target
                        ),
                        ratio(g.success, g.sent, lang),
                    ));
                }
            }
        } else if s.meta.mode == "trace" {
            let hops = s.rounds.iter().flat_map(|r| &r.samples);
            list.push((
                lang.text("Étapes avec une réponse", "Hops that responded")
                    .into(),
                ratio(
                    hops.clone().filter(|x| x.outcome.success()).count(),
                    hops.count(),
                    lang,
                ),
            ));
        } else {
            for g in &a.groups {
                if g.target != GATEWAY {
                    let name = if g.method == Method::Icmp4 {
                        localized!(lang, "Réponses de {}", "Replies from {}", g.target)
                    } else if g.method == Method::SystemDns {
                        lang.text(
                            "Recherches réussies sur cet ordinateur",
                            "Successful lookups on this computer",
                        )
                        .into()
                    } else {
                        localized!(
                            lang,
                            "Recherches réussies avec {}",
                            "Successful lookups via {}",
                            g.target
                        )
                    };
                    list.push((name, ratio(g.success, g.sent, lang)));
                }
            }
        }
        for (i, (what, (val, color))) in list.iter().take(3).enumerate() {
            let y = 401. + 34. * i as f32;
            self.text(42., y, 12., false, INK, what);
            self.text(401., y, 12., true, *color, val);
            self.line(y + 12.);
        }
        let note = if s.meta.interval_s.is_some() {
            lang.text("Seuls les contrôles réalisés sont pris en compte. Les \
             périodes sans mesure restent inconnues.", "Only completed checks count. We cannot tell what happened during gaps in the readings.")
        } else {
            lang.text("Un test ponctuel décrit le moment de la mesure. La \
             surveillance permet de suivre les incidents dans le temps.", "A single test covers a brief period. Use monitoring to track recurring problems over time.")
        };
        self.paragraph(42., 506., 511., 10., SUB, note);
    }
}

fn ratio(ok: usize, n: usize, lang: Language) -> (String, Color) {
    if n == 0 {
        (lang.text("Non mesuré", "Not measured").into(), SUB)
    } else {
        (
            localized!(lang, "{ok} sur {n}", "{ok} of {n}"),
            if ok == n { GREEN } else { RED },
        )
    }
}
pub(super) fn overview(s: &Session, a: &Analysis, total: i32, lang: Language) -> Sheet {
    let v = Summary::in_language(s, a, lang);
    let mut p = Sheet::new(s, 1, total, lang);
    let link = match s.meta.interface.as_str() {
        "Ethernet" => lang.text("Câble Ethernet", "Ethernet cable"),
        "Wi-Fi" => "Wi-Fi",
        _ => lang.text("Connexion réseau", "Network connection"),
    };
    let time = format!("{}     /     {link}", span_in(s, lang));
    p.fit(42., 87., 511., 10.5, false, SUB, &time);
    p.fit(42., 127., 511., 27., true, INK, &v.headline);
    p.paragraph(42., 151., 510., 12.5, INK, &v.lead);
    p.line(188.);
    p.text(
        42.,
        216.,
        16.,
        true,
        INK,
        lang.text("Où se situe le problème ?", "Where is the problem?"),
    );
    p.paragraph(42., 238., 510., 12., INK, &v.location);
    if s.meta.mode == "dns"
        || s.meta.mode == "trace"
        || s.meta.mode == "check --local"
        || s.meta.mode == "ping"
    {
        let text = match s.meta.mode.as_str() {
            "dns" => {
                lang.text("Ce test vérifie si l’ordinateur retrouve l’adresse d’un site à partir de son nom.", "This test checks whether your computer can find a website’s address from its name.")
            }
            "trace" => lang.text("Ce test suit le trajet jusqu’au service de Google.", "This test follows the route to Google Public DNS."),
            "ping" => lang.text("Ce test vérifie quels équipements répondent à un court message.", "This test checks which devices respond to a short message."),
            _ => lang.text("Ce test concerne uniquement le trajet entre votre ordinateur et la box.", "This test only checks the connection between your computer and the router."),
        };
        p.bar(42., 279., 511., 43., LIGHT);
        p.paragraph(54., 297., 487., 11., SUB, text);
    } else {
        p.path_picture(&v, 296., lang);
    }
    if v.periods.is_empty() {
        p.checks(s, a, lang)
    } else {
        p.info_rows(s, a, &v, lang)
    }
    p.text(
        42.,
        561.,
        16.,
        true,
        INK,
        lang.text("Que faire maintenant ?", "What can I do next?"),
    );
    p.paragraph(42., 584., 510., 12., INK, &v.action);
    let (label, msg) = if let Some(ref msg) = v.share {
        (
            lang.text("À signaler à votre opérateur", "What to tell your provider"),
            msg.as_str(),
        )
    } else if s.meta.interval_s.is_some() {
        (
            lang.text("Pour comparer deux essais", "Comparing two tests"),
            lang.text("Refaites la mesure à une autre heure dans les mêmes conditions. Notez les \
             appareils touchés et l’heure à laquelle le problème revient.", "Repeat the test at a different time under the same conditions. Note which devices have problems and when."),
        )
    } else {
        (
            lang.text("Si le problème revient", "If the problem returns"),
            lang.text("Dans le menu, choisissez « Surveillance » et laissez le PC allumé pendant une heure. \
             Vous pourrez ensuite retrouver les horaires des incidents dans le rapport.", "Select Monitoring and keep the computer awake for an hour. The report will show when incidents occurred."),
        )
    };
    p.bar(42., 646., 511., 115., FAINT);
    p.bar(42., 646., 3., 115., GREEN);
    p.text(57., 672., 13.5, true, GREEN, label);
    p.paragraph(57., 695., 481., 11.8, INK, msg);
    p
}
