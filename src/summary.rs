//! The desktop app, CLI and PDF use the same interpretation of a session.

use crate::{analysis::Analysis, language::Language, localized, model::*};
use serde::Serialize;

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
pub enum State {
    Responding,
    Problem,
    Unknown,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Period {
    pub start: i64,
    pub end: i64,
    pub resumed: bool,
    pub slow: bool,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub headline: String,
    pub lead: String,
    pub location: String,
    pub action: String,
    pub share: Option<String>,
    pub local: State,
    pub remote: State,
    pub periods: Vec<Period>,
}

pub fn duration(ms: i64) -> String {
    duration_in(ms, Language::Fr)
}

pub fn duration_in(ms: i64, lang: Language) -> String {
    if ms <= 0 {
        return lang.text("Inconnue", "Unknown").into();
    }
    if ms < 1000 {
        return lang.text("Moins de 1 s", "Less than 1 s").into();
    }
    let secs = (ms + 500) / 1000;
    let mut parts = vec![];
    for (n, u) in [
        (secs / 3600, "h"),
        (secs / 60 % 60, "min"),
        (secs % 60, "s"),
    ] {
        if n > 0 {
            parts.push(format!("{n} {u}"))
        }
    }
    parts.join(" ")
}

pub fn local_stamp(s: &Session, ms: i64, fmt: &str) -> String {
    chrono::DateTime::from_timestamp_millis(ms.saturating_add(1000 * i64::from(s.meta.offset_s)))
        .map(|d| d.format(fmt).to_string())
        .unwrap_or_else(|| "n.d.".into())
}

pub fn zone(s: &Session) -> String {
    let seconds = s.meta.offset_s;
    let abs = seconds.unsigned_abs();
    if seconds == 0 {
        return "UTC".into();
    }
    format!(
        "UTC{}{:02}:{:02}",
        if seconds >= 0 { "+" } else { "-" },
        abs / 3600,
        abs % 3600 / 60
    )
}

pub fn span(s: &Session) -> String {
    span_in(s, Language::Fr)
}

pub fn span_in(s: &Session, lang: Language) -> String {
    let start = s.rounds.first().map_or(s.meta.started_ms, |r| r.at_ms);
    let end = s.rounds.last().map_or(start, |r| r.at_ms);
    let date = local_stamp(s, start, lang.text("%d/%m/%Y", "%Y-%m-%d"));
    let end_date = local_stamp(s, end, lang.text("%d/%m/%Y", "%Y-%m-%d"));
    let first = local_stamp(s, start, "%H:%M:%S");
    let last = local_stamp(s, end, "%H:%M:%S");
    if start == end {
        localized!(
            lang,
            "{date} à {first}  ({})",
            "{date} at {first}  ({})",
            zone(s)
        )
    } else if date == end_date {
        localized!(
            lang,
            "{date}  de {first} à {last}  ({})",
            "{date}  from {first} to {last}  ({})",
            zone(s)
        )
    } else {
        localized!(
            lang,
            "Du {date} à {first} au {end_date} à {last}  ({})",
            "From {date} at {first} to {end_date} at {last}  ({})",
            zone(s)
        )
    }
}

fn both(r: &Round, predicate: impl Fn(&Sample) -> bool) -> bool {
    let mut pairs = r
        .samples
        .iter()
        .filter(|x| x.method == Method::Tcp4 && x.outcome != Outcome::Unavailable);
    match (pairs.next(), pairs.next(), pairs.next()) {
        (Some(a), Some(b), None) => a.target != b.target && predicate(a) && predicate(b),
        _ => false,
    }
}

// Only compare successful connections in the same round. A long connection
// time is not the duration of an outage.
fn isolated_delays(s: &Session, lang: Language) -> Option<String> {
    let threshold = s.meta.settings.slow_ms as f64;
    let mut count = 0;
    let mut peak = None;
    for r in &s.rounds {
        if !both(r, |x| x.outcome == Outcome::Ok && x.ms.is_some()) {
            continue;
        }
        let mut delayed = r.samples.iter().filter_map(|x| {
            if x.method != Method::Tcp4 || !x.outcome.success() {
                return None;
            }
            x.ms.filter(|&ms| ms >= threshold)
                .map(|ms| (ms, &x.target, r.at_ms))
        });
        if let (Some(item), None) = (delayed.next(), delayed.next()) {
            count += 1;
            if peak.is_none_or(|(ms, _, _)| item.0 > ms) {
                peak = Some(item);
            }
        }
    }
    let (ms, target, at) = peak?;
    let when = local_stamp(s, at, lang.text("%d/%m à %H:%M:%S", "%Y-%m-%d at %H:%M:%S"));
    let frequency = if count == 1 {
        lang.text("Un contrôle a montré", "One check showed").into()
    } else {
        localized!(
            lang,
            "{count} contrôles ont montré",
            "{count} checks showed"
        )
    };
    Some(localized!(
        lang,
        "{frequency} un retard sur un seul des deux services. Délai \
         maximal de {ms:.0} ms vers {target} le {when}.",
        "{frequency} a delay on just one service. The longest delay was {ms:.0} ms for {target} on {when}."
    ))
}

// A slow episode needs two *consecutive* completed rounds. Silence is not a slow response.
pub(crate) fn periods(s: &Session, a: &Analysis) -> Vec<Period> {
    let mut rows: Vec<_> = a
        .events
        .iter()
        .filter(|e| e.rounds > 0)
        .map(|e| Period {
            start: e.start_ms,
            end: e.end_ms,
            resumed: e.recovery,
            slow: false,
        })
        .collect();
    if let Some(interval) = s.meta.interval_s {
        let slow = |r: &Round| {
            both(r, |x| {
                x.outcome == Outcome::Ok
                    && x.ms.is_some_and(|ms| ms >= s.meta.settings.slow_ms as f64)
            })
        };
        let continuous = |a: i64, b: i64| b > a && b - a <= interval as i64 * 1500;
        let mut i = 0;
        while i < s.rounds.len() {
            if !slow(&s.rounds[i]) {
                i += 1;
                continue;
            }
            let first = i;
            i += 1;
            while i < s.rounds.len()
                && continuous(s.rounds[i - 1].at_ms, s.rounds[i].at_ms)
                && slow(&s.rounds[i])
            {
                i += 1;
            }
            if i - first < 2 {
                continue;
            }
            let last = s.rounds[i - 1].at_ms;
            let recovery = s
                .rounds
                .get(i)
                .filter(|r| continuous(last, r.at_ms) && both(r, |x| x.outcome == Outcome::Ok));
            rows.push(Period {
                start: s.rounds[first].at_ms,
                end: recovery.map_or(last, |r| r.at_ms),
                resumed: recovery.is_some(),
                slow: true,
            })
        }
    }
    rows.sort_by_key(|e| e.start);
    rows
}

fn cut_count(n: usize, lang: Language) -> String {
    if n == 1 {
        lang.text(
            "Une interruption de connexion",
            "One connection interruption",
        )
        .into()
    } else {
        localized!(
            lang,
            "{n} interruptions de connexion",
            "{n} connection interruptions"
        )
    }
}

// A successful ping in a different round cannot locate a TCP failure.
#[derive(Default)]
struct Evidence {
    rounds: usize,
    gateway_ok: usize,
    gateway_failed: usize,
    other_replies: usize,
}

fn during(s: &Session, slow: bool) -> Evidence {
    let mut evidence = Evidence::default();
    for r in &s.rounds {
        if !both(r, |x| {
            if slow {
                x.outcome == Outcome::Ok
                    && x.ms.is_some_and(|t| t >= s.meta.settings.slow_ms as f64)
            } else {
                !x.outcome.success()
            }
        }) {
            continue;
        }
        evidence.rounds += 1;
        if let Some(g) = r
            .samples
            .iter()
            .find(|x| x.method == Method::Icmp4 && x.target == GATEWAY)
        {
            match g.outcome {
                Outcome::Ok => evidence.gateway_ok += 1,
                Outcome::Timeout | Outcome::Failed => evidence.gateway_failed += 1,
                _ => {}
            }
        }
        if !slow
            && r.samples.iter().any(|x| {
                x.target != GATEWAY
                    && matches!(x.method, Method::Icmp4 | Method::Tcp6 | Method::Https)
                    && x.outcome == Outcome::Ok
            })
        {
            evidence.other_replies += 1
        }
    }
    evidence
}

fn support(s: &Session, rows: &[Period], message: &str, lang: Language) -> String {
    let mut cuts = rows.iter().filter(|e| !e.slow);
    let date = |ms| local_stamp(s, ms, lang.text("%d/%m/%Y", "%Y-%m-%d"));
    let clock = |ms| local_stamp(s, ms, "%H:%M:%S");
    let when = |ms| localized!(lang, "le {} à {}", "on {} at {}", date(ms), clock(ms));
    let timing = match (cuts.next(), cuts.next()) {
        (Some(a), Some(b)) if date(a.start) == date(b.start) => {
            localized!(
                lang,
                "{} et à {}",
                "{} and at {}",
                when(a.start),
                clock(b.start)
            )
        }
        (Some(a), Some(b)) => {
            localized!(lang, "{} et {}", "{} and {}", when(a.start), when(b.start))
        }
        (Some(a), None) => when(a.start),
        _ => when(s.meta.started_ms),
    };
    let lead = if rows.iter().filter(|p| !p.slow).count() > 2 {
        lang.text("notamment ", "including ")
    } else {
        ""
    };
    localized!(
        lang,
        "J’ai eu des difficultés de connexion {lead}{timing}. {message} \
         Pouvez-vous vérifier ma ligne sur cette période ?",
        "I had connection problems {lead}{timing}. {message} Could you check my line for that period?"
    )
}

impl Summary {
    pub fn build(s: &Session, a: &Analysis) -> Self {
        Self::in_language(s, a, Language::Fr)
    }

