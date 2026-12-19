//! Smoke tests for the packaged command. No public network requests.

use netdoctor::{demo, storage::Store};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

struct Workspace(PathBuf);
impl Workspace {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "netdoctor-tests-{}-{}",
            std::process::id(),
            rand::random::<u32>()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }

    fn run(&self, argv: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_netdoctor"))
            .args(argv)
            .env("NETDOCTOR_DATA_DIR", &self.0)
            .current_dir(&self.0)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, argv: &[&str]) -> String {
        let command = self.run(argv);
        assert!(
            command.status.success(),
            "{}",
            String::from_utf8_lossy(&command.stderr)
        );
        String::from_utf8(command.stdout).unwrap()
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn no_terminal_no_prompt() {
    let d = Workspace::new();
    assert!(d.ok(&[]).contains("Usage:"));
    assert!(d.ok(&["--version"]).contains(env!("CARGO_PKG_VERSION")));
    assert!(!d.run(&["monitor", "--interval", "1s"]).status.success());
    assert!(!d.run(&["speed"]).status.success());
    assert!(!d.0.join("history.sqlite3").exists());
}

#[test]
fn offline_demo_never_replaces_a_file() {
    let d = Workspace::new();
    let output = d.ok(&[
        "demo",
        "--pdf",
        "--out",
        "rapport.pdf",
        "--sha256",
        "--no-color",
    ]);
    assert!(output.contains("FICTIVES"));
    assert!(!output.contains('\u{1b}'));
    let p = d.0.join("rapport.pdf");
    let data = fs::read(&p).unwrap();
    assert!(data.starts_with(b"%PDF-"));
    use sha2::{Digest, Sha256};
    assert_eq!(
        fs::read_to_string(d.0.join("rapport.pdf.sha256")).unwrap(),
        format!("{:x}  rapport.pdf\n", Sha256::digest(&data))
    );
    assert!(
        !d.run(&["demo", "--csv", "--out", "rapport.pdf"])
            .status
            .success()
    );
    assert_eq!(fs::read(&p).unwrap(), data);
    assert!(!d.0.join("history.sqlite3").exists());
}

fn populate(dir: &Path) {
    let db = Store::open(&dir.join("history.sqlite3")).unwrap();
    let sample = demo::fixture().unwrap();
    let id = db.begin(&sample.meta).unwrap();
    for r in &sample.rounds {
        db.save(id, r).unwrap()
    }
    db.finish(id, "simulation").unwrap();
}

#[test]
fn session_export_and_explicit_delete() {
    let d = Workspace::new();
    populate(&d.0);
    assert!(d.ok(&["history", "--session", "1"]).contains("217/230"));
    d.ok(&[
        "report",
        "--json",
        "--session",
        "1",
        "--out",
        "nested/log.json",
    ]);
    d.ok(&["report", "--csv", "--out", "log.csv"]);
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(d.0.join("nested/log.json")).unwrap()).unwrap();
    assert_eq!(report["analysis"]["tcp_ok"], 217);
    assert_eq!(report["analysis"]["events"].as_array().unwrap().len(), 3);
    assert_eq!(
        fs::read_to_string(d.0.join("log.csv"))
            .unwrap()
            .lines()
            .count(),
        1151
    );
    assert!(!d.run(&["history", "--delete", "1"]).status.success());
    d.ok(&["history", "--delete", "1", "--yes"]);
    assert!(!d.run(&["report", "--pdf"]).status.success());
    assert!(d.0.join("nested/log.json").exists());
}

#[test]
fn config_and_bad_input() {
    let d = Workspace::new();
    d.ok(&["config", "--init"]);
    assert!(!d.run(&["config", "--init"]).status.success());
    fs::write(d.0.join("config.toml"), "interval_s = 1").unwrap();
    assert!(!d.run(&["check", "--local"]).status.success());
    assert!(!d.0.join("history.sqlite3").exists());
}

#[cfg(windows)]
#[tokio::test]
async fn windows_echo_loopback() {
    use netdoctor::{model::Outcome, platform::echo};
    let test = echo(std::net::Ipv4Addr::LOCALHOST, None, 2000, "loopback").await;
    assert_eq!(test.outcome, Outcome::Ok, "{test:?}");
}

#[test]
fn console_uses_desktop_language_unless_overridden() {
    let d = Workspace::new();
    fs::write(d.0.join("language.txt"), "en\n").unwrap();
    assert!(d.ok(&["--help"]).contains("Connection diagnostics"));
    let output = d.ok(&["demo", "--out", "example.pdf"]);
    assert!(output.contains("SIMULATED DATA"));
    let data = fs::read(d.0.join("example.pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&data);
    assert!(pdf.contains("/Lang (en)") && pdf.contains("Technical results"));
    assert!(
        d.ok(&["demo", "--lang=fr", "--out", "exemple.pdf"])
            .contains("FICTIVES")
    );
    assert!(d.ok(&["--help"]).contains("Connection diagnostics"));
    let error = d.run(&["monitor", "--interval", "1s"]);
    assert!(!error.status.success());
    assert!(String::from_utf8_lossy(&error.stderr).contains("between 10 and 86400 seconds"));
    assert!(!d.0.join("history.sqlite3").exists());
}

#[test]
fn translating_a_previous_session_preserves_the_readings() {
    let d = Workspace::new();
    populate(&d.0);
    let export = |lang: &str| {
        let name = format!("{lang}.json");
        d.ok(&[
            "--lang",
            lang,
            "report",
            "--session",
            "1",
            "--json",
            "--out",
            &name,
        ]);
        let bytes = fs::read(d.0.join(name)).unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    let fr = export("fr");
    let en = export("en");
    assert_eq!(fr["session"], en["session"]);
    assert_eq!(fr["analysis"]["groups"], en["analysis"]["groups"]);
    assert_eq!(fr["summary"]["periods"], en["summary"]["periods"]);
    assert_eq!(fr["summary"]["periods"].as_array().unwrap().len(), 3);
    assert_eq!(fr["summary"]["local"], en["summary"]["local"]);
    assert_eq!(fr["summary"]["remote"], en["summary"]["remote"]);
    assert_ne!(fr["summary"]["headline"], en["summary"]["headline"]);
    assert!(
        en["summary"]["share"]
            .as_str()
            .unwrap()
            .contains("check my line")
    );
}
