//! Updates from a server on this computer into a temporary folder.

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::path::Path;

use cybermind_update::{Installed, Place, Source, check, system, to_hex};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

/// Serves the files until the test ends. Returns the address.
fn serve(files: impl Fn(&str) -> HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let files = files(&address);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0; 4096];
            let length = stream.read(&mut buffer).unwrap();
            let request = String::from_utf8_lossy(&buffer[..length]).into_owned();
            let path = request.split(' ').nth(1).unwrap_or_default();
            let (status, body) = match files.get(path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &[][..]),
            };
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(body).ok();
        }
    });
    address
}

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        // Stored as it is, so that a test can damage it.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .unix_permissions(0o755);
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

struct Release {
    version: &'static str,
    archive: Vec<u8>,
    /// What the manifest says about the archive.
    hash: String,
    signer: SigningKey,
    /// What the server says instead of the signed notes.
    changed_notes: Option<&'static str>,
}

impl Release {
    fn new(version: &'static str) -> Self {
        let archive = archive(&[("CyberMind/cybermind", "new"), ("CyberMind/extra", "more")]);
        Release {
            version,
            hash: to_hex(&Sha256::digest(&archive)),
            archive,
            signer: SigningKey::from_bytes(&[7; 32]),
            changed_notes: None,
        }
    }

    fn source(self) -> Source {
        let address = serve(|address| {
            let manifest = serde_json::json!({
                "version": self.version, "notes": "Better",
                "files": { system(): { "url": format!("{address}/a.zip"), "sha256": self.hash } },
            });
            let mut manifest = manifest.to_string();
            let signature = to_hex(&self.signer.sign(manifest.as_bytes()).to_bytes());
            if let Some(notes) = self.changed_notes {
                manifest = manifest.replace("Better", notes);
            }
            HashMap::from([
                ("/latest.json".into(), manifest.into_bytes()),
                ("/latest.json.sig".into(), signature.into_bytes()),
                ("/a.zip".into(), self.archive.clone()),
            ])
        });
        let key = SigningKey::from_bytes(&[7; 32]).verifying_key();
        Source {
            url: format!("{address}/latest.json"),
            key: to_hex(key.as_bytes()),
        }
    }
}

#[tokio::test]
async fn a_newer_version_is_found_and_installed() {
    let source = Release::new("0.10.0").source();
    let update = check(&source, "0.9.0").await.unwrap().unwrap();
    assert_eq!(
        (update.version.to_string(), &*update.notes),
        ("0.10.0".into(), "Better")
    );
    let bytes = update.download().await.unwrap();

    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("cybermind");
    fs::write(&program, "old").unwrap();
    fs::write(folder.path().join("mine.txt"), "kept").unwrap();
    let installed = Installed::of(&program).unwrap();
    assert!(installed.is_writable());
    installed.replace(&bytes).unwrap();
    assert_eq!(names(folder.path()), ["cybermind", "extra", "mine.txt"]);
    assert_eq!(fs::read_to_string(&program).unwrap(), "new");
}

#[tokio::test]
async fn old_versions_and_strangers_are_refused() {
    let source = Release::new("0.9.0").source();
    assert!(check(&source, "0.9.0").await.unwrap().is_none());
    assert!(check(&source, "1.0.0").await.unwrap().is_none());

    let mut release = Release::new("2.0.0");
    release.signer = SigningKey::from_bytes(&[8; 32]);
    let error = check(&release.source(), "1.0.0").await.unwrap_err();
    assert!(error.to_string().contains("not signed"), "{error}");

    let mut release = Release::new("2.0.0");
    release.changed_notes = Some("Worse!");
    let error = check(&release.source(), "1.0.0").await.unwrap_err();
    assert!(error.to_string().contains("not signed"), "{error}");

    let source = Source {
        url: "http://example.com/latest.json".into(),
        key: "00".repeat(32),
    };
    assert!(check(&source, "1.0.0").await.is_err());
}

#[tokio::test]
async fn a_broken_download_is_refused() {
    let mut other = Release::new("2.0.0");
    other.hash = "0".repeat(64);
    let mut half = Release::new("2.0.0");
    half.archive.truncate(half.archive.len() / 2);
    for release in [other, half] {
        let update = check(&release.source(), "1.0.0").await.unwrap().unwrap();
        let error = update.download().await.unwrap_err();
        assert!(error.to_string().contains("damaged"), "{error}");
    }
}

#[test]
fn a_mac_bundle_is_replaced_as_a_whole() {
    let folder = tempfile::tempdir().unwrap();
    let bundle = folder.path().join("My Mind.app");
    let program = bundle.join("Contents/MacOS/cybermind");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, "old").unwrap();
    fs::write(bundle.join("Contents/stale"), "").unwrap();
    let installed = Installed::of(&program).unwrap();
    assert_eq!(installed.place, Place::Bundle(bundle.clone()));
    let new = archive(&[("CyberMind.app/Contents/MacOS/cybermind", "new")]);
    installed.replace(&new).unwrap();
    assert_eq!(fs::read_to_string(&program).unwrap(), "new");
    assert_eq!(names(&bundle.join("Contents")), ["MacOS"]);
    assert_eq!(names(folder.path()), ["My Mind.app"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&program).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }
}

#[test]
fn a_bad_archive_leaves_the_old_version() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("cybermind");
    fs::write(&program, "old").unwrap();
    let installed = Installed::of(&program).unwrap();
    let outside = archive(&[("../escaped", "x")]);
    let two_tops = archive(&[("A/cybermind", "new"), ("B/x", "")]);
    // Stops after the first file is unpacked, as it does when the disk is full.
    let mut half = archive(&[("A/cybermind", "new"), ("A/large", "0123456789")]);
    let content = half.windows(10).position(|part| part == b"0123456789");
    half[content.unwrap()] = b'x';
    let without_program = archive(&[("A/extra", "new")]);
    let bad_archives = [
        outside,
        two_tops,
        half,
        without_program,
        b"not a zip".to_vec(),
    ];
    for bad in bad_archives {
        assert!(installed.replace(&bad).is_err());
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
        assert_eq!(names(folder.path()), ["cybermind"]);
    }
    assert!(!folder.path().parent().unwrap().join("escaped").exists());
}

#[test]
fn an_archive_without_an_app_leaves_the_old_bundle() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("My App.app/Contents/MacOS/cybermind");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, "old").unwrap();
    let installed = Installed::of(&program).unwrap();
    let a_file = archive(&[("CyberMind.app", "new")]);
    let an_empty_folder = archive(&[("CyberMind.app/", "")]);
    let no_program = archive(&[("CyberMind.app/Contents/Info.plist", "new")]);
    for bad in [a_file, an_empty_folder, no_program] {
        let error = installed.replace(&bad).unwrap_err();
        assert!(error.to_string().contains("not contain the app"), "{error}");
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");
        assert_eq!(names(folder.path()), ["My App.app"]);
    }
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
