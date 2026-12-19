mod overview;
mod widths;
use crate::{
    language::Language,
    localized,
    summary::{local_stamp, span_in, zone},
};
use overview::overview;

const LIGHT: Color = (0.936, 0.95, 0.963);
const AMBER: Color = (0.58, 0.322, 0.01);
use crate::{
    analysis::{Analysis, Stats},
    model::*,
};
use encoding_rs::WINDOWS_1252;
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

type Color = (f32, f32, f32);
const INK: Color = (0.055, 0.145, 0.215);
const SUB: Color = (0.255, 0.345, 0.41);
const GREEN: Color = (0., 0.415, 0.35);
const FAINT: Color = (0.897, 0.951, 0.935);
const RULE: Color = (0.829, 0.862, 0.88);
const RED: Color = (0.74, 0.248, 0.11);
const WHITE: Color = (1., 1., 1.);
struct Sheet(Content);
impl Sheet {
    fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.0
            .set_fill_rgb(c.0, c.1, c.2)
            .rect(x, 842. - y - h, w, h)
            .fill_nonzero();
    }

    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, c: Color, t: &str) {
        let font = if bold { Name(b"B") } else { Name(b"R") };
        let bytes = WINDOWS_1252.encode(t).0;
        self.0
            .set_fill_rgb(c.0, c.1, c.2)
            .begin_text()
            .set_font(font, size)
            .next_line(x, 842. - y)
            .show(Str(&bytes))
            .end_text();
    }

    fn sub(&mut self, x: f32, y: f32, t: &str) {
        self.text(x, y, 9.5, false, SUB, t)
    }

    fn line(&mut self, y: f32) {
        self.bar(42., y, 511., 0.65, RULE)
    }

    fn label(&mut self, y: f32, t: &str) {
        self.text(42., y, 12., true, GREEN, t)
    }

    #[allow(clippy::too_many_arguments)]
    fn fit(&mut self, x: f32, y: f32, max_width: f32, size: f32, bold: bool, c: Color, t: &str) {
        let width = widths::width(&WINDOWS_1252.encode(t).0, size, bold);
        self.text(x, y, size * (max_width / width.max(1.)).min(1.), bold, c, t)
    }

    fn paragraph(&mut self, x: f32, mut y: f32, w: f32, size: f32, c: Color, t: &str) {
        let mut line = String::new();
        for word in t.split_whitespace() {
            let test = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && widths::width(&WINDOWS_1252.encode(&test).0, size, false) > w {
                self.text(x, y, size, false, c, &line);
                y += size * 1.37;
                line = word.into();
            } else {
                line = test
            }
        }
        if !line.is_empty() {
            self.text(x, y, size, false, c, &line);
        }
    }

    fn new(s: &Session, n: i32, total: i32, lang: Language) -> Self {
        let mut p = Self(Content::new());
        for (x, h) in [(42., 7.), (48., 12.), (54., 18.)] {
            p.bar(x, 47. - h, 4., h, GREEN)
        }
        p.text(65., 47., 18., true, INK, "NetDoctor");
        let (mark, c) = if s.meta.mode == "demo" {
            (
                lang.text(
                    "EXEMPLE   /   DONNÉES FICTIVES",
                    "EXAMPLE   /   SIMULATED DATA",
                )
                .to_owned(),
                RED,
            )
        } else {
            (
                localized!(
                    lang,
                    "BILAN DE CONNEXION    /    N° {}",
                    "CONNECTION REPORT    /    No. {}",
                    s.id
                ),
                GREEN,
            )
        };
        let w = widths::width(&WINDOWS_1252.encode(&mark).0, 10., true);
        p.text(553. - w, 45., 10., true, c, &mark);
        p.line(63.);
        p.line(784.);
        let footer = if n == 1 && total > 1 {
            lang.text("Détail des incidents et mesures techniques à partir de la page 2", "See page 2 for individual incidents and the following pages for technical details.").to_owned()
        } else {
            localized!(
                lang,
                "NetDoctor {}    /    Horaires de la session ({})",
                "NetDoctor {}    /    Session times ({})",
                VERSION,
                zone(s)
            )
        };
        p.sub(42., 805., &footer);
        p.text(521., 805., 10., true, INK, &format!("{n} / {total}"));
        p
    }

    fn technical(s: &Session, n: i32, title: &str, lang: Language) -> Self {
        let mut p = Self::new(s, n, 4, lang);
        p.text(42., 105., 23., true, INK, title);
        p
    }

    fn group(&mut self, y: f32, g: &Stats, lang: Language) {
        let vals = [
            lang.label(g.method.label()).to_string(),
            lang.label(&g.target).to_owned(),
            format!("{}/{}", g.success, g.sent),
            lang.value(g.mean),
            lang.value(g.median),
            lang.value(g.p95),
            lang.value(g.jitter),
            lang.value(g.errors_pct),
        ];
        for (i, x) in [43., 120., 195., 272., 331., 387., 437., 501.]
            .into_iter()
            .enumerate()
        {
            self.text(
                x,
                y,
                9.4,
                i == 0,
                if i == 7 && g.errors_pct.unwrap_or_default() > 0. {
                    RED
                } else {
                    INK
                },
                &vals[i],
            );
        }
    }
}

