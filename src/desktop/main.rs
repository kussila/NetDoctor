#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Workers send measurements and export results back to the window via EventLoopProxy.

mod icons;
mod model;
mod paint;
#[cfg(test)]
mod tests;
mod view;
use model::*;
use netdoctor::{
    engine::{self, Job},
    language::Language,
    localized,
};
use paint::{Canvas, hit};
use std::{
    num::NonZeroU32,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Icon as WinIcon, Window, WindowId},
};

#[cfg(windows)]
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain([0]).collect()
}

#[cfg(windows)]
fn open(path: &Path) -> bool {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let name = wide(path.as_os_str());
    // SAFETY: only open a locally generated file or the export folder, with no shell command.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            name.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

#[cfg(not(windows))]
fn open(path: &Path) -> bool {
    std::process::Command::new("xdg-open")
        .arg(path)
        .status()
        .is_ok_and(|s| s.success())
}

fn show_error(msg: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let text = wide(msg.as_ref());
        let title = wide("NetDoctor".as_ref());
        // SAFETY: both temporary UTF-16 strings outlive this modal dialog.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
    }

    #[cfg(not(windows))]
    eprintln!("{msg}");
}

fn icon() -> Option<WinIcon> {
    let mut c = Canvas::new(64, 64)?;
    c.scale = 1.;
    c.dy = 0.;
    c.logo(0., 0., 64.);
    WinIcon::from_rgba(c.px.take(), 64, 64).ok()
}

enum Work {
    Refresh,
    Measure(Job, oneshot::Receiver<()>),
    Read(i64),
    Export(i64, bool),
    Folder,
}

impl Work {
    fn fail(&self, msg: String) -> Event {
        match self {
            Self::Measure(..) => Event::Failed(msg),
            Self::Read(_) => Event::ReadFailed(msg),
            Self::Export(..) => Event::Exported(msg),
            _ => Event::Note(msg),
        }
    }

    fn execute(self, dir: &Path, lang: Language, send: impl Fn(Event)) -> Event {
        match self {
            Self::Refresh => history(dir).unwrap_or_else(|_| {
                Event::Note(
                    lang.text(
                        "Impossible de lire l’historique. Vérifiez le dossier de données.",
                        "Could not read the history. Check the data folder.",
                    )
                    .into(),
                )
            }),
            Self::Read(id) => load(dir, id)
                .map(|s| Event::Read(Box::new(Detail::new(&s))))
                .unwrap_or_else(|_| {
                    Event::ReadFailed(
                        lang.text(
                            "Test indisponible. Rouvrez Mes rapports pour actualiser la liste.",
                            "Test unavailable. Reopen My reports to refresh the list.",
                        )
                        .into(),
                    )
                }),
            Self::Measure(job, stop) => measure(dir, job, stop, send).unwrap_or_else(|err| {
                Event::Failed(if lang == Language::En {
                    let message = err.to_string();
                    let detail = lang.label(&message);
                    if message.starts_with("Configuration invalide") {
                        "Test stopped. Check your config.toml settings.".into()
                    } else {
                        format!("Test stopped. {detail}")
                    }
                } else {
                    format!("Test interrompu. {err}")
                })
            }),
            Self::Export(id, summary) => {
                let msg = match export(dir, id, summary, lang) {
                    Ok(path) if open(&path) => lang.text(
                        "PDF enregistré dans le dossier des rapports.",
                        "PDF saved in the reports folder.",
                    ),
                    Ok(_) => lang.text(
                        "PDF enregistré. Cliquez sur « Dossier PDF » pour le retrouver.",
                        "PDF saved. Click PDF folder to find it.",
                    ),
                    Err(_) => lang.text(
                        "Création du PDF impossible. Vérifiez l’espace disponible et l’accès au dossier.",
                        "Could not create the PDF. Check free disk space and folder permissions.",
                    ),
                };
                Event::Exported(msg.into())
            }
            Self::Folder => {
                let path = dir.join("exports");
                if std::fs::create_dir_all(&path).is_ok() && open(&path) {
                    Event::Note(String::new())
                } else {
                    Event::Note(localized!(
                        lang,
                        "Ouvrez le dossier {}",
                        "Open the folder {}",
                        path.display()
                    ))
                }
            }
        }
    }
}

