//! Converts between any supported formats:
//! `cargo run -p cybermind-core --example convert -- map.xmind map.md`

use anyhow::{Context, Result};
use cybermind_core::export::{Format, export};
use cybermind_core::import;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: convert <input> <output>";
    let (input, output) = (args.next().context(usage)?, args.next().context(usage)?);
    let document = import::open(&input, &std::fs::read(&input)?)?;
    let extension = output.rsplit('.').next().unwrap_or_default();
    let format = Format::ALL
        .into_iter()
        .find(|format| format.extension() == extension)
        .with_context(|| format!("unknown output format .{extension}"))?;
    std::fs::write(&output, export(&document, 0, None, format)?)?;
    Ok(())
}