fn main_series(a: &Analysis, m: Method) -> Option<&Stats> {
    a.groups
        .iter()
        .filter(|g| g.method == m && g.sent > 0)
        .max_by_key(|g| (g.target != GATEWAY, g.success))
}

fn charts(s: &Session, a: &Analysis, lang: Language) -> Sheet {
    let mut p = Sheet::technical(
        s,
        3,
        lang.text("Évolution des mesures", "Readings over time"),
        lang,
    );
    p.sub(42., 131., &span_in(s, lang));
    let choice = [
        Method::Tcp4,
        Method::Icmp4,
        Method::SystemDns,
        Method::DnsUdp,
        Method::Tcp6,
        Method::Https,
    ]
    .into_iter()
    .find_map(|m| main_series(a, m));
    if let Some(g) = choice {
        p.label(
            175.,
            &localized!(
                lang,
                "{}   /   {}   /   délais moyens par intervalle",
                "{}   /   {}   /   mean response time by interval",
                lang.label(g.method.label()),
                lang.label(&g.target)
            ),
        );
        let bins = s.rounds.len().clamp(1, 100);
        let mut points = vec![(0usize, 0usize, 0f64); bins];
        let start = s.rounds.iter().map(|r| r.at_ms).min().unwrap();
        let end = s.rounds.iter().map(|r| r.at_ms).max().unwrap();
        for r in &s.rounds {
            let i = (((r.at_ms - start) as f64 / (end - start + 1) as f64) * bins as f64) as usize;
            for m in &r.samples {
                if m.method == g.method && m.target == g.target && m.outcome != Outcome::Unavailable
                {
                    let point = &mut points[i.min(bins - 1)];
                    point.0 += 1;
                    if let Some(ms) = m.ms {
                        point.1 += 1;
                        point.2 += ms;
                    }
                }
            }
        }
        let high = points
            .iter()
            .map(|&(_, n, sum)| sum / n.max(1) as f64)
            .fold(10f64, f64::max);
        let max = (high / 10.).ceil() * 10.;
        p.label(
            450.,
            if g.method == Method::Icmp4 {
                lang.text(
                    "Échos ICMP sans succès par intervalle",
                    "Unsuccessful ICMP echoes by interval",
                )
            } else {
                lang.text("Tests en échec par intervalle", "Failed checks by interval")
            },
        );
        for (top, ceiling, unit) in [(212., max, "ms"), (485., 100., "%")] {
            for i in 0..=2 {
                let y = top + 75. * i as f32;
                p.bar(94., y, 456., 0.6, RULE);
                p.sub(
                    42.,
                    y + 3.,
                    &format!("{:.0} {unit}", ceiling * (1. - i as f64 / 2.)),
                );
            }
            let w = 456. / bins as f32;
            for (i, &(all, n, sum)) in points.iter().enumerate() {
                let x = 94. + w * i as f32;
                if all == 0 {
                    p.bar(x, top, w, 150., (0.93, 0.94, 0.95));
                    continue;
                }
                let height = if unit == "ms" {
                    150. * (sum / n.max(1) as f64) / max
                } else {
                    150. * (all - n) as f64 / all as f64
                };
                if height > 0.0 {
                    let width = (w * 0.80).min(32.);
                    p.bar(
                        x + (w - width) / 2.,
                        top + 150. - height as f32,
                        width,
                        height as f32,
                        if unit == "ms" { GREEN } else { RED },
                    )
                }
            }
            for (x, f) in [(94., 0.), (298., 0.5), (510., 1.)] {
                let ts = local_stamp(s, start + ((end - start) as f64 * f) as i64, "%H:%M:%S");
                p.sub(x, top + 168., &ts);
            }
        }
        p.sub(
            42.,
            698.,
            &localized!(lang, "{} intervalles de même largeur sur la période. Le gris \
                 signale un intervalle sans mesure exploitable.", "The session is split into {} equal intervals. Grey marks intervals with no usable readings.",
                bins
            ),
        );
        p.sub(
            42.,
            717.,
            lang.text("Le délai moyen exclut les échecs. Un intervalle \
             sans succès n’a pas de barre de délai.", "Averages exclude failures. Intervals without a successful reply have no response time bar."),
        );
        p.sub(
            42.,
            736.,
            lang.text("Un taux d’échec nul ne produit aucune barre orange. Les \
             valeurs détaillées figurent dans le CSV.", "No orange bar means no failed checks in that interval. See the CSV file for individual readings."),
        );
    } else {
        p.label(
            176.,
            lang.text("Aucune série comparable", "No comparable readings"),
        );
        p.sub(
            42.,
            203.,
            lang.text("Une trace ou un test indisponible ne fournit pas de série chronologique exploitable.", "A route trace or an unavailable test does not provide a usable time series."),
        );
        p.sub(
            42.,
            223.,
            lang.text(
                "Pour étudier la stabilité, utilisez la commande netdoctor monitor --duration 1h.",
                "To check stability, run netdoctor monitor --duration 1h.",
            ),
        );
    }
    p
}