    pub fn in_language(s: &Session, a: &Analysis, lang: Language) -> Self {
        let gateway = a.get(Method::Icmp4, GATEWAY);
        let responsive =
            gateway.is_some_and(|v| v.sent >= 2 && v.success == v.sent && v.unavailable == 0);
        let summary = Self {
            headline: lang.text("Résultat à confirmer", "More information needed").into(),
            lead: lang.text("Les mesures disponibles ne permettent pas encore de localiser le problème.", "These readings do not yet show where the problem is.")
                .into(),
            location: lang.text("Il manque une comparaison entre la box et les \
                       services Internet au moment du problème.", "We need to compare your router and the internet services at the time of the problem.")
                .into(),
            action: lang.text("Relancez le diagnostic rapide pendant la gêne, puis comparez \
                     avec un autre appareil connecté à la même box.", "Run a quick check when it happens again. Compare the results with another device on the same router.")
                .into(),
            share: None,
            local: if responsive {
                State::Responding
            } else {
                State::Unknown
            },
            remote: State::Unknown,
            periods: periods(s, a),
        };

        if s.meta.mode == "trace" {
            return summary.trace(s, lang);
        }

        // An outage can break DNS too. Check simultaneous failures first.
        let evidence = during(s, false);
        if evidence.rounds >= 2 {
            let gateway_seen = gateway.is_some_and(|g| g.success >= 2);
            return summary.interruption(s, a.incidents(), evidence, gateway_seen, lang);
        }

        let system = a.get(Method::SystemDns, "Système");
        let dns_problem = system.is_some_and(|d| {
            d.sent >= 2
                && (d.sent - d.success >= 2
                    || d.median
                        .is_some_and(|ms| ms >= s.meta.settings.slow_dns_ms as f64))
        });
        if dns_problem {
            return summary.dns_issue(s, a, lang);
        }
        if a.slow_rounds >= 2 {
            return summary.slow_connection(s, a.slow_rounds, lang);
        }
        if a.tcp_rounds >= 2 {
            return summary.tcp_results(s, a, responsive, lang);
        }

        let dns_ok = system.is_some_and(|r| r.success >= 2);
        summary.single_test(&s.meta.mode, responsive, dns_ok, lang)
    }

