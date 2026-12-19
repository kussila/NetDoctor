use netdoctor::{
    analysis::analyze,
    demo::fixture,
    model::*,
    report::{Format, render},
    summary::{State, Summary, local_stamp},
};

fn summary(s: &Session) -> Summary {
    Summary::build(s, &analyze(s))
}

fn fail(x: &mut Sample) {
    x.ms = None;
    x.outcome = Outcome::Timeout;
}

#[test]
fn two_incidents_and_a_separate_slowdown() {
    let s = fixture().unwrap();
    let v = summary(&s);
    assert_eq!(v.local, State::Responding);
    assert_eq!(v.remote, State::Problem);
    assert_eq!(v.periods.len(), 3);
    assert_eq!(
        v.periods
            .iter()
            .map(|p| (p.slow, p.end - p.start))
            .collect::<Vec<_>>(),
        [(false, 150000), (true, 1050000), (false, 240000)]
    );
    assert!(v.lead.contains("6 min 30 s"));
    let msg = v.share.unwrap();
    assert!(msg.contains("19:22:30") && msg.contains("20:25:30") && !msg.contains("19:37"));
    assert_eq!(local_stamp(&s, v.periods[1].start, "%H:%M"), "20:00");
}

#[test]
fn router_and_internet_fail_together() {
    let mut s = fixture().unwrap();
    for r in &mut s.rounds {
        if r.samples
            .iter()
            .any(|x| x.method == Method::Tcp4 && x.outcome == Outcome::Timeout)
        {
            fail(&mut r.samples[0])
        }
    }
    let v = summary(&s);
    assert_eq!(v.local, State::Problem);
    assert_eq!(v.remote, State::Unknown);
    assert!(v.share.is_none());
}

#[test]
fn blocked_router_is_not_evidence_of_a_broken_wifi() {
    let mut s = fixture().unwrap();
    for r in &mut s.rounds {
        fail(&mut r.samples[0])
    }
    let v = summary(&s);
    assert_eq!(v.local, State::Unknown);
    assert!(v.share.is_none());
}

#[test]
fn other_paths_work_during_tcp_failures() {
    let mut s = fixture().unwrap();
    for r in &mut s.rounds {
        r.samples.push(Sample::new(
            Method::Tcp6,
            "Google",
            Outcome::Ok,
            Some(20.),
            "",
        ));
    }
    let v = summary(&s);
    assert!(v.share.is_none());
    assert!(v.headline.contains("certains services"));
}

#[test]
fn one_failed_target_is_not_a_cut() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(20);
    for r in &mut s.rounds {
        for x in &mut r.samples {
            if x.method == Method::Tcp4 && x.target == "Google" {
                fail(x)
            }
        }
    }
    let v = summary(&s);
    assert!(v.periods.is_empty() && v.headline.contains("seul service"));
    assert!(v.lead.contains("Google"));
    assert!(v.share.is_none());
}

#[test]
fn a_pause_ends_an_unresolved_incident_without_inventing_recovery() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(48);
    s.rounds[47].at_ms += 1_000_000;
    let v = summary(&s);
    assert_eq!(v.periods.len(), 1);
    assert!(!v.periods[0].resumed);
    assert_eq!(v.periods[0].end, s.rounds[46].at_ms);
    assert!(!v.lead.contains("au total"));
}

#[test]
fn healthy_and_dns_only_sessions_have_different_advice() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(4);
    assert_eq!(summary(&s).remote, State::Responding);
    s.meta.mode = "dns".into();
    s.meta.interval_s = None;
    for r in &mut s.rounds {
        r.samples = vec![
            Sample::new(Method::SystemDns, "Système", Outcome::Timeout, None, ""),
            Sample::new(Method::DnsUdp, "Google", Outcome::Ok, Some(25.), ""),
            Sample::new(Method::DnsUdp, "Cloudflare", Outcome::Ok, Some(25.), ""),
        ];
    }
    let v = summary(&s);
    assert!(v.location.contains("annuaires"));
    assert!(v.periods.is_empty());
}

#[test]
fn one_page_and_full_document_are_available_for_a_partial_record() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(1);
    s.rounds[0].samples.clear();
    let short = render(&s, Format::Summary).unwrap();
    let long = render(&s, Format::Pdf).unwrap();
    assert!(short.len() < long.len());
    assert!(String::from_utf8_lossy(&short).contains("/Count 1"));
    assert!(String::from_utf8_lossy(&long).contains("/Count 4"));
    assert_eq!(summary(&s).remote, State::Unknown);
}

#[test]
fn old_metadata_defaults_to_utc() {
    let mut meta = serde_json::to_value(fixture().unwrap().meta).unwrap();
    meta.as_object_mut().unwrap().remove("offset_s");
    let old: Meta = serde_json::from_value(meta).unwrap();
    assert_eq!(old.offset_s, 0);
}

#[test]
fn failed_secondary_checks_identify_the_target_and_ignore_missing_samples() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(4);
    for r in &mut s.rounds {
        r.samples.push(Sample::new(
            Method::Tcp6,
            "Google",
            Outcome::Timeout,
            None,
            "",
        ));
        r.samples.push(Sample::new(
            Method::DnsUdp,
            "Cloudflare",
            Outcome::Unavailable,
            None,
            "",
        ));
    }
    let a = analyze(&s);
    assert_eq!(a.failed_checks().count(), 1);
    let v = Summary::build(&s, &a);
    assert!(v.lead.contains("IPv6 vers Google") && v.lead.contains("4 essais"));
    assert!(v.share.is_none());
}

#[test]
fn isolated_peaks_are_timed_without_becoming_an_outage() {
    let mut s = fixture().unwrap();
    s.rounds.truncate(5);
    for (idx, ms) in [(0, 420.), (3, 800.)] {
        for x in &mut s.rounds[idx].samples {
            if x.method == Method::Tcp4 && x.target == "Cloudflare" {
                x.ms = Some(ms);
            }
        }
    }
    let v = summary(&s);
    assert!(v.lead.contains("2 contrôles") && v.lead.contains("800 ms vers Cloudflare"));
    assert!(
        v.lead
            .contains(&local_stamp(&s, s.rounds[3].at_ms, "%H:%M:%S"))
    );
    assert_eq!(v.remote, State::Responding);
    assert!(v.share.is_none() && v.periods.is_empty());
}