fn journal(s: &Session, a: &Analysis, lang: Language) -> Sheet {
    let mut p = Sheet::technical(
        s,
        2,
        lang.text("Journal des observations", "Event log"),
        lang,
    );
    p.sub(42., 131., &span_in(s, lang));
    let trace: Vec<_> = s
        .rounds
        .iter()
        .flat_map(|r| &r.samples)
        .filter(|m| m.method == Method::Trace)
        .collect();
    if !trace.is_empty() {
        p.label(
            171.,
            lang.text(
                "Trace IPv4   /   adresses des sauts masquées",
                "IPv4 route   /   hop addresses hidden",
            ),
        );
        for (i, m) in trace.iter().enumerate().take(24) {
            let y = 202. + i as f32 * 20.;
            p.text(
                42.,
                y,
                10.,
                true,
                INK,
                &localized!(lang, "Saut {}", "Hop {}", m.ttl.unwrap_or(0)),
            );
            p.sub(150., y, lang.label(&m.detail));
            p.sub(400., y, &format!("{} ms", lang.value(m.ms)));
        }
        p.sub(
            42.,
            740.,
            lang.text(
                "Un routeur peut ignorer une requête ICMP et continuer à acheminer les paquets.",
                "A router may ignore an ICMP request and still forward traffic.",
            ),
        );
    } else {
        let mut events: Vec<_> = a
            .events
            .iter()
            .map(|e| {
                (
                    e.start_ms,
                    e.end_ms,
                    lang.label(&e.kind),
                    e.recovery,
                    if e.rounds == 0 { SUB } else { RED },
                )
            })
            .collect();
        let episodes = crate::summary::periods(s, a);
        for p in episodes.iter().filter(|e| e.slow) {
            events.push((
                p.start,
                p.end,
                lang.text("Délai TCP élevé", "High TCP delay"),
                p.resumed,
                AMBER,
            ))
        }
        events.sort_by_key(|e| e.0);
        p.label(
            171.,
            lang.text(
                "Interruptions, lenteurs et pauses de mesure",
                "Interruptions, slowdowns and gaps in readings",
            ),
        );
        p.bar(42., 189., 511., 22., FAINT);
        for (x, col) in [
            (46., lang.text("Début", "Start")),
            (160., lang.text("Dernier relevé", "Last reading")),
            (274., lang.text("Écart", "Elapsed")),
            (335., lang.text("Observation", "Event")),
            (474., lang.text("Fin connue", "End known")),
        ] {
            p.text(x, 204., 9., true, GREEN, col)
        }
        for (i, &(start, end, name, resumed, color)) in events.iter().take(16).enumerate() {
            let y = 231. + i as f32 * 24.;
            p.text(
                46.,
                y,
                9.,
                false,
                INK,
                &local_stamp(
                    s,
                    start,
                    lang.text("%d/%m/%Y %H:%M:%S", "%Y-%m-%d %H:%M:%S"),
                ),
            );
            p.text(
                160.,
                y,
                9.,
                false,
                INK,
                &local_stamp(s, end, lang.text("%d/%m/%Y %H:%M:%S", "%Y-%m-%d %H:%M:%S")),
            );
            p.fit(
                274.,
                y,
                57.,
                9.5,
                false,
                SUB,
                &format!("{} s", (end - start) / 1000),
            );
            p.text(335., y, 9., true, color, name);
            p.sub(
                474.,
                y,
                if color == SUB {
                    lang.text("n.d.", "N/A")
                } else if resumed {
                    lang.text("Oui", "Yes")
                } else {
                    lang.text("Inconnue", "Unknown")
                },
            );
            p.line(y + 8.);
        }
        if events.is_empty() {
            p.sub(
                42.,
                239.,
                if s.meta.interval_s.is_some() {
                    lang.text("Aucun incident répété dans les séries enregistrées.", "No repeated incidents in the recorded readings.")
                } else {
                    lang.text("Cette session ponctuelle ne permet pas de mesurer les coupures dans le temps.", "A single test cannot establish how often interruptions occur.")
                },
            );
        }
        if events.len() > 16 {
            p.sub(
                42.,
                623.,
                &localized!(
                    lang,
                    "16 premières observations sur {}. Le journal \
                     complet figure dans l’export JSON.",
                    "Showing the first 16 of {} events. The JSON export contains the full log.",
                    events.len()
                ),
            )
        }
        if events.len() <= 8 && a.tcp_rounds > 0 && s.meta.interval_s.is_some() {
            let mut hours = [(0usize, 0usize); 24];
            for round in &s.rounds {
                let mut rows = round
                    .samples
                    .iter()
                    .filter(|x| x.method == Method::Tcp4 && x.outcome != Outcome::Unavailable);
                if rows.clone().count() != 2 {
                    continue;
                }
                let hour = ((round.at_ms + i64::from(s.meta.offset_s) * 1000)
                    .div_euclid(3_600_000)
                    .rem_euclid(24)) as usize;
                hours[hour].0 += 1;
                if rows.all(|x| !x.outcome.success()) {
                    hours[hour].1 += 1
                }
            }
            p.label(
                462.,
                lang.text(
                    "Part des séries avec deux échecs TCP, par heure locale",
                    "Share of checks with two TCP failures by local hour",
                ),
            );
            let peak = hours
                .iter()
                .filter(|(n, _)| *n > 0)
                .map(|(n, bad)| 100.0 * *bad as f32 / *n as f32)
                .fold(0.0f32, f32::max);
            let top = (peak / 5.).ceil().max(1.) * 5.;
            p.sub(42., 492., &format!("{top:.0} %"));
            p.sub(42., 586., "0 %");
            p.bar(82., 489., 469., 0.6, RULE);
            p.bar(82., 582., 469., 0.6, RULE);
            for (h, (all, bad)) in hours.into_iter().enumerate() {
                let x = 85. + h as f32 * 19.5;
                if all == 0 {
                    p.bar(x, 490., 13., 92., (0.935, 0.945, 0.955))
                } else {
                    let height = 92.0 * (100. * bad as f32 / all as f32) / top;
                    if height > 0. {
                        p.bar(x, 582. - height, 13., height, RED)
                    }
                }
                p.text(x + 1., 599., 8., false, SUB, &format!("{h:02}"));
            }
            p.sub(
                42.,
                622.,
                lang.text("En gris, aucune série complète sur cette tranche \
                 horaire. Les jours de la session sont regroupés.", "Grey indicates hours without any complete checks. Results combine all days in the session."),
            );
        }
        p.label(660., lang.text("Lecture du journal", "How to read the log"));
        p.sub(
            42.,
            684.,
            lang.text("Une interruption correspond à deux échecs TCP v4 simultanés \
             lors d’au moins deux contrôles consécutifs.", "An interruption means both TCP connections over IPv4 failed in at least two consecutive checks."),
        );
        p.sub(
            42.,
            703.,
            lang.text("La fin correspond au premier contrôle rétabli. Si elle est \
             inconnue, le tableau donne le dernier relevé affecté.", "The end is the first check showing recovery. If unknown, the table shows the last affected reading."),
        );
        p.sub(
            42.,
            722.,
            lang.text("Un écart supérieur à 1,5 fois l’intervalle prévu interrompt \
             la série. La cause de cet écart reste inconnue.", "A gap longer than 1.5 times the scheduled interval breaks the series. Its cause is unknown."),
        );
        p.sub(
            42.,
            741.,
            &localized!(lang, "Les deux délais TCP ont atteint ou dépassé {} ms lors de {} \
                 contrôles. Deux de suite marquent un épisode.", "Both TCP times reached at least {} ms in {} checks. Two consecutive checks indicate a slowdown.",
                s.meta.settings.slow_ms, a.slow_rounds
            ),
        );
    }
    p
}