    fn trace(mut self, s: &Session, lang: Language) -> Self {
        let reached = s
            .rounds
            .iter()
            .flat_map(|r| &r.samples)
            .any(|m| m.outcome == Outcome::Ok);
        self.headline = if reached {
            lang.text("Le service testé a répondu", "The service responded")
        } else {
            lang.text("Le trajet reste incomplet", "The route is incomplete")
        }
        .into();
        self.lead = lang
            .text(
                "Ce test suit le chemin entre votre ordinateur et un seul service Internet.",
                "This test follows the route from your computer to one internet service.",
            )
            .into();
        self.location = if reached {
            lang.text("Le test est arrivé à destination. Les étapes silencieuses sur \
             le trajet n’indiquent pas forcément un problème.", "The test reached its destination. Some devices along the route may forward traffic without replying.")
        } else {
            lang.text("Des équipements peuvent ignorer les demandes de test. On ne \
             peut pas en déduire où la connexion s’arrête.", "Some devices ignore test requests. We cannot tell where the connection stopped.")
        }
        .into();
        self.action = lang
            .text(
                "Lancez un diagnostic rapide pour tester la box et \
                       deux services Internet en même temps.",
                "Run a quick check to test your router and two internet services at the same time.",
            )
            .into();
        self
    }

    fn interruption(
        mut self,
        s: &Session,
        count: usize,
        evidence: Evidence,
        gateway_seen: bool,
        lang: Language,
    ) -> Self {
        let n = evidence.rounds;
        self.remote = State::Problem;
        let recovered = self.periods.iter().filter(|x| !x.slow).all(|x| x.resumed);
        let total = self
            .periods
            .iter()
            .filter(|x| !x.slow)
            .map(|x| x.end - x.start)
            .sum::<i64>();
        self.headline = if evidence.other_replies > 0 {
            lang.text(
                "L’accès à certains services est perturbé",
                "Some services are hard to reach",
            )
            .into()
        } else if count > 0 {
            cut_count(count, lang)
        } else {
            lang.text(
                "Les deux services sont difficiles à joindre",
                "Both services are hard to reach",
            )
            .into()
        };
        self.lead = if count > 0 && recovered && evidence.other_replies == 0 {
            localized!(
                lang,
                "Google et Cloudflare sont restés injoignables pendant environ {} au total.",
                "Google and Cloudflare were both unreachable for about {} in total.",
                duration_in(total, lang)
            )
        } else if evidence.other_replies > 0 {
            lang.text(
                "Les deux connexions testées ont échoué ensemble. D’autres \
             échanges avec Internet ont tout de même réussi.",
                "Both connections failed at the same time, but other internet requests succeeded.",
            )
            .into()
        } else if count > 0 {
            lang.text("Les deux services sont restés injoignables sur plusieurs tests. \
             La fin de chaque incident n’est pas toujours connue.", "Both services were unreachable for several checks. Some interruptions had no recorded end time.")
                .into()
        } else {
            localized!(
                lang,
                "Sur {n} tests, votre ordinateur n’a pu se connecter ni à \
                 Google ni à Cloudflare. La durée est inconnue.",
                "Your computer could reach neither Google nor Cloudflare during {n} checks. The duration is unknown."
            )
        };
        if evidence.other_replies > 0 {
            self.location = lang.text("Une partie des connexions fonctionne encore. Un blocage de \
                             certaines applications ou un réglage réseau est possible.", "Some connections still work. A network setting or a restriction on certain applications could explain this.")
                .into();
            self.action = lang.text("Essayez les mêmes sites sur un autre appareil avec la même box. Si un \
                           seul appareil est touché, vérifiez ses réglages réseau.", "Try the same sites on a second device connected to this router. If only one device is affected, check its network settings.")
                .into();
        } else if evidence.gateway_ok == n {
            self.local = State::Responding;
            self.location = lang.text("La box répondait. Le problème semble se \
                             situer entre votre box et Internet.", "Your router responded. The problem is likely between your router and the internet.")
                .into();
            self.action = lang.text("Au prochain incident, testez le même site sur un téléphone relié \
                           au Wi-Fi de la box, données mobiles coupées. Si les deux \
                           appareils sont touchés, contactez votre opérateur.", "Next time, try the same site on a phone connected to your Wi-Fi with mobile data off. If both devices have trouble, contact your provider.")
                .into();
            if count > 0 {
                self.share = Some(support(
                    s,
                    &self.periods,
                    lang.text(
                        "Ma box répondait, mais Google et Cloudflare étaient injoignables.",
                        "My router was responding, but I could not reach Google or Cloudflare.",
                    ),
                    lang,
                ));
            }
        } else if evidence.gateway_failed == n && gateway_seen {
            self.local = State::Problem;
            self.remote = State::Unknown;
            self.location =
                lang.text("Votre ordinateur a perdu le contact avec la box en même temps que les \
                 services Internet. Vérifiez d’abord la liaison avec la box.", "Your computer lost contact with the router and the internet services at the same time. Check the link to your router first.")
                    .into();
            self.action = if s.meta.interface == "Wi-Fi" {
                lang.text("Rapprochez-vous de la box puis refaites le test avec un câble. Si le \
                 problème disparaît, le Wi-Fi est la piste principale.", "Move closer to your router, then try an Ethernet cable. If the problem goes away, Wi-Fi is the likely cause.")
            } else {
                lang.text("Essayez un autre câble ou un autre port de la box. Vérifiez aussi si \
                 un second appareil perd la connexion au même moment.", "Try another cable or router port. Check whether a second device loses its connection at the same time.")
            }
            .into();
        } else {
            self.local = State::Unknown;
            self.location = lang.text("La box ne répond pas assez souvent aux tests pour savoir si \
                             le problème vient de chez vous ou de la ligne.", "Your router did not respond often enough to tell whether the problem is at home or on the line.")
                .into();
            self.action = lang.text("Comparez avec un autre appareil sur la même box, puis \
                           refaites le test par câble. Si les deux échouent, \
                           signalez les horaires à votre opérateur.", "Try another device on the same router, then use an Ethernet cable. If both tests fail, tell your provider when this happened.")
                .into();
        }
        self
    }

