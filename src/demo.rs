//! Deterministic offline data. This dataset is never written to the real history.

use crate::model::*;
use anyhow::Result;

pub fn fixture() -> Result<Session> {
    let meta = Meta {
        offset_s: 3600,
        program: VERSION.into(),
        mode: "demo".into(),
        started_ms: 1797616800000,
        interface: "Ethernet".into(),
        interval_s: Some(30),
        settings: Settings {
            operator: "Opérateur fictif".into(),
            plan: "Fibre, offre fictive".into(),
            ..Settings::parse(DEFAULTS)?
        },
        catalog: Catalog::public()?,
    };
    let mut rounds = vec![];
    for i in 0..240 {
        if (75..85).contains(&i) {
            continue;
        }
        let at_ms = meta.started_ms + i * 30_000;
        let down = (45..50).contains(&i) || (171..179).contains(&i);
        let mut samples = vec![Sample::new(
            Method::Icmp4,
            GATEWAY,
            Outcome::Ok,
            Some(1. + (i % 3) as f64),
            "Écho reçu",
        )];
        for (j, t) in meta.catalog.targets.iter().enumerate() {
            let base = 26. + (j * 6) as f64 + (i as f64 / 6.).sin() * 6. + ((i * 31) % 17) as f64;
            let slow = if (120..155).contains(&i) {
                145. + ((i * 7) % 60) as f64
            } else {
                0.
            };
            for method in [Method::Icmp4, Method::Tcp4] {
                let lost = down || (method == Method::Icmp4 && i % 39 == 12);
                let ms = base + slow + if method == Method::Tcp4 { 4. } else { 0. };
                samples.push(if lost {
                    Sample::new(method, &t.name, Outcome::Timeout, None, "Délai dépassé")
                } else {
                    Sample::new(method, &t.name, Outcome::Ok, Some(ms.round()), "Réponse")
                });
            }
        }
        rounds.push(Round { at_ms, samples });
    }
    Ok(Session {
        id: 0,
        meta,
        state: "simulation".into(),
        rounds,
    })
}
