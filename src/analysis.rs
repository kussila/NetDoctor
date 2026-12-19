//! Per-target statistics and detection of consecutive TCP failures.

use crate::model::*;
use serde::Serialize;
use std::collections::BTreeMap;

pub fn value(x: Option<f64>) -> String {
    crate::language::Language::Fr.value(x)
}

#[derive(Clone, Debug, Serialize)]
pub struct Stats {
    pub method: Method,
    pub target: String,
    pub sent: usize,
    pub success: usize,
    pub unavailable: usize,
    pub mean: Option<f64>,
    pub median: Option<f64>,
    pub p95: Option<f64>,
    pub jitter: Option<f64>,
    pub errors_pct: Option<f64>,
}

fn avg(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn describe(method: Method, target: &str, items: Vec<(usize, &Sample)>) -> Stats {
    let count = items.len();
    let unavailable = items
        .iter()
        .filter(|(_, s)| s.outcome == Outcome::Unavailable)
        .count();
    let sent = count - unavailable;
    let mut times = Vec::new();
    let mut changes = Vec::new();
    let mut last: Option<(usize, f64)> = None;
    for (i, s) in items {
        if let Some(ms) = s.ms.filter(|_| s.outcome.success()) {
            if let Some((j, t)) = last
                && j + 1 == i
            {
                changes.push((ms - t).abs())
            }
            times.push(ms);
            last = Some((i, ms));
        } else {
            last = None
        }
    }
    times.sort_by(f64::total_cmp);
    let n = times.len();
    let median = (n > 0).then(|| (times[n / 2] + times[(n - 1) / 2]) / 2.0);
    let p95 = (n >= 20).then(|| times[(95 * n).div_ceil(100) - 1]);
    Stats {
        method,
        target: target.into(),
        sent,
        success: n,
        unavailable,
        mean: avg(&times),
        median,
        p95,
        jitter: avg(&changes),
        errors_pct: (sent > 0).then(|| 100.0 * (sent - n) as f64 / sent as f64),
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Event {
    pub kind: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub recovery: bool,
    pub rounds: usize,
}

#[derive(Debug, Serialize)]
pub struct Analysis {
    pub groups: Vec<Stats>,
    pub events: Vec<Event>,
    pub tcp_rounds: usize,
    pub tcp_ok: usize,
    pub notes: Vec<String>,
    pub slow_rounds: usize,
}

impl Analysis {
    pub fn availability(&self) -> Option<f64> {
        (self.tcp_rounds > 0).then(|| 100.0 * self.tcp_ok as f64 / self.tcp_rounds as f64)
    }

    pub fn get(&self, m: Method, t: &str) -> Option<&Stats> {
        self.groups.iter().find(|s| s.method == m && s.target == t)
    }

    /// Only count repeated, measurable failures. A missing test is inconclusive.
    pub fn failed_checks(&self) -> impl Iterator<Item = &Stats> {
        self.groups.iter().filter(|g| {
            matches!(
                g.method,
                Method::Https | Method::Tcp6 | Method::DnsUdp | Method::SystemDns
            ) && g.sent >= 2
                && g.success == 0
        })
    }

    pub fn incidents(&self) -> usize {
        self.events.iter().filter(|e| e.rounds > 0).count()
    }
}

#[derive(Default)]
pub struct Tracker {
    pub seen: usize,
    pub ok: usize,
    pub slow: usize,
    previous: Option<i64>,
    run: Option<(i64, usize)>,
    pub events: Vec<Event>,
}

impl Tracker {
    fn close(&mut self, end: i64, recovery: bool) {
        if let Some((start, n)) = self.run.take()
            && n >= 2
        {
            self.events.push(Event {
                kind: "Échecs TCP simultanés".into(),
                start_ms: start,
                end_ms: end,
                recovery,
                rounds: n,
            });
        }
    }

    /// Returns true at a time discontinuity. Never join observations across sleep.
    pub fn add(&mut self, meta: &Meta, r: &Round) -> bool {
        let mut gap = false;
        if let (Some(prev), Some(step)) = (self.previous, meta.interval_s)
            && (r.at_ms - prev > step as i64 * 1500 || r.at_ms < prev)
        {
            self.close(prev, false);
            self.events.push(Event {
                kind: if r.at_ms < prev {
                    "Horloge modifiée"
                } else {
                    "Mesures interrompues"
                }
                .into(),
                start_ms: prev,
                end_ms: r.at_ms,
                recovery: false,
                rounds: 0,
            });
            gap = true;
        }
        let last_observed = self.previous.replace(r.at_ms);
        let v: Vec<_> = r
            .samples
            .iter()
            .filter(|s| s.method == Method::Tcp4 && s.outcome != Outcome::Unavailable)
            .collect();
        if v.len() == 2 && v[0].target != v[1].target {
            self.seen += 1;
            if v.iter().any(|s| s.outcome == Outcome::Ok) {
                self.ok += 1;
                self.close(r.at_ms, true);
                if v.iter()
                    .all(|s| s.ms.is_some_and(|t| t >= meta.settings.slow_ms as f64))
                {
                    self.slow += 1
                }
            } else if meta.interval_s.is_some() {
                self.run.get_or_insert((r.at_ms, 0)).1 += 1;
            }
        } else if let Some(last) = last_observed {
            self.close(last, false);
        }
        gap
    }

    fn finish(&mut self) {
        self.close(self.previous.unwrap_or_default(), false)
    }
}

pub fn analyze(session: &Session) -> Analysis {
    analyze_in(session, crate::language::Language::Fr)
}

pub fn analyze_in(session: &Session, lang: crate::language::Language) -> Analysis {
    let mut tracker = Tracker::default();
    let mut grouped = BTreeMap::<(Method, &str), Vec<(usize, &Sample)>>::new();
    let mut index = 0;
    for round in &session.rounds {
        if tracker.add(&session.meta, round) {
            index += 1
        }
        for s in &round.samples {
            if s.method != Method::Trace {
                grouped
                    .entry((s.method, &s.target))
                    .or_default()
                    .push((index, s));
            }
        }
        index += 1;
    }
    tracker.finish();
    let groups: Vec<_> = grouped
        .into_iter()
        .map(|((method, name), v)| describe(method, name, v))
        .collect();
    let mut a = Analysis {
        groups,
        events: tracker.events,
        tcp_rounds: tracker.seen,
        tcp_ok: tracker.ok,
        notes: vec![],
        slow_rounds: tracker.slow,
    };
    let cfg = &session.meta.settings;
    if session.meta.mode == "trace" {
        let reached = session
            .rounds
            .iter()
            .flat_map(|r| &r.samples)
            .any(|s| s.outcome == Outcome::Ok);
        a.notes.push(
            if reached {
                lang.text(
                    "La destination a répondu au dernier saut.",
                    "The destination replied at the final hop.",
                )
            } else {
                lang.text(
                    "La trace est incomplète. La destination n’a pas été confirmée.",
                    "The route is incomplete. The destination did not confirm receipt.",
                )
            }
            .into(),
        );
        a.notes.push(
            lang.text(
                "Un saut silencieux ne démontre pas une perte de trafic.",
                "A silent hop does not prove traffic was lost.",
            )
            .into(),
        );
        return a;
    }
    let bad_local = a
        .get(Method::Icmp4, GATEWAY)
        .is_some_and(|s| s.sent >= 3 && s.success > 0 && s.sent - s.success >= 2);
    if a.incidents() > 0 || (a.tcp_rounds >= 3 && a.tcp_rounds - a.tcp_ok >= 2) {
        a.notes.push(
            lang.text(
                "Plusieurs échecs simultanés vers les deux services TCP.",
                "Both TCP services failed at the same time on several checks.",
            )
            .into(),
        );
        a.notes.push(
            if bad_local {
                lang.text(
                    "Passerelle irrégulière. Vérifier le Wi-Fi, le câble et le routeur.",
                    "The gateway did not respond consistently. Check Wi-Fi, cable and router.",
                )
            } else {
                lang.text(
                    "Vérifier le routeur, le VPN et le filtrage avant de conclure.",
                    "Check the router, VPN and filtering settings before drawing conclusions.",
                )
            }
            .into(),
        );
    } else if a.tcp_ok > 0
        && a.groups
            .iter()
            .any(|g| g.method == Method::Icmp4 && g.sent >= 2 && g.success == 0)
    {
        a.notes.push(
            lang.text(
                "TCP a répondu malgré des échos absents. Filtrage ICMP possible.",
                "TCP worked despite missing echoes. ICMP may be filtered.",
            )
            .into(),
        );
    }
    if a.slow_rounds >= 2 {
        a.notes.push(
            lang.text(
                "Délais TCP élevés sur les deux services. Répéter à une autre heure.",
                "Both TCP services were slow. Repeat at a different time.",
            )
            .into(),
        );
    }
    if a.get(Method::SystemDns, "Système").is_some_and(|s| {
        s.sent >= 3
            && (s.sent - s.success >= 2 || s.median.is_some_and(|v| v >= cfg.slow_dns_ms as f64))
    }) {
        a.notes.push(
            lang.text(
                "Résolution système lente ou irrégulière. Comparer les DNS et leur cache.",
                "System DNS is slow or inconsistent. Compare the DNS services and their caches.",
            )
            .into(),
        );
    }
    if a.groups.iter().any(|g| {
        g.method == Method::Icmp4
            && g.success >= 3
            && g.jitter.is_some_and(|j| j >= cfg.jitter_ms as f64)
    }) {
        a.notes.push(
            lang.text(
                "Variabilité ICMP élevée. Comparer les mesures en Ethernet et en Wi-Fi.",
                "ICMP times vary widely. Compare Ethernet and Wi-Fi.",
            )
            .into(),
        );
    }
    if a.groups
        .iter()
        .any(|g| g.method == Method::Tcp4 && g.sent >= 3 && g.success == 0)
        && a.tcp_ok >= 2
    {
        a.notes.push(
            lang.text(
                "Un service TCP reste muet. Incident ciblé ou filtrage possible.",
                "One TCP service did not respond. Check for a service issue or filtering.",
            )
            .into(),
        );
    }
    if a.notes.is_empty() {
        let measured = a.groups.iter().any(|g| g.success >= 3);
        let failures = a.groups.iter().any(|g| g.sent != g.success);
        a.notes.push(
            if !measured {
                lang.text(
                    "Mesures insuffisantes. Répéter le diagnostic avant de conclure.",
                    "Too few readings. Repeat the test before drawing conclusions.",
                )
            } else if failures {
                lang.text(
                    "Des tests ont échoué. Répéter pour vérifier si le phénomène persiste.",
                    "Some checks failed. Repeat the test to see whether this persists.",
                )
            } else {
                lang.text(
                    "Aucune anomalie récurrente repérée dans les tests disponibles.",
                    "No recurring issues were found in the available checks.",
                )
            }
            .into(),
        );
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loss_is_not_a_zero_or_interpolation() {
        let s = |x| Sample::new(Method::Icmp4, "t", Outcome::Ok, Some(x), "");
        let fail = Sample::new(Method::Icmp4, "t", Outcome::Timeout, None, "");
        let na = Sample::na(Method::Icmp4, "t", "");
        let v = [s(1.), s(5.), fail, s(20.), na];
        let g = describe(Method::Icmp4, "t", v.iter().enumerate().collect());
        assert_eq!(g.sent, 4);
        assert_eq!(g.median, Some(5.));
        assert_eq!(g.jitter, Some(4.));
        assert_eq!(g.errors_pct, Some(25.));
        assert_eq!(g.p95, None);
        assert_eq!(describe(Method::Icmp4, "t", vec![]).errors_pct, None);
    }

    #[test]
    fn percentiles() {
        let v: Vec<_> = (1..=20)
            .map(|x| Sample::new(Method::Tcp4, "t", Outcome::Ok, Some(x as f64), ""))
            .collect();
        let g = describe(Method::Tcp4, "t", v.iter().enumerate().collect());
        assert_eq!(g.p95, Some(19.));
        assert_eq!(g.median, Some(10.5));
    }

    #[test]
    fn silent_icmp_does_not_imply_a_tcp_outage() {
        let mut s = crate::demo::fixture().unwrap();
        s.rounds.truncate(4);
        for r in &mut s.rounds {
            for sample in &mut r.samples {
                if sample.method == Method::Icmp4 {
                    sample.outcome = Outcome::Timeout;
                    sample.ms = None;
                }
            }
        }
        let a = analyze(&s);
        assert_eq!(a.tcp_ok, 4);
        assert_eq!(a.incidents(), 0);
        assert!(a.notes.iter().any(|n| n.contains("Filtrage ICMP")));
        assert_eq!(a.get(Method::Tcp4, "Google").unwrap().errors_pct, Some(0.0));
    }

    #[test]
    fn interruption_does_not_count_as_failure() {
        let mut s = crate::demo::fixture().unwrap();
        s.rounds.truncate(3);
        for r in &mut s.rounds[0..2] {
            for item in &mut r.samples {
                if item.method == Method::Tcp4 {
                    item.outcome = Outcome::Timeout;
                    item.ms = None;
                }
            }
        }
        let a = analyze(&s);
        assert_eq!(a.incidents(), 1);
        assert!(a.events[0].recovery);
        s.rounds[0].at_ms -= 100_000;
        let a = analyze(&s);
        assert_eq!(a.incidents(), 0);
        assert_eq!(a.events.len(), 1);
        assert_eq!(a.tcp_rounds, 3);
        assert_eq!(a.tcp_ok, 1);
    }
}
