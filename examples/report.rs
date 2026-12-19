use netdoctor::{demo, language::Language, report};
fn main() -> anyhow::Result<()> {
    let sample = demo::fixture()?;
    for (name, lang) in [("exemple", Language::Fr), ("example", Language::En)] {
        std::fs::write(
            format!("docs/{name}.pdf"),
            report::render_in(&sample, report::Format::Pdf, lang)?,
        )?;
    }
    Ok(())
}
