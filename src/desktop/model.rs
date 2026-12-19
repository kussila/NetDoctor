//! The window holds only a compact history, a summary and a short live trace.

use anyhow::{Result, ensure};
use netdoctor::{
    analysis::analyze,
    demo,
    engine::{self, Job, Status},
    model::*,
    platform,
    report::{self, Format},
    summary::{Summary, span},
};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub const MODES: [Job; 4] = [Job::Quick, Job::Full, Job::Local, Job::Dns];
pub const DURATION: [(&str, u64); 6] = [
    ("10 min", 600),
    ("30 min", 1800),
    ("1 h", 3600),
    ("6 h", 21600),
    ("24 h", 86400),
    ("7 jours", 604800),
];
pub const PERIOD: [(&str, u64); 3] = [("10 s", 10), ("30 s", 30), ("1 min", 60)];
pub const PAGE: usize = 6;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Setup,
    Live,
    History,
    Detail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Go(Screen),
    AllReports,
    Mode(usize),
    Duration(usize),
    Period(usize),
    Start,
    Stop,
    Read(i64),
    Pdf(bool),
    Folder,
    Prev,
    Next,
    Back,
    CloseNote,
}

pub struct Row {
    pub id: i64,
    pub name: &'static str,
    pub time: String,
    pub interface: String,
    pub count: i64,
    pub partial: bool,
}

pub fn title(mode: &str) -> &'static str {
    match mode {
        "check" => "Diagnostic rapide",
        "check --full" => "Diagnostic approfondi",
        "check --local" => "Test de la box",
        "monitor" => "Surveillance",
        "dns" => "Comparaison DNS",
        "ping" => "Temps de réponse",
        "trace" => "Trajet réseau",
        "demo" => "Exemple fictif",
        _ => "Test de connexion",
    }
}

impl Row {
    pub fn new(id: i64, m: &Meta, state: &str, count: i64) -> Self {
        let time = chrono::DateTime::from_timestamp_millis(
            m.started_ms.saturating_add(i64::from(m.offset_s) * 1000),
        )
        .map(|t| t.format("%d/%m/%Y   %H:%M").to_string())
        .unwrap_or_default();
        Self {
            id,
            name: title(&m.mode),
            time: if m.offset_s == 0 {
                format!("{time} UTC")
            } else {
                time
            },
            interface: m.interface.clone(),
            count,
            partial: state != "terminée",
        }
    }
}

#[derive(Debug)]
pub struct Detail {
    pub id: i64,
    pub name: &'static str,
    pub when: String,
    pub overview: Summary,
    pub extra: String,
    pub partial: bool,
}