struct Controller {
    state: State,
    cancel: Option<oneshot::Sender<()>>,
}

impl Controller {
    fn act(&mut self, key: Action) -> Option<Work> {
        use Action::*;
        let s = &mut self.state;
        s.note = None;
        match key {
            SetLanguage(language) => s.language = language,
            Go(page) => {
                s.go(page);
                if page == Screen::History {
                    return Some(Work::Refresh);
                }
            }
            AllReports => {
                s.offset = 0;
                s.go(Screen::History);
                return Some(Work::Refresh);
            }
            Back => s.go(s.back),
            Mode(i) => s.mode = i,
            Duration(i) => s.duration = i,
            Period(i) => s.period = i,
            Start if s.live.is_none() && matches!(s.screen, Screen::Home | Screen::Setup) => {
                let job = if s.screen == Screen::Setup {
                    Job::Monitor {
                        duration: DURATION[s.duration].1,
                        interval: PERIOD[s.period].1,
                    }
                } else {
                    MODES[s.mode]
                };
                let (tx, rx) = oneshot::channel();
                self.cancel = Some(tx);
                s.live = Some(Live::new(job));
                s.go(Screen::Live);
                return Some(Work::Measure(job, rx));
            }
            Stop => {
                if let Some(tx) = self.cancel.take() {
                    if let Some(l) = s.live.as_mut() {
                        l.stopping = true;
                    }
                    let _ = tx.send(());
                }
            }
            Read(id) if !s.loading => {
                s.back = match s.screen {
                    Screen::History => Screen::History,
                    Screen::Setup => Screen::Setup,
                    _ => Screen::Home,
                };
                s.loading = true;
                return Some(Work::Read(id));
            }
            Pdf(short) if !s.exporting && s.screen == Screen::Detail => {
                if let Some(d) = &s.detail {
                    s.exporting = true;
                    return Some(Work::Export(d.id, short));
                }
            }
            Folder => return Some(Work::Folder),
            Prev => s.offset = s.offset.saturating_sub(PAGE),
            Next if s.offset + PAGE < s.rows.len() => s.offset += PAGE,
            _ => {}
        }
        None
    }
}

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    canvas: Option<Canvas>,
    ctrl: Controller,
    root: PathBuf,
    proxy: EventLoopProxy<Event>,
    position: Option<PhysicalPosition<f64>>,
    shift: bool,
    closing: bool,
    last_tick: Instant,
    ready: bool,
}