    fn dns_issue(mut self, s: &Session, a: &Analysis, lang: Language) -> Self {
        let public_fast = a
            .groups
            .iter()
            .filter(|g| {
                g.method == Method::DnsUdp
                    && g.success >= 2
                    && g.median
                        .is_some_and(|ms| ms < s.meta.settings.slow_dns_ms as f64)
            })
            .count();
        self.headline = lang
            .text(
                "Les sites peuvent tarder à s’ouvrir",
                "Websites may take longer to open",
            )
            .into();
        self.lead = lang.text("Votre ordinateur a du mal à trouver l’adresse du site à partir de \
                     son nom. Cette étape précède l’ouverture de la page.", "Your computer has trouble finding the address of a website from its name. This happens before the page can load.")
            .into();
        self.location = if public_fast >= 2 {
            lang.text("Les deux annuaires Internet testés répondent rapidement. Le service de \
             recherche utilisé par votre ordinateur semble en cause.", "Both public lookup services responded quickly. The service your computer normally uses may be the cause.")
        } else if a.tcp_ok >= 2 {
            lang.text("Les connexions directes répondent. Le problème semble \
             concerner la recherche des adresses des sites.", "Direct connections work. The problem seems to be looking up website addresses.")
        } else {
            lang.text("La recherche d’adresses est perturbée. Il faut aussi \
             vérifier la connexion pour en déterminer la cause.", "Address lookups are unreliable. Check the connection too before drawing conclusions.")
        }
        .into();
        self.action = lang.text("Choisissez « Noms des sites » puis essayez les mêmes sites \
                       sur un autre appareil. Si le problème touche un seul \
                       appareil, vérifiez sa configuration réseau.", "Choose DNS lookup, then try the same websites on another device. If only one device is affected, check its network settings.")
            .into();
        self
    }

