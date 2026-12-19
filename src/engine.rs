//! Shared measurement engine. UI callbacks receive each round only after it is saved.

use crate::{
    analysis::Tracker,
    model::*,
    platform,
    probes::{self, Plan},
    storage::Store,
};
use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{Instant, sleep_until};

pub fn data_root() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("NETDOCTOR_DATA_DIR").filter(|p| !p.is_empty()) {
        return Ok(dir.into());
    }

    #[cfg(windows)]
    let path = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA absent, utiliser --data-dir")?,
    )
    .join("NetDoctor");
    #[cfg(not(windows))]
    let path = PathBuf::from(std::env::var_os("HOME").context("Utiliser --data-dir")?)
        .join(".local/share/netdoctor");
    Ok(path)
}

pub fn database(dir: &Path) -> Result<Store> {
    std::fs::create_dir_all(dir)?;
    Store::open(&dir.join("history.sqlite3"))
}

pub fn config(dir: &Path) -> Result<Settings> {
    let path = dir.join("config.toml");
    if !path.try_exists()? {
        return Settings::parse(DEFAULTS);
    }
    Settings::parse(&std::fs::read_to_string(&path)?)
        .with_context(|| format!("Configuration invalide ({})", path.display()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Quick,
    Full,
    Local,
    Dns,
    Ping(u8),
    Trace,
    Monitor { duration: u64, interval: u64 },
}

pub enum Status<'a> {
    Started(i64, &'a Meta),
    Saved {
        round: &'a Round,
        total: u64,
        done: u64,
        elapsed: u64,
        tracker: &'a Tracker,
        meta: &'a Meta,
    },
}

pub async fn run(
    db: &Store,
    settings: Settings,
    job: Job,
    stop: impl Future<Output = std::io::Result<()>>,
    mut send: impl FnMut(Status<'_>),
) -> Result<(i64, &'static str)> {
    let (plan, steps, watch) = match job {
        Job::Quick => (Plan::Quick, 3, None),
        Job::Full => (Plan::Full, 6, None),
        Job::Local => (Plan::Local, 3, None),
        Job::Dns => (Plan::Dns, 4, None),
        Job::Ping(n) => {
            ensure!((1..=20).contains(&n), "Nombre de tests invalide");
            (Plan::Ping, u64::from(n), None)
        }
        Job::Trace => (Plan::Ping, 20, None),
        Job::Monitor { duration, interval } => {
            ensure!(
                (1..=604800).contains(&duration) && (10..=86400).contains(&interval),
                "Durée ou intervalle invalide"
            );
            (
                Plan::Monitor,
                duration.div_ceil(interval),
                Some((duration, interval)),
            )
        }
    };
    let trace = job == Job::Trace;
    let catalog = Catalog::public()?;
    let min_step = catalog
        .targets
        .iter()
        .map(|t| t.min_interval_s)
        .max()
        .unwrap_or(1);
    let route = platform::route(catalog.targets[0].ipv4);
    let meta = Meta {
        offset_s: chrono::Local::now().offset().local_minus_utc(),
        program: VERSION.into(),
        mode: if trace { "trace" } else { plan.label() }.into(),
        started_ms: now(),
        interface: route.interface.clone(),
        interval_s: watch.map(|w| w.1),
        settings,
        catalog,
    };

    db.purge(meta.settings.retention_days)?;
    let id = db.begin(&meta)?;

    send(Status::Started(id, &meta));
    let task = async {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        for i in 0..steps {
            if i > 0 && watch.is_none() {
                tokio::time::sleep(Duration::from_secs(min_step)).await;
            }
            let at = Instant::now();
            if let Some((length, _)) = watch
                && (at.duration_since(start).as_secs() >= length
                    || now() - meta.started_ms >= length as i64 * 1000)
            {
                break;
            }
            let r = if trace {
                probes::trace_hop(&meta, (i + 1) as u8).await
            } else {
                probes::round(plan, &meta, &route, i == 0).await
            };
            ensure!(!r.samples.is_empty(), "Catalogue incomplet");
            db.save(id, &r)?;
            tracker.add(&meta, &r);
            send(Status::Saved {
                round: &r,
                done: i + 1,
                total: steps,
                elapsed: start.elapsed().as_secs(),
                tracker: &tracker,
                meta: &meta,
            });
            if trace && matches!(r.samples[0].outcome, Outcome::Ok | Outcome::Unavailable) {
                break;
            }
            if let Some((length, interval)) = watch {
                // Never replay a backlog after standby, and do not stop early after the last sample.
                let next = at + Duration::from_secs(interval);
                let wait = if next < Instant::now() {
                    Instant::now() + Duration::from_secs(interval)
                } else {
                    next
                };
                sleep_until((start + Duration::from_secs(length)).min(wait)).await;
            }
        }
        Ok(())
    };
    let result: Result<&str> = tokio::select! {
        biased;
        ctl=stop=>ctl.map(|_|"arrêtée").map_err(Into::into),
        result=task=>result.map(|()|"terminée"),
    };
    db.finish(id, result.as_ref().copied().unwrap_or("erreur"))?;
    Ok((id, result?))
}
