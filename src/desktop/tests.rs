use super::{model::*, paint::*};
use netdoctor::{demo, engine::Job};
use std::path::PathBuf;

#[test]
fn render_main_screens() {
    let mut canvas = Canvas::new(1100, 748).unwrap();
    let mut s = State {
        interface: "Wi-Fi".into(),
        ..State::default()
    };
    let mut check_screen = |name: &str, s: &State| {
        canvas.render(s);
        for ([x, y, w, h], act) in &canvas.marks {
            assert_eq!(hit(&canvas.marks, x + w / 2., y + h / 2.), Some(*act));
            assert!(
                *x >= 0. && *y >= 0. && x + w <= WIDTH + 0.5 && y + h <= HEIGHT + 0.5,
                "{act:?}"
            );
        }
        if let Some(dir) = std::env::var_os("ND_SCREENS") {
            canvas
                .px
                .save_png(PathBuf::from(dir).join(format!("{name}.png")))
                .unwrap();
        }
    };
    check_screen("accueil", &s);
    s.screen = Screen::Setup;
    check_screen("surveillance", &s);
    let fixture = demo::fixture().unwrap();
    s.rows.push(Row::new(
        1,
        &fixture.meta,
        "terminée",
        fixture.rounds.len() as i64,
    ));
    s.screen = Screen::History;
    check_screen("historique", &s);
    s.detail = Some(Box::new(Detail::new(&fixture)));
    s.screen = Screen::Detail;
    check_screen("bilan", &s);
    let mut live = Live::new(Job::Monitor {
        duration: 1800,
        interval: 30,
    });
    for (i, r) in fixture.rounds.iter().take(60).enumerate() {
        live.push(readings(r), i as u64 + 1, 60);
    }
    live.start -= std::time::Duration::from_secs(1770);
    s.live = Some(live);
    s.screen = Screen::Live;
    check_screen("mesures", &s);
}

#[test]
fn application_icons_load() {
    assert!(super::icon().is_some());
    assert!(include_bytes!("../../assets/netdoctor.ico").starts_with(&[0, 0, 1, 0, 7, 0]));
    let Some(dir) = std::env::var_os("ND_SCREENS") else {
        return;
    };
    let sizes = [16_u32, 24, 32, 48, 64, 128, 256];
    let mut table = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let mut c = Canvas::new(n, n).unwrap();
        c.scale = 1.;
        c.dy = 0.;
        c.logo(0., 0., n as f32);
        let image = c.px.encode_png().unwrap();
        table.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        table.extend((image.len() as u32).to_le_bytes());
        table.extend(((6 + sizes.len() * 16 + data.len()) as u32).to_le_bytes());
        data.extend(image);
    }
    table.extend(data);
    std::fs::write(PathBuf::from(dir).join("netdoctor.ico"), table).unwrap();
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("nd-desktop-{}", rand::random::<u64>())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn controller() -> super::Controller {
    super::Controller {
        state: State::default(),
        cancel: None,
    }
}

#[test]
fn old_history_to_both_pdfs_and_demo_is_separate() {
    let temp = Temp::new();
    let root = &temp.0;
    let mut ctrl = controller();
    let work = ctrl.act(Action::Read(0)).unwrap();
    ctrl.state.accept(work.execute(root, |_| {}));
    assert_eq!(ctrl.state.screen, Screen::Detail);
    assert!(!root.exists());
    let mut fixture = demo::fixture().unwrap();
    fixture.meta.program = "0.2.1".into();
    fixture.meta.mode = "monitor".into();
    let db = netdoctor::engine::database(root).unwrap();
    let id = db.begin(&fixture.meta).unwrap();
    for r in &fixture.rounds {
        db.save(id, r).unwrap();
    }
    db.finish(id, "terminée").unwrap();
    db.begin(&fixture.meta).unwrap();
    let fetch = ctrl.act(Action::Go(Screen::History)).unwrap();
    ctrl.state.accept(fetch.execute(root, |_| {}));
    assert_eq!(ctrl.state.rows.len(), 1);
    let mut c = Canvas::new(1000, 680).unwrap();
    c.render(&ctrl.state);
    let click = hit(&c.marks, 355., 165.).unwrap();
    assert_eq!(click, Action::Read(id));
    let read = ctrl.act(click).unwrap();
    ctrl.state.accept(read.execute(root, |_| {}));
    assert_eq!(ctrl.state.screen, Screen::Detail);
    assert_eq!(ctrl.state.detail.as_ref().unwrap().id, id);
    c.render(&ctrl.state);
    for (x, pages) in [(360., 1), (600., 4)] {
        let button = hit(&c.marks, x, 601.).unwrap();
        let Some(super::Work::Export(session, summary)) = ctrl.act(button) else {
            panic!("No export")
        };
        assert_eq!(session, id);
        let path = export(root, session, summary).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains(&format!("/Count {pages}")));
        ctrl.state.accept(Event::Exported("OK".into()));
    }
    ctrl.act(Action::Back);
    assert_eq!(ctrl.state.screen, Screen::History);
    assert_eq!(db.load(Some(id)).unwrap().rounds.len(), 230);
}

