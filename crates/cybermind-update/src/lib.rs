//! Finds, checks and installs new versions.
//!
//! A release has a manifest, `latest.json`, and its signature,
//! `latest.json.sig`. The manifest names the archive for each system with its
//! hash, so one signature vouches for everything, whoever hosts the files.

mod install;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use install::{Installed, Place};

const LARGEST_MANIFEST: usize = 1_000_000;
const LARGEST_ARCHIVE: usize = 500_000_000;
/// How long a server may stay silent. A slow download may take longer.
const PATIENCE: Duration = Duration::from_secs(30);

/// Where new versions come from and who signs them.
#[derive(Clone, Debug)]
pub struct Source {
    /// Address of the manifest.
    pub url: String,
    /// Public key as 64 hexadecimal digits.
    pub key: String,
}

impl Source {
    /// Chosen when the app is built. Builds without it never look.
    pub fn built_in() -> Option<Source> {
        let url = option_env!("CYBERMIND_UPDATE_URL")?;
        let key = option_env!("CYBERMIND_UPDATE_KEY")?;
        let complete = !url.is_empty() && !key.is_empty();
        complete.then(|| Source {
            url: url.to_owned(),
            key: key.to_owned(),
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub version: Version,
    #[serde(default)]
    pub notes: String,
    /// By system, such as `macos-aarch64`.
    pub files: BTreeMap<String, Archive>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    pub url: String,
    pub sha256: String,
}

/// A newer version for this system.
#[derive(Clone, Debug)]
pub struct Update {
    pub version: Version,
    pub notes: String,
    archive: Archive,
}

/// The name of this system in manifests.
pub fn system() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Asks the source for a version newer than `current`.
pub async fn check(source: &Source, current: &str) -> Result<Option<Update>> {
    let text = fetch(&source.url, LARGEST_MANIFEST).await?;
    let signature = fetch(&format!("{}.sig", source.url), LARGEST_MANIFEST).await?;
    let signature = String::from_utf8(signature)?;
    let manifest = verify(&text, signature.trim(), &source.key)?;
    newer(manifest, &current.parse()?)
}

fn verify(text: &[u8], signature: &str, key: &str) -> Result<Manifest> {
    let key = from_hex(key).context("the update key is damaged")?;
    let key = VerifyingKey::from_bytes(&key)?;
    let signature = Signature::from_bytes(&from_hex(signature).context("no signature")?);
    let signed = key.verify_strict(text, &signature);
    signed.context("the update is not signed by the maker of CyberMind")?;
    Ok(serde_json::from_slice(text)?)
}

/// Older versions are ignored even when they are signed, so nobody can bring
/// back a version with known problems.
fn newer(manifest: Manifest, current: &Version) -> Result<Option<Update>> {
    if manifest.version <= *current {
        return Ok(None);
    }
    let mut files = manifest.files;
    Ok(files.remove(&system()).map(|archive| Update {
        version: manifest.version,
        notes: manifest.notes,
        archive,
    }))
}

impl Update {
    /// Downloads the archive and makes sure that it is the right one.
    pub async fn download(&self) -> Result<Vec<u8>> {
        let bytes = fetch(&self.archive.url, LARGEST_ARCHIVE).await?;
        let hash = to_hex(&Sha256::digest(&bytes));
        ensure!(
            hash.eq_ignore_ascii_case(&self.archive.sha256),
            "the download is damaged"
        );
        Ok(bytes)
    }
}

async fn fetch(url: &str, largest: usize) -> Result<Vec<u8>> {
    fetch_within(url, largest, PATIENCE).await
}

async fn fetch_within(url: &str, largest: usize, patience: Duration) -> Result<Vec<u8>> {
    // Tests run a server on this computer.
    let safe = url.starts_with("https://") || url.starts_with("http://127.0.0.1:");
    ensure!(safe, "updates need a secure address");
    let agent = concat!("CyberMind/", env!("CARGO_PKG_VERSION"));
    let client = reqwest::Client::builder()
        .user_agent(agent)
        .connect_timeout(patience)
        .read_timeout(patience)
        .build()?;
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > largest {
            bail!("the download is larger than expected");
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

pub fn from_hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    ensure!(
        text.len() == 2 * N && text.is_ascii(),
        "expected {} hexadecimal digits",
        2 * N
    );
    let mut bytes = [0; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * index..2 * index + 2], 16)?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// Sends the text to everyone who asks and then says nothing more.
    fn stalling_server(text: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut open = Vec::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                assert!(stream.read(&mut [0; 4096]).unwrap() > 0);
                stream.write_all(text.as_bytes()).unwrap();
                open.push(stream);
            }
        });
        address
    }

    #[tokio::test]
    async fn a_server_that_stops_answering_is_an_error() {
        for text in ["", "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{}"] {
            let address = stalling_server(text);
            let fetched = fetch_within(&address, 1000, Duration::from_millis(200));
            let result = tokio::time::timeout(Duration::from_secs(20), fetched).await;
            let error = format!("{:#}", result.expect("still waiting").unwrap_err());
            assert!(error.contains("timed out"), "{error}");
        }
    }
}