fn methods(s: &Session, a: &Analysis, lang: Language) -> Sheet {
    let mut p = Sheet::technical(
        s,
        4,
        lang.text("Résultats techniques", "Technical results"),
        lang,
    );
    let m = &s.meta;
    let cfg = &m.settings;
    p.sub(
        42.,
        129.,
        &localized!(
            lang,
            "{}    /    {} séries    /    {}",
            "{}    /    {} checks    /    {}",
            span_in(s, lang),
            s.rounds.len(),
            lang.label(&m.interface)
        ),
    );
    let field = |v: &str| {
        if v.is_empty() {
            lang.text("Non renseigné", "Not provided").to_string()
        } else {
            match (m.mode.as_str(), v) {
                ("demo", "Opérateur fictif") => lang.text(v, "Example provider").into(),
                ("demo", "Fibre, offre fictive") => lang.text(v, "Example fiber plan").into(),
                _ => v.to_owned(),
            }
        }
    };
    for (x, label, v) in [
        (
            42.,
            lang.text("Opérateur déclaré", "Reported provider"),
            field(&cfg.operator),
        ),
        (
            245.,
            lang.text("Offre déclarée", "Reported plan"),
            field(&cfg.plan),
        ),
        (446., "Mode", m.mode.clone()),
    ] {
        p.sub(x, 154., label);
        p.fit(
            x,
            170.,
            if x > 430. { 105. } else { 190. },
            10.5,
            true,
            INK,
            &v,
        );
    }
    p.label(
        205.,
        lang.text("Détail par protocole", "Results by protocol"),
    );
    p.bar(42., 217., 511., 23., FAINT);
    for (x, t) in [
        (43., lang.text("Mesure", "Test")),
        (120., lang.text("Cible", "Target")),
        (195., "OK / tests"),
        (272., lang.text("Moy.", "Avg.")),
        (331., lang.text("Méd.", "Median")),
        (387., "P95"),
        (437., lang.text("Gigue", "Jitter")),
        (501., lang.text("Échec %", "Fail %")),
    ] {
        p.text(x, 232., 9., true, GREEN, t);
    }
    for (i, g) in a.groups.iter().take(12).enumerate() {
        p.group(257. + i as f32 * 16., g, lang)
    }
    if a.groups.is_empty() {
        p.sub(
            42.,
            257.,
            lang.text(
                "Les réponses de la trace sont détaillées en page 2. Les \
             délais des sauts ne sont pas additionnés.",
                "Route replies appear on page 2. Individual hop times are not added together.",
            ),
        )
    }
    let y = (271. + a.groups.len().min(12) as f32 * 16.).max(357.);
    p.line(y - 7.);
    p.sub(
        42.,
        y + 10.,
        lang.text("Délais en millisecondes. Les essais indisponibles sont \
         exclus. n.d. signifie « non disponible ».", "Times are in milliseconds. Unavailable attempts are excluded. N/A means no value is available."),
    );
    if let Some(rate) = a.availability() {
        p.fit(
            42.,
            y + 29.,
            511.,
            10.5,
            true,
            INK,
            &localized!(
                lang,
                "Au moins un service TCP v4 a répondu dans {} séries sur {} ({:.1} %).",
                "At least one IPv4 TCP service responded in {} of {} checks ({:.1}%).",
                a.tcp_ok,
                a.tcp_rounds,
                rate
            ),
        );
    }
    p.label(
        y + 61.,
        lang.text("Comment lire les mesures", "Understanding the readings"),
    );
    p.sub(
        42.,
        y + 82.,
        lang.text("Les délais portent sur les réponses reçues. La médiane \
         partage les délais en deux groupes égaux.", "Response times cover successful replies only. The median is the midpoint of the recorded times."),
    );
    p.sub(
        42.,
        y + 100.,
        lang.text("À partir de 20 réponses, le P95 indique le délai que 95 % des réponses ne dépassent pas.", "With at least 20 replies, P95 is the time within which 95% of replies arrived."),
    );
    p.sub(
        42.,
        y + 118.,
        lang.text("La gigue est la moyenne des écarts absolus entre \
         deux délais successifs pour un même test.", "Jitter is the mean absolute difference between successive response times for the same test."),
    );
    p.sub(
        42.,
        y + 136.,
        lang.text("Un échec TCP, DNS ou HTTPS ne mesure pas une perte de \
         paquets. Certaines box ignorent les échos ICMP.", "TCP, DNS or HTTPS failures do not measure packet loss. Some routers ignore ICMP echoes."),
    );
    p.label(
        y + 169.,
        lang.text("Paramètres de la session", "Session settings"),
    );
    let step = m
        .interval_s
        .map(|v| {
            localized!(
                lang,
                "Un contrôle toutes les {v} s",
                "One check every {v} s"
            )
        })
        .unwrap_or_else(|| lang.text("Contrôles ponctuels", "Single diagnostic").into());
    p.sub(
        42.,
        y + 190.,
        &localized!(
            lang,
            "{step}. Délai maximal de {} ms par sonde. Version de collecte {}.",
            "{step}. Timeout per probe is {} ms. Recorded with version {}.",
            cfg.timeout_ms,
            m.program
        ),
    );
    p.sub(
        42.,
        y + 208.,
        &localized!(
            lang,
            "Seuils de lenteur de {} ms pour TCP, {} ms pour le DNS \
             du système et {} ms pour la gigue ICMP.",
            "Thresholds are {} ms for TCP, {} ms for system DNS and {} ms for ICMP jitter.",
            cfg.slow_ms,
            cfg.slow_dns_ms,
            cfg.jitter_ms
        ),
    );
    if m.mode != "check --local" {
        for (i, t) in m.catalog.targets.iter().enumerate().take(2) {
            p.fit(
                42.,
                y + 230. + 18. * i as f32,
                510.,
                9.5,
                false,
                SUB,
                &format!("{}    {}    {}    {}", t.name, t.ipv4, t.ipv6, t.host),
            );
        }
        p.sub(
            42.,
            y + 270.,
            lang.text("Les adresses anycast peuvent desservir différents pays. Elles \
             ne permettent pas de situer un incident par pays.", "Anycast can route traffic to different countries. These readings cannot locate a fault by country."),
        );
    }
    p
}
pub(super) fn document(s: &Session, a: &Analysis, short: bool, lang: Language) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let total = if short { 1 } else { 4 };
    pdf.catalog(Ref::new(1))
        .pages(Ref::new(2))
        .lang(TextStr(lang.text("fr", "en")));
    pdf.pages(Ref::new(2))
        .kids((0..total).map(|i| Ref::new(5 + i * 2)))
        .count(total);
    for (id, font) in [(3, "Helvetica"), (4, "Helvetica-Bold")] {
        pdf.type1_font(Ref::new(id))
            .base_font(Name(font.as_bytes()))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
    }
    for i in 0..total {
        let p = match i {
            0 => overview(s, a, total, lang),
            1 => journal(s, a, lang),
            2 => charts(s, a, lang),
            _ => methods(s, a, lang),
        };
        let id = 5 + i * 2;
        let mut page = pdf.page(Ref::new(id));
        page.media_box(Rect::new(0., 0., 595., 842.))
            .parent(Ref::new(2))
            .contents(Ref::new(id + 1));
        page.resources()
            .fonts()
            .pair(Name(b"R"), Ref::new(3))
            .pair(Name(b"B"), Ref::new(4));
        page.finish();
        pdf.stream(Ref::new(id + 1), &p.0.finish());
    }
    pdf.document_info(Ref::new(13)).title(TextStr(lang.text(
        "NetDoctor | Bilan de connexion",
        "NetDoctor | Connection report",
    )));
    pdf.finish()
}
