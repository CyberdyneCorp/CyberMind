use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use cybermind_mcp::{AppMap, OpenMap};

const HELP: &str = "\
Lets AI assistants read and edit mind maps through the Model Context Protocol.

Usage: cybermind-mcp [--open] [FOLDER...]

--open  Also use the map that is open in the CyberMind app, after this was
        allowed in the app's Assistant panel.

Only map files inside the given folders can be read or changed. The assistant's
program starts this server itself; see the README for how to add it there.";

fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let count = args.len();
    args.retain(|arg| arg != "--open");
    let open = args.len() < count;
    if let Some(option) = args
        .iter()
        .find(|arg| arg.to_string_lossy().starts_with('-'))
    {
        bail!("unknown option {}\n\n{HELP}", option.display());
    }
    if args.is_empty() && !open {
        bail!("no folder was given\n\n{HELP}");
    }
    let open = match open {
        true => {
            let file = cybermind_mcp::live_file().context("there is no home folder")?;
            Some(Box::new(AppMap::new(file)) as Box<dyn OpenMap>)
        }
        false => None,
    };
    let folders = args.into_iter().map(PathBuf::from).collect();
    cybermind_mcp::serve(
        folders,
        open,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    )
}