    fn slow_connection(mut self, s: &Session, rounds: usize, lang: Language) -> Self {
        let evidence = during(s, true);
        self.headline = lang
            .text(
                "La connexion ralentit par moments",
                "The connection slows down at times",
            )
            .into();
        self.lead = localized!(
            lang,
            "Les deux services ont mis plus de temps que prévu à répondre lors \
             de {} tests. Les échanges ont tout de même abouti.",
            "Both services took longer than expected to respond during {} checks. The connections still succeeded.",
            rounds
        );
        self.remote = State::Problem;
        self.location = if evidence.rounds == evidence.gateway_ok && evidence.rounds > 0 {
            lang.text("Votre box restait joignable pendant les lenteurs. Le délai peut venir de la \
             liaison locale, de la ligne ou du trajet vers les services.", "Your router responded during the slowdowns. The delay could be on your network, on the line or along the route to the services.")
        } else {
            lang.text("Les deux services ralentissent ensemble. Une comparaison par \
             câble permet de vérifier si le Wi-Fi joue un rôle.", "Both services slowed down together. Repeat the test with a cable to see whether Wi-Fi is a factor.")
        }
        .into();
        self.action = lang.text("Mettez les téléchargements en pause et refaites le test par câble. \
                       Notez si les lenteurs reviennent aux mêmes heures.", "Pause downloads and test again over Ethernet. Note whether the slowdowns happen at the same times each day.")
            .into();
        self
    }

