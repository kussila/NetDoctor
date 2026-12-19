use netdoctor::{demo, report};
fn main() -> anyhow::Result<()> {
    let sample = demo::fixture()?;
    std::fs::write(
        "docs/exemple.pdf",
        report::render(&sample, report::Format::Pdf)?,
    )?;
    Ok(())
}