impl Detail {
    pub fn new(s: &Session) -> Self {
        let a = analyze(s);
        let overview = Summary::build(s, &a);
        let failures = a
            .failed_checks()
            .map(|g| format!("{} · {}", g.method.label(), g.target))
            .collect::<Vec<_>>();
        let mut extra = if failures.len() > 3 {
            format!(
                "{} tests en échec. Voir le tableau de la page 4 du rapport complet.",
                failures.len()
            )
        } else if !failures.is_empty() {
            format!("Échecs répétés — {}", failures.join("   /   "))
        } else if !overview.periods.is_empty() {
            let items = overview
                .periods
                .iter()
                .take(3)
                .map(|p| {
                    let t = netdoctor::summary::local_stamp(s, p.start, "%H:%M");
                    format!("{} à {t}", if p.slow { "Lenteur" } else { "Interruption" })
                })
                .collect::<Vec<_>>();
            items.join("    /    ")
        } else {
            let mut stats = Vec::new();
            for g in &a.groups {
                if g.sent > 0
                    && (g.method == Method::Tcp4
                        || (g.method == Method::Icmp4 && g.target == GATEWAY))
                {
                    stats.push(format!(
                        "{}   {}/{}",
                        if g.target == GATEWAY {
                            "Box"
                        } else {
                            &g.target
                        },
                        g.success,
                        g.sent
                    ));
                }
            }
            if stats.is_empty() {
                format!("{} relevé(s) enregistré(s)", s.rounds.len())
            } else {
                stats.join("     /     ")
            }
        };
        if a.events.iter().any(|e| e.rounds == 0) {
            extra.push_str("    /    Pause de mesure");
        }
        Self {
            id: s.id,
            name: title(&s.meta.mode),
            when: format!("{}   ·   {}", span(s), s.meta.interface),
            overview,
            extra,
            partial: s.id != 0 && s.state != "terminée",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Reading {
    Ok(f64),
    Failed,
    #[default]
    Missing,
}

pub fn readings(r: &Round) -> [Reading; 3] {
    let mut out = [Reading::Missing; 3];
    for sample in &r.samples {
        let n = match (sample.method, sample.target.as_str()) {
            (Method::Icmp4, GATEWAY) => 0,
            (Method::Tcp4 | Method::DnsUdp, "Cloudflare") => 1,
            (Method::Tcp4 | Method::DnsUdp, "Google") => 2,
            _ => continue,
        };
        if matches!(sample.method, Method::DnsUdp)
            && r.samples.iter().any(|s| s.method == Method::Tcp4)
        {
            continue;
        }
        out[n] = match (sample.outcome, sample.ms) {
            (Outcome::Ok, Some(ms)) => Reading::Ok(ms),
            (Outcome::Unavailable, _) => Reading::Missing,
            _ => Reading::Failed,
        };
    }
    out
}

pub struct Live {
    pub job: Job,
    pub start: Instant,
    pub done: u64,
    pub total: u64,
    pub series: VecDeque<[Reading; 3]>,
    pub stopping: bool,
}

impl Live {
    pub fn new(job: Job) -> Self {
        Self {
            job,
            start: Instant::now(),
            done: 0,
            total: 0,
            series: VecDeque::new(),
            stopping: false,
        }
    }

    pub fn monitor(&self) -> bool {
        matches!(self.job, Job::Monitor { .. })
    }

    pub fn push(&mut self, r: [Reading; 3], done: u64, total: u64) {
        self.done = done;
        self.total = total;
        if self.series.len() >= 60 {
            self.series.pop_front();
        }
        self.series.push_back(r);
    }
}

pub enum Event {
    History(Vec<Row>, String),
    Started(String),
    Tick([Reading; 3], u64, u64),
    Done(Option<Box<Detail>>),
    Read(Box<Detail>),
    Note(String),
    Failed(String),
    Exported(String),
    ReadFailed(String),
}

pub struct State {
    pub screen: Screen,
    pub back: Screen,
    pub rows: Vec<Row>,
    pub interface: String,
    pub offset: usize,
    pub mode: usize,
    pub duration: usize,
    pub period: usize,
    pub live: Option<Live>,
    pub detail: Option<Box<Detail>>,
    pub note: Option<(String, Instant)>,
    pub exporting: bool,
    pub loading: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            screen: Screen::Home,
            back: Screen::Home,
            rows: vec![],
            interface: String::new(),
            offset: 0,
            mode: 0,
            duration: 1,
            period: 1,
            live: None,
            detail: None,
            note: None,
            exporting: false,
            loading: false,
        }
    }
}

impl State {
    pub fn notify(&mut self, v: String) {
        self.note = Some((v, Instant::now() + Duration::from_secs(7)));
    }

    pub fn go(&mut self, target: Screen) {
        self.note = None;
        self.screen = match (&self.live, target) {
            (Some(v), Screen::Home) if !v.monitor() => Screen::Live,
            (Some(v), Screen::Setup) if v.monitor() => Screen::Live,
            (None, Screen::Live) => Screen::Home,
            _ => target,
        };
    }

