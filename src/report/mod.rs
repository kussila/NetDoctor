//! Offline exports. A session snapshot is immutable for the duration of each export.

mod pdf;
use crate::{analysis::analyze_in, language::Language, model::*};
use anyhow::{Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
pub enum Format {
    Csv,
    Json,
    Pdf,
    Summary,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Pdf | Self::Summary => "pdf",
        }
    }
}

#[derive(Serialize)]
struct JsonReport<'a> {
    schema: u8,
    session: &'a Session,
    analysis: crate::analysis::Analysis,
    summary: crate::summary::Summary,
}

fn csv_bytes(s: &Session) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record([
        "session", "mode", "round", "utc_ms", "utc", "method", "target", "outcome", "ms", "detail",
        "ttl",
    ])?;
    for (i, r) in s.rounds.iter().enumerate() {
        for item in &r.samples {
            w.serialize((
                s.id,
                &s.meta.mode,
                i + 1,
                r.at_ms,
                stamp(r.at_ms),
                item.method,
                &item.target,
                item.outcome,
                item.ms,
                &item.detail,
                item.ttl,
            ))?;
        }
    }
    Ok(w.into_inner()?)
}

pub fn render(session: &Session, fmt: Format) -> Result<Vec<u8>> {
    render_in(session, fmt, Language::Fr)
}

pub fn render_in(session: &Session, fmt: Format, lang: Language) -> Result<Vec<u8>> {
    anyhow::ensure!(!session.rounds.is_empty(), "Aucune mesure");

    Ok(match fmt {
        Format::Json => {
            let stats = analyze_in(session, lang);
            serde_json::to_vec_pretty(&JsonReport {
                schema: 1,
                session,
                summary: crate::summary::Summary::in_language(session, &stats, lang),
                analysis: stats,
            })?
        }
        Format::Csv => csv_bytes(session)?,
        Format::Pdf | Format::Summary => pdf::document(
            session,
            &analyze_in(session, lang),
            matches!(fmt, Format::Summary),
            lang,
        ),
    })
}

fn create(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?
    }
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .with_context(|| {
            format!(
                "Création impossible. Vérifiez le dossier et utilisez un nom libre ({})",
                path.display()
            )
        })?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

pub fn export(session: &Session, fmt: Format, output: &Path, checksum: bool) -> Result<()> {
    export_in(session, fmt, output, checksum, Language::Fr)
}

pub fn export_in(
    session: &Session,
    fmt: Format,
    output: &Path,
    checksum: bool,
    lang: Language,
) -> Result<()> {
    let bytes = render_in(session, fmt, lang)?;
    create(output, &bytes)?;
    if checksum {
        let mut path = output.as_os_str().to_owned();
        path.push(".sha256");
        let file = output
            .file_name()
            .context("Nom du fichier")?
            .to_string_lossy();
        let sum = format!("{:x}  {}\n", Sha256::digest(&bytes), file);
        create(&PathBuf::from(path), sum.as_bytes())
            .context("Export créé mais empreinte non enregistrée")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_rows_across_formats() {
        let s = crate::demo::fixture().unwrap();
        let rows: usize = s.rounds.iter().map(|r| r.samples.len()).sum();
        let bytes = render(&s, Format::Csv).unwrap();
        let mut reader = csv::Reader::from_reader(&bytes[..]);
        assert_eq!(
            reader
                .records()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
                .len(),
            rows
        );
        let j: serde_json::Value =
            serde_json::from_slice(&render(&s, Format::Json).unwrap()).unwrap();
        assert_eq!(
            j["session"]["rounds"].as_array().unwrap().len(),
            s.rounds.len()
        );
        let pdf = render(&s, Format::Pdf).unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.windows(5).any(|w| w == b"%%EOF"));
    }
}