    fn tcp_results(mut self, s: &Session, a: &Analysis, responsive: bool, lang: Language) -> Self {
        let failures = a.tcp_rounds - a.tcp_ok;
        if let Some(t) = a
            .groups
            .iter()
            .find(|v| v.method == Method::Tcp4 && v.sent >= 2 && v.success == 0)
            && a.tcp_ok >= 2
        {
            self.remote = State::Problem;
            self.headline = lang
                .text(
                    "Un seul service reste injoignable",
                    "One service is unreachable",
                )
                .into();
            self.lead = localized!(
                lang,
                "La connexion à {} a échoué à chaque essai. L’autre service Internet a répondu.",
                "Every attempt to reach {} failed. The other internet service responded.",
                t.target
            );
            self.location = lang.text("L’accès à Internet fonctionne au moins en partie. Le problème \
                             peut concerner ce service ou le chemin pour y accéder.", "Part of your internet connection is working. The problem could be with that service or the route to it.")
                .into();
            self.action =
                lang.text("Essayez d’autres sites, puis le même service sur un second appareil. Si \
                           lui seul reste inaccessible, signalez son nom au support.", "Try other sites, then try the same service on another device. If only that service fails, give its name to support.")
                    .into();
        } else if failures > 0
            || a.groups
                .iter()
                .any(|g| g.method == Method::Tcp4 && g.success < g.sent)
        {
            self.remote = State::Problem;
            self.headline = lang
                .text("Certains essais ont échoué", "Some attempts failed")
                .into();
            self.lead = lang.text("Des connexions ont abouti et d’autres ont échoué. Les \
                         mesures ne montrent pas d’interruption prolongée.", "Some connections worked and others failed. The readings show no sustained interruption.")
                .into();
            self.location = lang
                .text(
                    "Des échecs isolés ne suffisent pas à localiser le problème.",
                    "Isolated failures are not enough to locate the problem.",
                )
                .into();
            self.action = lang.text("Lancez la surveillance pendant une heure au \
                           moment où vous rencontrez le problème.", "Monitor your connection for an hour around the time the problem usually occurs.")
                .into();
        } else if let Some(test) = a.failed_checks().next() {
            let other = a.failed_checks().find(|x| {
                x.method == test.method && x.target != test.target && x.sent == test.sent
            });
            let targets = if let Some(second) = other {
                localized!(
                    lang,
                    "{} et {}",
                    "{} and {}",
                    lang.label(&test.target),
                    lang.label(&second.target)
                )
            } else {
                lang.label(&test.target).to_owned()
            };
            self.headline = lang
                .text(
                    "Un test complémentaire a échoué",
                    "An additional check failed",
                )
                .into();
            let name = match test.method {
                Method::Tcp6 => lang.text("La connexion en IPv6", "The IPv6 connection"),
                Method::Https => lang.text(
                    "La recherche d’adresse par HTTPS",
                    "The DNS lookup over HTTPS",
                ),
                Method::DnsUdp => lang.text(
                    "La recherche d’adresse par DNS direct",
                    "The direct DNS lookup",
                ),
                _ => lang.text("La recherche d’adresse", "The address lookup"),
            };
            self.lead = localized!(
                lang,
                "{name} vers {targets} a échoué lors des {} essais. Les \
                 deux services restent joignables en IPv4.",
                "{name} for {targets} failed on all {} attempts. Both services still responded over IPv4.",
                test.sent
            );
            self.location = lang.text("Ce problème concerne une façon de se connecter. Les \
                             mesures ne montrent pas de coupure générale.", "One connection method is affected. The results do not indicate a general outage.")
                .into();
            self.action = lang.text("Essayez vos sites habituels sur un autre appareil. La page 4 du \
                           rapport complet détaille les résultats de chaque test.", "Try your usual sites on another device. Page 4 of the full report shows the results for each test.")
                .into();
        } else if a.slow_rounds == 0
            && let Some(note) = isolated_delays(s, lang)
        {
            self.remote = State::Responding;
            self.headline = lang
                .text("Les deux services ont répondu", "Both services responded")
                .into();
            self.lead = note;
            self.location = lang.text("L’autre service répondait rapidement au même moment. Ces délais ne \
                             suffisent pas à identifier la cause ou à conclure à une coupure.", "The other service responded quickly at the same time. These delays alone cannot pinpoint the cause or confirm an outage.")
                .into();
            self.action = lang.text("Si un site est lent, notez l’heure et ouvrez-le sur un autre appareil \
                           connecté à la même box. Comparez ensuite avec un câble si possible.", "If a site is slow, note the time and try it on another device using the same router. Compare with Ethernet if possible.")
                .into();
        } else {
            self.remote = State::Responding;
            self.headline = lang
                .text(
                    "Les deux services Internet répondent",
                    "Both internet services responded",
                )
                .into();
            self.lead = lang.text("Aucune interruption d’accès aux deux services testés \
                         n’a été observée pendant les mesures.", "We saw no simultaneous loss of access to the two services during these checks.")
                .into();
            self.location = if responsive {
                lang.text("La box et les services Internet ont répondu. Si un seul site pose \
                 problème, le souci peut venir de ce site ou de l’application.", "The router and both services responded. If only one site is affected, the problem may be with the site or the app.")
            } else {
                lang.text("L’accès aux services fonctionne. La box peut ignorer certaines \
                 demandes de test tout en laissant passer les connexions.", "The services are reachable. A router can ignore test requests while still passing traffic.")
            }
            .into();
            self.action = lang.text("Si la gêne revient, lancez la surveillance pendant une heure et \
                           notez le nom du site ou de l’application concernée.", "If the problem returns, monitor your connection for an hour. Note which website or app is affected.")
                .into();
        }
        self
    }

