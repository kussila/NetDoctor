//! The window holds only a compact history, a summary and a short live trace.

use anyhow::{Result, ensure};
use netdoctor::{
    analysis::{Analysis, analyze},
    demo,
    engine::{self, Job, Status},
    language::Language,
    localized,
    model::*,
    platform,
    report::{self, Format},
    summary::{Summary, span_in},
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
    SetLanguage(Language),
}

pub struct Row {
    pub id: i64,
    pub mode: String,
    local_time: Option<chrono::DateTime<chrono::Utc>>,
    utc: bool,
    pub interface: String,
    pub count: i64,
    pub partial: bool,
}

impl Row {
    pub fn time(&self, lang: Language) -> String {
        let Some(time) = self.local_time else {
            return String::new();
        };
        let fmt = lang.text("%d/%m/%Y   %H:%M", "%Y-%m-%d   %H:%M");
        let zone = if self.utc { " UTC" } else { "" };
        format!("{}{zone}", time.format(fmt))
    }

    pub fn new(id: i64, m: &Meta, state: &str, count: i64) -> Self {
        Self {
            id,
            mode: m.mode.clone(),
            local_time: chrono::DateTime::from_timestamp_millis(
                m.started_ms.saturating_add(i64::from(m.offset_s) * 1000),
            ),
            utc: m.offset_s == 0,
            interface: m.interface.clone(),
            count,
            partial: state != "terminée",
        }
    }
}

#[derive(Debug)]
pub struct Detail {
    pub id: i64,
    pub partial: bool,
    fr: DetailText,
    en: DetailText,
}

#[derive(Debug)]
pub struct DetailText {
    pub name: &'static str,
    pub when: String,
    pub overview: Summary,
    pub extra: String,
}

impl Detail {
    pub fn new(s: &Session) -> Self {
        let a = analyze(s);
        // Keep only the display text. Switching languages never reopens SQLite.
        Self {
            id: s.id,
            partial: s.id != 0 && s.state != "terminée",
            fr: DetailText::new(s, &a, Language::Fr),
            en: DetailText::new(s, &a, Language::En),
        }
    }

    pub fn text(&self, lang: Language) -> &DetailText {
        match lang {
            Language::Fr => &self.fr,
            Language::En => &self.en,
        }
    }
}

impl DetailText {
    fn new(s: &Session, a: &Analysis, lang: Language) -> Self {
        let overview = Summary::in_language(s, a, lang);
        let failures = a
            .failed_checks()
            .map(|g| {
                format!(
                    "{} · {}",
                    lang.label(g.method.label()),
                    lang.label(&g.target)
                )
            })
            .collect::<Vec<_>>();
        let mut extra = if failures.len() > 3 {
            localized!(
                lang,
                "{} tests en échec. Voir le tableau de la page 4 du rapport complet.",
                "{} checks failed. See the table on page 4 of the full report.",
                failures.len()
            )
        } else if !failures.is_empty() {
            localized!(
                lang,
                "Échecs répétés — {}",
                "Repeated failures — {}",
                failures.join("   /   ")
            )
        } else if !overview.periods.is_empty() {
            let items = overview
                .periods
                .iter()
                .take(3)
                .map(|p| {
                    let t = netdoctor::summary::local_stamp(s, p.start, "%H:%M");
                    localized!(
                        lang,
                        "{} à {t}",
                        "{} at {t}",
                        if p.slow {
                            lang.text("Lenteur", "Slowdown")
                        } else {
                            "Interruption"
                        }
                    )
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
                            lang.text("Box", "Router")
                        } else {
                            &g.target
                        },
                        g.success,
                        g.sent
                    ));
                }
            }
            if stats.is_empty() {
                localized!(
                    lang,
                    "{} relevé(s) enregistré(s)",
                    "Readings saved — {}",
                    s.rounds.len()
                )
            } else {
                stats.join("     /     ")
            }
        };
        if a.events.iter().any(|e| e.rounds == 0) {
            extra.push_str(lang.text("    /    Pause de mesure", "    /    Gap in readings"));
        }
        Self {
            name: lang.test_name(&s.meta.mode),
            when: format!(
                "{}   ·   {}",
                span_in(s, lang),
                lang.label(&s.meta.interface)
            ),
            overview,
            extra,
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
    pub language: Language,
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
            language: Language::default(),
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
        let lang = self.language;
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
                        self.notify(
                            lang.text(
                                "Test arrêté avant le premier relevé complet.",
                                "Test stopped before the first complete reading.",
                            )
                            .into(),
                        );
                    }
                } else if detail.is_some() {
                    self.notify(
                        lang.text(
                            "Test terminé. Le bilan est disponible dans Mes rapports.",
                            "Test complete. See My reports for the results.",
                        )
                        .into(),
                    );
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

pub fn export(root: &Path, id: i64, summary: bool, lang: Language) -> Result<std::path::PathBuf> {
    let s = load(root, id)?;
    let kind = if summary {
        lang.text("Resume", "Summary")
    } else {
        lang.text("Rapport", "Report")
    };
    let mark = if id == 0 {
        lang.text("Exemple", "Example").to_owned()
    } else {
        format!("Test-{id}")
    };
    let path = root
        .join("exports")
        .join(format!("NetDoctor-{mark}-{kind}-{}.pdf", now()));
    report::export_in(
        &s,
        if summary {
            Format::Summary
        } else {
            Format::Pdf
        },
        &path,
        false,
        lang,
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
