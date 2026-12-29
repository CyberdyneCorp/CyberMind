//! Signs releases.
//!
//! ```sh
//! cargo run -p cybermind-update --example sign -- new-key secret.key   # prints the public key
//! cargo run -p cybermind-update --example sign -- secret.key latest.json
//! ```

use std::fs;
use std::io::Write;

use anyhow::{Context, Result, anyhow, bail};
use cybermind_update::{from_hex, to_hex};
use ed25519_dalek::{Signer, SigningKey};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new-key", file] => new_key(file),
        [key, file] => sign(key, file),
        _ => bail!("usage: sign new-key KEYFILE | sign KEYFILE MANIFEST"),
    }
}

fn new_key(file: &str) -> Result<()> {
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).map_err(|error| anyhow!("no random numbers: {error}"))?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut output = options
        .open(file)
        .context("the key file must not exist yet")?;
    output.write_all(to_hex(&secret).as_bytes())?;
    let public = SigningKey::from_bytes(&secret).verifying_key();
    println!("{}", to_hex(public.as_bytes()));
    Ok(())
}

fn sign(key: &str, file: &str) -> Result<()> {
    let secret = from_hex(fs::read_to_string(key)?.trim())?;
    let signature = SigningKey::from_bytes(&secret).sign(&fs::read(file)?);
    fs::write(format!("{file}.sig"), to_hex(&signature.to_bytes()))?;
    Ok(())
}
