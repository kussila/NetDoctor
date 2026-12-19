//! The desktop app, CLI and PDF use the same interpretation of a session.

use crate::{analysis::Analysis, model::*};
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
    if ms <= 0 {
        return "Inconnue".into();
    }
    if ms < 1000 {
        return "Moins de 1 s".into();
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
    let start = s.rounds.first().map_or(s.meta.started_ms, |r| r.at_ms);
    let end = s.rounds.last().map_or(start, |r| r.at_ms);
    let date = local_stamp(s, start, "%d/%m/%Y");
    let end_date = local_stamp(s, end, "%d/%m/%Y");
    let first = local_stamp(s, start, "%H:%M:%S");
    let last = local_stamp(s, end, "%H:%M:%S");
    if start == end {
        format!("{date} à {first}  ({})", zone(s))
    } else if date == end_date {
        format!("{date}  de {first} à {last}  ({})", zone(s))
    } else {
        format!("Du {date} à {first} au {end_date} à {last}  ({})", zone(s))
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
fn isolated_delays(s: &Session) -> Option<String> {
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
    let when = local_stamp(s, at, "%d/%m à %H:%M:%S");
    let frequency = if count == 1 {
        "Un contrôle a montré".into()
    } else {
        format!("{count} contrôles ont montré")
    };
    Some(format!(
        "{frequency} un retard sur un seul des deux services. Délai \
         maximal de {ms:.0} ms vers {target} le {when}."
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

fn cut_count(n: usize) -> String {
    if n == 1 {
        "Une interruption de connexion".into()
    } else {
        format!("{n} interruptions de connexion")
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

fn support(s: &Session, rows: &[Period], message: &str) -> String {
    let mut cuts = rows.iter().filter(|e| !e.slow);
    let date = |ms| local_stamp(s, ms, "%d/%m/%Y");
    let clock = |ms| local_stamp(s, ms, "%H:%M:%S");
    let when = |ms| format!("le {} à {}", date(ms), clock(ms));
    let timing = match (cuts.next(), cuts.next()) {
        (Some(a), Some(b)) if date(a.start) == date(b.start) => {
            format!("{} et à {}", when(a.start), clock(b.start))
        }
        (Some(a), Some(b)) => format!("{} et {}", when(a.start), when(b.start)),
        (Some(a), None) => when(a.start),
        _ => when(s.meta.started_ms),
    };
    let lead = if rows.iter().filter(|p| !p.slow).count() > 2 {
        "notamment "
    } else {
        ""
    };
    format!(
        "J’ai eu des difficultés de connexion {lead}{timing}. {message} \
         Pouvez-vous vérifier ma ligne sur cette période ?"
    )
}

impl Summary {
    pub fn build(s: &Session, a: &Analysis) -> Self {
        let gateway = a.get(Method::Icmp4, GATEWAY);
        let responsive =
            gateway.is_some_and(|v| v.sent >= 2 && v.success == v.sent && v.unavailable == 0);
        let summary = Self {
            headline: "Résultat à confirmer".into(),
            lead: "Les mesures disponibles ne permettent pas encore de localiser le problème."
                .into(),
            location: "Il manque une comparaison entre la box et les \
                       services Internet au moment du problème."
                .into(),
            action: "Relancez le diagnostic rapide pendant la gêne, puis comparez \
                     avec un autre appareil connecté à la même box."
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
            return summary.trace(s);
        }

        // An outage can break DNS too. Check simultaneous failures first.
        let evidence = during(s, false);
        if evidence.rounds >= 2 {
            let gateway_seen = gateway.is_some_and(|g| g.success >= 2);
            return summary.interruption(s, a.incidents(), evidence, gateway_seen);
        }

        let system = a.get(Method::SystemDns, "Système");
        let dns_problem = system.is_some_and(|d| {
            d.sent >= 2
                && (d.sent - d.success >= 2
                    || d.median
                        .is_some_and(|ms| ms >= s.meta.settings.slow_dns_ms as f64))
        });
        if dns_problem {
            return summary.dns_issue(s, a);
        }
        if a.slow_rounds >= 2 {
            return summary.slow_connection(s, a.slow_rounds);
        }
        if a.tcp_rounds >= 2 {
            return summary.tcp_results(s, a, responsive);
        }

        let dns_ok = system.is_some_and(|r| r.success >= 2);
        summary.single_test(&s.meta.mode, responsive, dns_ok)
    }

    fn trace(mut self, s: &Session) -> Self {
        let reached = s
            .rounds
            .iter()
            .flat_map(|r| &r.samples)
            .any(|m| m.outcome == Outcome::Ok);
        self.headline = if reached {
            "Le service testé a répondu"
        } else {
            "Le trajet reste incomplet"
        }
        .into();
        self.lead =
            "Ce test suit le chemin entre votre ordinateur et un seul service Internet.".into();
        self.location = if reached {
            "Le test est arrivé à destination. Les étapes silencieuses sur \
             le trajet n’indiquent pas forcément un problème."
        } else {
            "Des équipements peuvent ignorer les demandes de test. On ne \
             peut pas en déduire où la connexion s’arrête."
        }
        .into();
        self.action = "Lancez un diagnostic rapide pour tester la box et \
                       deux services Internet en même temps."
            .into();
        self
    }

    fn interruption(
        mut self,
        s: &Session,
        count: usize,
        evidence: Evidence,
        gateway_seen: bool,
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
            "L’accès à certains services est perturbé".into()
        } else if count > 0 {
            cut_count(count)
        } else {
            "Les deux services sont difficiles à joindre".into()
        };
        self.lead = if count > 0 && recovered && evidence.other_replies == 0 {
            format!(
                "Google et Cloudflare sont restés injoignables pendant environ {} au total.",
                duration(total)
            )
        } else if evidence.other_replies > 0 {
            "Les deux connexions testées ont échoué ensemble. D’autres \
             échanges avec Internet ont tout de même réussi."
                .into()
        } else if count > 0 {
            "Les deux services sont restés injoignables sur plusieurs tests. \
             La fin de chaque incident n’est pas toujours connue."
                .into()
        } else {
            format!(
                "Sur {n} tests, votre ordinateur n’a pu se connecter ni à \
                 Google ni à Cloudflare. La durée est inconnue."
            )
        };
        if evidence.other_replies > 0 {
            self.location = "Une partie des connexions fonctionne encore. Un blocage de \
                             certaines applications ou un réglage réseau est possible."
                .into();
            self.action = "Essayez les mêmes sites sur un autre appareil avec la même box. Si un \
                           seul appareil est touché, vérifiez ses réglages réseau."
                .into();
        } else if evidence.gateway_ok == n {
            self.local = State::Responding;
            self.location = "La box répondait. Le problème semble se \
                             situer entre votre box et Internet."
                .into();
            self.action = "Au prochain incident, testez le même site sur un téléphone relié \
                           au Wi-Fi de la box, données mobiles coupées. Si les deux \
                           appareils sont touchés, contactez votre opérateur."
                .into();
            if count > 0 {
                self.share = Some(support(
                    s,
                    &self.periods,
                    "Ma box répondait, mais Google et Cloudflare étaient injoignables.",
                ));
            }
        } else if evidence.gateway_failed == n && gateway_seen {
            self.local = State::Problem;
            self.remote = State::Unknown;
            self.location =
                "Votre ordinateur a perdu le contact avec la box en même temps que les \
                 services Internet. Vérifiez d’abord la liaison avec la box."
                    .into();
            self.action = if s.meta.interface == "Wi-Fi" {
                "Rapprochez-vous de la box puis refaites le test avec un câble. Si le \
                 problème disparaît, le Wi-Fi est la piste principale."
            } else {
                "Essayez un autre câble ou un autre port de la box. Vérifiez aussi si \
                 un second appareil perd la connexion au même moment."
            }
            .into();
        } else {
            self.local = State::Unknown;
            self.location = "La box ne répond pas assez souvent aux tests pour savoir si \
                             le problème vient de chez vous ou de la ligne."
                .into();
            self.action = "Comparez avec un autre appareil sur la même box, puis \
                           refaites le test par câble. Si les deux échouent, \
                           signalez les horaires à votre opérateur."
                .into();
        }
        self
    }

    fn dns_issue(mut self, s: &Session, a: &Analysis) -> Self {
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
        self.headline = "Les sites peuvent tarder à s’ouvrir".into();
        self.lead = "Votre ordinateur a du mal à trouver l’adresse du site à partir de \
                     son nom. Cette étape précède l’ouverture de la page."
            .into();
        self.location = if public_fast >= 2 {
            "Les deux annuaires Internet testés répondent rapidement. Le service de \
             recherche utilisé par votre ordinateur semble en cause."
        } else if a.tcp_ok >= 2 {
            "Les connexions directes répondent. Le problème semble \
             concerner la recherche des adresses des sites."
        } else {
            "La recherche d’adresses est perturbée. Il faut aussi \
             vérifier la connexion pour en déterminer la cause."
        }
        .into();
        self.action = "Utilisez « Comparer les DNS » puis essayez les mêmes sites \
                       sur un autre appareil. Si le problème touche un seul \
                       appareil, vérifiez sa configuration réseau."
            .into();
        self
    }

    fn slow_connection(mut self, s: &Session, rounds: usize) -> Self {
        let evidence = during(s, true);
        self.headline = "La connexion ralentit par moments".into();
        self.lead = format!(
            "Les deux services ont mis plus de temps que prévu à répondre lors \
             de {} tests. Les échanges ont tout de même abouti.",
            rounds
        );
        self.remote = State::Problem;
        self.location = if evidence.rounds == evidence.gateway_ok && evidence.rounds > 0 {
            "Votre box restait joignable pendant les lenteurs. Le délai peut venir de la \
             liaison locale, de la ligne ou du trajet vers les services."
        } else {
            "Les deux services ralentissent ensemble. Une comparaison par \
             câble permet de vérifier si le Wi-Fi joue un rôle."
        }
        .into();
        self.action = "Mettez les téléchargements en pause et refaites le test par câble. \
                       Notez si les lenteurs reviennent aux mêmes heures."
            .into();
        self
    }

    fn tcp_results(mut self, s: &Session, a: &Analysis, responsive: bool) -> Self {
        let failures = a.tcp_rounds - a.tcp_ok;
        if let Some(t) = a
            .groups
            .iter()
            .find(|v| v.method == Method::Tcp4 && v.sent >= 2 && v.success == 0)
            && a.tcp_ok >= 2
        {
            self.remote = State::Problem;
            self.headline = "Un seul service reste injoignable".into();
            self.lead = format!(
                "La connexion à {} a échoué à chaque essai. L’autre service Internet a répondu.",
                t.target
            );
            self.location = "L’accès à Internet fonctionne au moins en partie. Le problème \
                             peut concerner ce service ou le chemin pour y accéder."
                .into();
            self.action =
                "Essayez d’autres sites, puis le même service sur un second appareil. Si \
                           lui seul reste inaccessible, signalez son nom au support."
                    .into();
        } else if failures > 0
            || a.groups
                .iter()
                .any(|g| g.method == Method::Tcp4 && g.success < g.sent)
        {
            self.remote = State::Problem;
            self.headline = "Certains essais ont échoué".into();
            self.lead = "Des connexions ont abouti et d’autres ont échoué. Les \
                         mesures ne montrent pas d’interruption prolongée."
                .into();
            self.location = "Des échecs isolés ne suffisent pas à localiser le problème.".into();
            self.action = "Lancez la surveillance pendant une heure au \
                           moment où vous rencontrez le problème."
                .into();
        } else if let Some(test) = a.failed_checks().next() {
            let other = a.failed_checks().find(|x| {
                x.method == test.method && x.target != test.target && x.sent == test.sent
            });
            let targets = if let Some(second) = other {
                format!("{} et {}", test.target, second.target)
            } else {
                test.target.clone()
            };
            self.headline = "Un test complémentaire a échoué".into();
            let name = match test.method {
                Method::Tcp6 => "La connexion en IPv6",
                Method::Https => "La recherche d’adresse par HTTPS",
                Method::DnsUdp => "La recherche d’adresse par DNS direct",
                _ => "La recherche d’adresse",
            };
            self.lead = format!(
                "{name} vers {targets} a échoué lors des {} essais. Les \
                 deux services restent joignables en IPv4.",
                test.sent
            );
            self.location = "Ce problème concerne une façon de se connecter. Les \
                             mesures ne montrent pas de coupure générale."
                .into();
            self.action = "Essayez vos sites habituels sur un autre appareil. La page 4 du \
                           rapport complet détaille les résultats de chaque test."
                .into();
        } else if a.slow_rounds == 0
            && let Some(note) = isolated_delays(s)
        {
            self.remote = State::Responding;
            self.headline = "Les deux services ont répondu".into();
            self.lead = note;
            self.location = "L’autre service répondait rapidement au même moment. Ces délais ne \
                             suffisent pas à identifier la cause ou à conclure à une coupure."
                .into();
            self.action = "Si un site est lent, notez l’heure et ouvrez-le sur un autre appareil \
                           connecté à la même box. Comparez ensuite avec un câble si possible."
                .into();
        } else {
            self.remote = State::Responding;
            self.headline = "Les deux services Internet répondent".into();
            self.lead = "Aucune interruption d’accès aux deux services testés \
                         n’a été observée pendant les mesures."
                .into();
            self.location = if responsive {
                "La box et les services Internet ont répondu. Si un seul site pose \
                 problème, le souci peut venir de ce site ou de l’application."
            } else {
                "L’accès aux services fonctionne. La box peut ignorer certaines \
                 demandes de test tout en laissant passer les connexions."
            }
            .into();
            self.action = "Si la gêne revient, lancez la surveillance pendant une heure et \
                           notez le nom du site ou de l’application concernée."
                .into();
        }
        self
    }

    fn single_test(mut self, mode: &str, responsive: bool, dns_ok: bool) -> Self {
        if mode == "check --local" {
            if responsive {
                self.headline = "Votre box répond".into();
                self.lead = "La liaison entre votre ordinateur et la box fonctionne pendant \
                             ce test. L’accès à Internet n’a pas été testé."
                    .into();
                self.location = "Le test s’arrête à la box. Il ne permet pas de savoir ce \
                     qui se passe sur la ligne ou du côté des sites."
                    .into();
            } else {
                self.headline = "Liaison avec la box à vérifier".into();
                self.lead = "NetDoctor n’a pas pu confirmer une liaison régulière avec la \
                             box. Certaines box ignorent les demandes de test."
                    .into();
            }
            self.action = "Vérifiez votre connexion au Wi-Fi ou le branchement du \
                           câble, puis lancez le diagnostic rapide."
                .into();
        } else if mode == "dns" && dns_ok {
            self.headline = "La recherche d’adresse fonctionne".into();
            self.lead = "Votre ordinateur a retrouvé l’adresse du site testé. Ce \
                         test vérifie seulement la recherche d’adresse."
                .into();
            self.location = "La suite du trajet jusqu’au site reste à vérifier. Le \
                             détail compare les services de recherche utilisés."
                .into();
            self.action = "Si des pages refusent de s’ouvrir, lancez le diagnostic rapide \
                           et essayez les mêmes pages sur un autre appareil."
                .into();
        } else if mode == "ping" {
            self.headline = "Test de réponse des équipements".into();
            self.lead = "Ce test demande aux équipements de répondre à un court message. Certains \
                         peuvent ignorer ce message même si les sites fonctionnent."
                .into();
            self.location =
                "Le test seul ne permet pas de confirmer une coupure de la ligne.".into();
        }
        self
    }
}