    fn single_test(mut self, mode: &str, responsive: bool, dns_ok: bool, lang: Language) -> Self {
        if mode == "check --local" {
            if responsive {
                self.headline = lang
                    .text("Votre box répond", "Your router responded")
                    .into();
                self.lead = lang.text("La liaison entre votre ordinateur et la box fonctionne pendant \
                             ce test. L’accès à Internet n’a pas été testé.", "Your computer could reach the router during this test. Internet access was not tested.")
                    .into();
                self.location = lang.text("Le test s’arrête à la box. Il ne permet pas de savoir ce \
                     qui se passe sur la ligne ou du côté des sites.", "This test ends at your router. It cannot show what happens on the line or at the websites.")
                    .into();
            } else {
                self.headline = lang
                    .text(
                        "Liaison avec la box à vérifier",
                        "Check the link to your router",
                    )
                    .into();
                self.lead = lang.text("NetDoctor n’a pas pu confirmer une liaison régulière avec la \
                             box. Certaines box ignorent les demandes de test.", "NetDoctor could not confirm a steady connection to the router. Some routers ignore these requests.")
                    .into();
            }
            self.action = lang
                .text(
                    "Vérifiez votre connexion au Wi-Fi ou le branchement du \
                           câble, puis lancez le diagnostic rapide.",
                    "Check your Wi-Fi connection or cable, then run a quick check.",
                )
                .into();
        } else if mode == "dns" && dns_ok {
            self.headline = lang
                .text("La recherche d’adresse fonctionne", "Address lookup works")
                .into();
            self.lead = lang.text("Votre ordinateur a retrouvé l’adresse du site testé. Ce \
                         test vérifie seulement la recherche d’adresse.", "Your computer found the address of the test site. This check only tests name lookup.")
                .into();
            self.location = lang.text("La suite du trajet jusqu’au site reste à vérifier. Le \
                             détail compare les services de recherche utilisés.", "The rest of the connection to the site still needs to be checked. The detailed results compare lookup services.")
                .into();
            self.action = lang.text("Si des pages refusent de s’ouvrir, lancez le diagnostic rapide \
                           et essayez les mêmes pages sur un autre appareil.", "If pages still do not open, run a quick check and try the same pages on a second device.")
                .into();
        } else if mode == "ping" {
            self.headline = lang
                .text("Test de réponse des équipements", "Device response test")
                .into();
            self.lead = lang.text("Ce test demande aux équipements de répondre à un court message. Certains \
                         peuvent ignorer ce message même si les sites fonctionnent.", "This test sends a short message to each device. Some devices may ignore it even when websites are working.")
                .into();
            self.location = lang
                .text(
                    "Le test seul ne permet pas de confirmer une coupure de la ligne.",
                    "This test alone cannot confirm an outage on your line.",
                )
                .into();
        }
        self
    }
}