    pub fn accept(&mut self, event: Event) {
        match event {
            Event::History(rows, interface) => {
                self.rows = rows;
                self.interface = interface;
                if self.offset >= self.rows.len() {
                    self.offset = 0;
                }
            }
            Event::Started(interface) => {
                self.interface = interface;
                if let Some(l) = self.live.as_mut() {
                    l.start = Instant::now()
                }
            }
            Event::Tick(r, d, t) => {
                if let Some(l) = self.live.as_mut() {
                    l.push(r, d, t)
                }
            }
            Event::Done(detail) => {
                let monitor = self.live.take().is_some_and(|l| l.monitor());
                if self.screen == Screen::Live {
                    if let Some(detail) = detail {
                        self.back = if monitor { Screen::Setup } else { Screen::Home };
                        self.detail = Some(detail);
                        self.go(Screen::Detail);
                    } else {
                        self.go(Screen::Home);
                        self.notify("Test arrêté avant le premier relevé complet.".into());
                    }
                } else if detail.is_some() {
                    self.notify("Test terminé. Le bilan est disponible dans Mes rapports.".into());
                }
            }
            Event::Failed(msg) => {
                self.live = None;
                if self.screen == Screen::Live {
                    self.go(Screen::Home);
                }
                self.notify(msg);
            }
            Event::Read(d) => {
                self.loading = false;
                self.detail = Some(d);
                self.go(Screen::Detail);
            }
            Event::ReadFailed(msg) => {
                self.loading = false;
                self.notify(msg);
            }
            Event::Note(msg) => self.notify(msg),
            Event::Exported(msg) => {
                self.exporting = false;
                self.notify(msg);
            }
        }
    }
}

pub fn history(root: &Path) -> Result<Event> {
    let route = platform::route(Catalog::public()?.targets[0].ipv4);
    let data = if root.join("history.sqlite3").try_exists()? {
        engine::database(root)?.history(0)?
    } else {
        Vec::new()
    };
    let rows = data
        .into_iter()
        .filter(|r| r.3 > 0)
        .map(|(id, m, state, n)| Row::new(id, &m, &state, n))
        .collect();
    Ok(Event::History(rows, route.interface))
}

pub fn load(root: &Path, id: i64) -> Result<Session> {
    if id == 0 {
        demo::fixture()
    } else {
        engine::database(root)?.load(Some(id))
    }
}

pub fn export(root: &Path, id: i64, summary: bool) -> Result<std::path::PathBuf> {
    let s = load(root, id)?;
    let kind = if summary { "Resume" } else { "Rapport" };
    let mark = if id == 0 {
        "Exemple".to_owned()
    } else {
        format!("Test-{id}")
    };
    let path = root
        .join("exports")
        .join(format!("NetDoctor-{mark}-{kind}-{}.pdf", now()));
    report::export(
        &s,
        if summary {
            Format::Summary
        } else {
            Format::Pdf
        },
        &path,
        false,
    )?;
    Ok(path)
}

pub fn measure(
    root: &Path,
    job: Job,
    stop: oneshot::Receiver<()>,
    send: impl Fn(Event),
) -> Result<Event> {
    let db = engine::database(root)?;
    let settings = engine::config(root)?;
    if let Job::Monitor { interval, .. } = job {
        ensure!(interval >= 10, "Intervalle trop court");
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let outcome = rt.block_on(engine::run(
        &db,
        settings,
        job,
        async {
            let _ = stop.await;
            Ok(())
        },
        |update| match update {
            Status::Started(_, meta) => send(Event::Started(meta.interface.clone())),
            Status::Saved {
                round, done, total, ..
            } => send(Event::Tick(readings(round), done, total)),
        },
    ));
    rt.shutdown_timeout(Duration::from_millis(200));
    let (id, _) = outcome?;
    if db.has_rounds(id)? {
        Ok(Event::Done(Some(Box::new(Detail::new(
            &db.load(Some(id))?,
        )))))
    } else {
        Ok(Event::Done(None))
    }
}
