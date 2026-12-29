//! Lets the server reach the map that is open in the app.
//!
//! The app listens on this computer only and writes the port and a secret into
//! a file that belongs to the user. Whoever cannot read the file is refused.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::OpenMap;

const LONGEST_REQUEST: u64 = 4_000_000;
/// The app answers between two frames, unless a dialog holds it up.
const PATIENCE: Duration = Duration::from_secs(20);

/// Where CyberMind keeps its files.
pub fn data_folder() -> Option<PathBuf> {
    let home = std::env::home_dir;
    let data = if cfg!(target_os = "macos") {
        home()?.join("Library/Application Support")
    } else if cfg!(target_os = "windows") {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        data.or_else(|| Some(home()?.join(".local/share")))?
    };
    Some(data.join("CyberMind"))
}

/// The file through which the server finds the app.
pub fn live_file() -> Option<PathBuf> {
    Some(data_folder()?.join("live.json"))
}

type Handler = dyn Fn(String, Value) -> Result<String> + Send + Sync;

/// Answers servers until it is dropped.
pub struct Live {
    file: PathBuf,
    address: SocketAddr,
    secret: String,
    stopped: Arc<AtomicBool>,
}

impl Live {
    /// `handler` gets the name and arguments of a tool, on another thread.
    pub fn start(
        file: PathBuf,
        handler: impl Fn(String, Value) -> Result<String> + Send + Sync + 'static,
    ) -> Result<Live> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|error| anyhow!("no random numbers: {error}"))?;
        let secret: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let stopped = Arc::new(AtomicBool::new(false));
        let contact = json!({ "port": address.port(), "secret": secret });
        write_private(&file, &contact.to_string())
            .with_context(|| format!("{} cannot be written", file.display()))?;

        let (stop, known) = (stopped.clone(), secret.clone());
        let handler: Arc<Handler> = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (known, handler) = (known.clone(), handler.clone());
                std::thread::spawn(move || answer(stream, &known, &*handler));
            }
        });
        Ok(Live {
            file,
            address,
            secret,
            stopped,
        })
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        // Another window of the app may have taken over the file.
        let contact = std::fs::read_to_string(&self.file).unwrap_or_default();
        if contact.contains(&self.secret) {
            std::fs::remove_file(&self.file).ok();
        }
        // Wakes the thread, which then ends.
        TcpStream::connect(self.address).ok();
    }
}

/// Creates the file anew, readable by nobody else from the start.
fn write_private(file: &Path, text: &str) -> Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if file.symlink_metadata().is_ok() {
        std::fs::remove_file(file)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)?.write_all(text.as_bytes())?;
    Ok(())
}

fn answer(mut stream: TcpStream, secret: &str, handler: &Handler) {
    let result = request(&stream, secret).and_then(|(tool, args)| handler(tool, args));
    let answer = match result {
        Ok(text) => json!({ "text": text }),
        Err(error) => json!({ "error": format!("{error:#}") }),
    };
    // The other side may have given up.
    writeln!(stream, "{answer}").ok();
}

fn request(stream: &TcpStream, secret: &str) -> Result<(String, Value)> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut request = read_line(stream)?;
    if request["secret"].as_str() != Some(secret) {
        bail!("this program may not use the map");
    }
    let tool = request["tool"].as_str().context("no tool was named")?;
    Ok((tool.to_owned(), request["args"].take()))
}

fn read_line(stream: &TcpStream) -> Result<Value> {
    let mut line = String::new();
    BufReader::new(stream.take(LONGEST_REQUEST)).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}

/// The open map, seen from the server.
pub struct AppMap {
    file: PathBuf,
}

impl AppMap {
    pub fn new(file: PathBuf) -> Self {
        AppMap { file }
    }

    fn connect(&self) -> Result<(TcpStream, Value)> {
        let contact: Value = serde_json::from_str(&std::fs::read_to_string(&self.file)?)?;
        let port = contact["port"].as_u64().context("no port")?;
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, u16::try_from(port)?))?;
        Ok((stream, contact))
    }
}

impl OpenMap for AppMap {
    fn call(&self, tool: &str, args: Value) -> Result<String> {
        let (mut stream, contact) = self.connect().map_err(|_| {
            anyhow!(
                "The open map cannot be reached. Ask the user to start CyberMind and to turn on \
                 \"Let other assistants use the open map\" in its Assistant panel"
            )
        })?;
        stream.set_read_timeout(Some(PATIENCE))?;
        let request = json!({ "secret": contact["secret"], "tool": tool, "args": args });
        writeln!(stream, "{request}")?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line)?;
        let answer: Value = serde_json::from_str(&line).context("CyberMind did not answer")?;
        match answer["text"].as_str() {
            Some(text) => Ok(text.to_owned()),
            None => bail!("{}", answer["error"].as_str().unwrap_or("no answer")),
        }
    }
}