#[test]
fn monitor_navigation_and_cancel_before_first_probe() {
    let temp = Temp::new();
    let mut ctrl = controller();
    ctrl.act(Action::Go(Screen::Setup));
    ctrl.act(Action::Period(0));
    ctrl.act(Action::Duration(1));
    let work = ctrl.act(Action::Start).unwrap();
    assert!(matches!(
        ctrl.state.live.as_ref().unwrap().job,
        Job::Monitor {
            duration: 1800,
            interval: 10
        }
    ));
    assert!(ctrl.act(Action::Start).is_none());
    ctrl.act(Action::Go(Screen::History));
    assert!(ctrl.state.live.is_some());
    ctrl.act(Action::Go(Screen::Setup));
    assert_eq!(ctrl.state.screen, Screen::Live);
    ctrl.act(Action::Stop);
    let event = work.execute(&temp.0, |e| assert!(matches!(e, Event::Started(_))));
    assert!(matches!(event, Event::Done(None)));
    ctrl.state.accept(event);
    assert!(ctrl.state.live.is_none());
    assert_eq!(
        netdoctor::engine::database(&temp.0)
            .unwrap()
            .history(0)
            .unwrap()[0]
            .2,
        "arrêtée"
    );
}

#[cfg(not(windows))]
#[test]
fn interrupt_after_first_local_round_keeps_data() {
    // No network on the non-Windows local-only platform stub.
    let temp = Temp::new();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let stop = std::cell::RefCell::new(Some(tx));
    let result = measure(&temp.0, Job::Local, rx, |e| {
        if let Event::Tick(_, 1, 3) = e {
            stop.borrow_mut().take().unwrap().send(()).unwrap();
        }
    })
    .unwrap();
    let Event::Done(Some(d)) = result else {
        panic!("missing session")
    };
    assert!(d.partial);
    assert_eq!(load(&temp.0, d.id).unwrap().rounds.len(), 1);
}

#[test]
fn responsive_layout_and_pagination() {
    let mut ctrl = controller();
    let meta = demo::fixture().unwrap().meta;
    ctrl.state.rows = (1..=15)
        .map(|i| Row::new(i, &meta, "terminée", 3))
        .collect();
    ctrl.act(Action::Go(Screen::History));
    ctrl.act(Action::Next);
    ctrl.act(Action::Next);
    ctrl.act(Action::Next);
    assert_eq!(ctrl.state.offset, 12);
    ctrl.act(Action::Prev);
    assert_eq!(ctrl.state.offset, 6);
    for (w, h) in [(770, 524), (1030, 700), (1600, 820), (900, 1100)] {
        let mut canvas = Canvas::new(w, h).unwrap();
        canvas.render(&ctrl.state);
        assert_eq!(
            canvas
                .marks
                .iter()
                .filter(|m| matches!(m.1, Action::Read(k) if k>0))
                .count(),
            6
        );
        for ([x, y, b, d], act) in &canvas.marks {
            assert!(
                *x >= 0.
                    && y + canvas.dy >= 0.
                    && x + b <= canvas.width + 0.1
                    && (y + d + canvas.dy) * canvas.scale <= h as f32 + 0.1,
                "{act:?}"
            );
        }
    }
}

#[test]
fn home_shortcuts() {
    let mut canvas = Canvas::new(1000, 680).unwrap();
    canvas.render(&State::default());
    assert_eq!(hit(&canvas.marks, 822., 429.), Some(Action::Start));
    assert_eq!(
        hit(&canvas.marks, 92., 195.),
        Some(Action::Go(Screen::Setup))
    );
    assert_eq!(
        hit(&canvas.marks, 92., 248.),
        Some(Action::Go(Screen::History))
    );
}

#[test]
#[ignore = "manual timing in release mode"]
fn measure_home_render_time() {
    let state = State::default();
    let now = std::time::Instant::now();
    let mut c = Canvas::new(1100, 748).unwrap();
    c.render(&state);
    println!("Offscreen first layout and rendering {:?}", now.elapsed());
    let mut times = Vec::new();
    for _ in 0..51 {
        let start = std::time::Instant::now();
        c.render(&state);
        std::hint::black_box(c.px.data());
        times.push(start.elapsed());
    }
    times.sort();
    println!("Offscreen median {:?}, p95 {:?}", times[25], times[48]);
}