impl App {
    fn spawn(&mut self, work: Work) {
        let tx = self.proxy.clone();
        let lang = self.ctrl.state.language;
        let dir = self.root.clone();
        let fail = work.fail(
            lang.text(
                "Impossible de lancer la tâche. Réessayez.",
                "Could not start the task. Try again.",
            )
            .into(),
        );
        if std::thread::Builder::new()
            .name("NetDoctor".into())
            .spawn(move || {
                let fallback = work.fail(
                    lang.text(
                        "Opération interrompue. Les relevés déjà enregistrés restent disponibles.",
                        "The task stopped. Your saved readings are still available.",
                    )
                    .into(),
                );
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work.execute(&dir, lang, |v| {
                        let _ = tx.send_event(v);
                    })
                }))
                .unwrap_or(fallback);
                let _ = tx.send_event(result);
            })
            .is_err()
        {
            self.ctrl.state.accept(fail);
        }
    }

    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn act(&mut self, key: Action) {
        if self.closing {
            return;
        }
        if self.ctrl.state.loading && !matches!(key, Action::Stop | Action::CloseNote) {
            return;
        }
        if let Some(task) = self.ctrl.act(key) {
            self.spawn(task);
        }
        if let Action::SetLanguage(lang) = key
            && lang.save(&self.root).is_err()
        {
            self.ctrl.state.notify(
                lang.text(
                    "Impossible de mémoriser la langue sur ce PC.",
                    "Could not save your language preference on this PC.",
                )
                .into(),
            );
        }
        if let Some(c) = self.canvas.as_mut() {
            c.focus = None;
            c.pressed = None;
        }
        self.redraw();
    }

    fn pointer(&self) -> Option<Action> {
        let p = self.position?;
        let c = self.canvas.as_ref()?;
        hit(&c.marks, p.x as f32 / c.scale, p.y as f32 / c.scale - c.dy)
    }

    fn hover(&mut self) {
        let a = self.pointer();
        if let Some(c) = self.canvas.as_mut()
            && a != c.hover
        {
            c.hover = a;
            if let Some(w) = &self.window {
                w.set_cursor(if a.is_some() {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                })
            }
            self.redraw()
        }
    }

    fn key(&mut self, key: NamedKey) {
        let Some(c) = self.canvas.as_mut() else {
            return;
        };
        let total = c.marks.len();
        match key {
            NamedKey::Tab
            | NamedKey::ArrowLeft
            | NamedKey::ArrowRight
            | NamedKey::ArrowDown
            | NamedKey::ArrowUp
                if total > 0 =>
            {
                let prev = matches!(key, NamedKey::ArrowLeft | NamedKey::ArrowUp)
                    || (key == NamedKey::Tab && self.shift);
                let index = c.marks.iter().position(|v| Some(v.1) == c.focus);
                let next = if prev {
                    (index.unwrap_or(0) + total - 1) % total
                } else {
                    index.map_or(0, |i| (i + 1) % total)
                };
                c.focus = Some(c.marks[next].1);
                self.redraw();
            }
            NamedKey::Enter | NamedKey::Space => {
                if let Some(a) = c.focus {
                    self.act(a)
                }
            }
            NamedKey::Escape => {
                let k = if self.ctrl.state.note.is_some() {
                    Action::CloseNote
                } else if self.ctrl.state.screen == Screen::Detail {
                    Action::Back
                } else {
                    Action::Go(Screen::Home)
                };
                self.act(k);
            }
            _ => {}
        }
    }

    fn start_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let mut attrs = Window::default_attributes()
            .with_title("NetDoctor")
            .with_window_icon(icon())
            .with_visible(false)
            .with_inner_size(LogicalSize::new(1030., 700.4))
            .with_min_inner_size(LogicalSize::new(770., 524.));
        if let Some(m) = el.primary_monitor() {
            let space = m.size().to_logical::<f64>(m.scale_factor());
            let width = 1030f64
                .min((space.height - 96.) / 0.68)
                .min(space.width - 45.)
                .max(770.);
            attrs = attrs.with_inner_size(LogicalSize::new(width, width * 0.68));
        }
        let w = Rc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let ctx = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
        self.surface = Some(softbuffer::Surface::new(&ctx, w.clone()).map_err(|e| e.to_string())?);
        self.window = Some(w.clone());
        w.set_visible(true);
        w.request_redraw();
        Ok(())
    }

    fn draw(&mut self) -> Result<(), String> {
        let lang = self.ctrl.state.language;
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return Ok(());
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        if self
            .canvas
            .as_ref()
            .is_none_or(|c| c.px.width() != size.width || c.px.height() != size.height)
        {
            surface.resize(w, h).map_err(|e| e.to_string())?;
            self.canvas = Canvas::new(size.width, size.height);
        }
        let c = self
            .canvas
            .as_mut()
            .ok_or(lang.text("Taille de fenêtre indisponible", "Window size unavailable"))?;
        c.render(&self.ctrl.state);
        let mut buffer = surface.buffer_mut().map_err(|e| e.to_string())?;
        for (dst, src) in buffer.iter_mut().zip(c.px.data().as_chunks::<4>().0) {
            *dst = u32::from_be_bytes([0, src[0], src[1], src[2]]);
        }
        window.pre_present_notify();
        buffer.present().map_err(|e| e.to_string())?;
        self.hover();
        if !self.ready {
            self.ready = true;
            self.spawn(Work::Refresh);
        }
        Ok(())
    }

    fn maybe_exit(&self, el: &ActiveEventLoop) {
        if self.closing && self.ctrl.state.live.is_none() && !self.ctrl.state.exporting {
            el.exit();
        }
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let lang = self.ctrl.state.language;
        if self.window.is_none()
            && let Err(e) = self.start_window(el)
        {
            show_error(&localized!(
                lang,
                "Ouverture de la fenêtre impossible. {e}",
                "Could not open the window. {e}"
            ));
            el.exit();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: Event) {
        let finished = matches!(event, Event::Done(_) | Event::Failed(_));
        if matches!(&event,Event::Note(t) if t.is_empty()) {
            return;
        }
        self.ctrl.state.accept(event);
        if finished {
            if let Some(c) = self.canvas.as_mut() {
                c.focus = None;
                c.pressed = None;
            }
            self.ctrl.cancel = None;
            if !self.closing {
                self.spawn(Work::Refresh);
            }
        }
        self.maybe_exit(el);
        self.redraw();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let lang = self.ctrl.state.language;
        match e {
            WindowEvent::CloseRequested => {
                self.act(Action::Stop);
                self.closing = true;
                self.maybe_exit(el)
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    show_error(&localized!(
                        lang,
                        "Affichage impossible. {e}",
                        "Could not display the window. {e}"
                    ));
                    el.exit()
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.position = Some(position);
                self.hover();
            }
            WindowEvent::CursorLeft { .. } => {
                self.position = None;
                self.hover();
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let target = self.pointer();
                if let Some(c) = self.canvas.as_mut() {
                    if state == ElementState::Pressed {
                        c.focus = None;
                        c.pressed = target;
                    } else if c.pressed.take() == target
                        && let Some(key) = target
                    {
                        self.act(key);
                    }
                    self.redraw()
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.ctrl.state.screen == Screen::History => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y != 0. {
                    self.act(if y > 0. { Action::Prev } else { Action::Next })
                }
            }
            WindowEvent::ModifiersChanged(m) => self.shift = m.state().shift_key(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let Key::Named(key) = event.logical_key {
                    self.key(key)
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let mut deadline = None;
        if self.ctrl.state.screen == Screen::Live
            && self.ctrl.state.live.as_ref().is_some_and(Live::monitor)
        {
            if self.last_tick.elapsed() >= Duration::from_secs(1) {
                self.last_tick = now;
                self.redraw();
            }
            deadline = Some(self.last_tick + Duration::from_secs(1));
        }
        if let Some((_, until)) = &self.ctrl.state.note {
            if now >= *until {
                self.ctrl.state.note = None;
                self.redraw()
            } else {
                deadline = Some(deadline.map_or(*until, |d| d.min(*until)));
            }
        }
        el.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn run(root: PathBuf, lang: Language) -> anyhow::Result<()> {
    let el = EventLoop::<Event>::with_user_event().build()?;
    let mut app = App {
        window: None,
        surface: None,
        canvas: None,
        ctrl: Controller {
            state: State {
                language: lang,
                ..State::default()
            },
            cancel: None,
        },
        root,
        proxy: el.create_proxy(),
        position: None,
        shift: false,
        closing: false,
        last_tick: Instant::now(),
        ready: false,
    };
    el.run_app(&mut app)?;
    Ok(())
}

fn main() {
    let Ok(root) = engine::data_root() else {
        show_error("Dossier de données introuvable. / Data folder not found.");
        return;
    };
    let lang = Language::load(&root);
    if let Err(e) = run(root, lang) {
        show_error(&localized!(
            lang,
            "Impossible d’ouvrir NetDoctor. {e}",
            "Could not open NetDoctor. {e}"
        ));
    }
}
