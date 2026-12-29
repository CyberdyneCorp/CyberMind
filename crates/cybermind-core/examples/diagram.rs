//! Converts a Mermaid flowchart to a picture or to Mermaid text again:
//! `cargo run --example diagram in.mmd out.png`.

use cybermind_core::export::{Format, export};
use cybermind_core::import;

fn main() -> anyhow::Result<()> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let document = import::open(&paths[0], &std::fs::read(&paths[0])?)?;
    let format = match paths[1].rsplit_once('.') {
        Some((_, "mmd")) => Format::MermaidFlowchart,
        _ => Format::Png,
    };
    std::fs::write(&paths[1], export(&document, 0, None, format)?)?;
    Ok(())
}
