//! A Model Context Protocol server for mind maps, over standard input and
//! output. It speaks the stateless protocol of 2026-07-28 as well as the older
//! versions that start with `initialize`.

mod files;
mod live;

use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::Result;
use serde_json::{Value, json};

pub use files::Files;
pub use live::{AppMap, Live, data_folder, live_file};

const MODERN: &str = "2026-07-28";
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// The map that is open in the app.
pub trait OpenMap {
    /// Runs one of the tools of [`cybermind_core::tools`] on it.
    fn call(&self, tool: &str, args: Value) -> Result<String>;
}

/// Serves until the client closes the input.
pub fn serve(
    folders: Vec<PathBuf>,
    open: Option<Box<dyn OpenMap>>,
    input: impl BufRead,
    mut output: impl Write,
) -> Result<()> {
    let server = Server {
        files: Files::new(folders, open)?,
    };
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = server.answer(&line) {
            serde_json::to_writer(&mut output, &answer)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

struct Server {
    files: Files,
}

struct Failure {
    code: i32,
    message: String,
    data: Option<Value>,
}

fn failure(code: i32, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
        data: None,
    }
}

impl Server {
    /// `None` for notifications, which get no answer.
    fn answer(&self, line: &str) -> Option<Value> {
        let Ok(request) = serde_json::from_str::<Value>(line) else {
            return Some(error(Value::Null, failure(-32700, "this is not JSON")));
        };
        let id = request.get("id")?.clone();
        let Some(method) = request["method"].as_str() else {
            return Some(error(id, failure(-32600, "the request has no method")));
        };
        let params = &request["params"];
        let result = match params["_meta"][VERSION_KEY].as_str() {
            Some(version) => self.modern(method, params, version),
            None => self.legacy(method, params),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(failure) => error(id, failure),
        })
    }

    fn modern(&self, method: &str, params: &Value, version: &str) -> Result<Value, Failure> {
        if version != MODERN {
            let mut failure = failure(-32022, "Unsupported protocol version");
            failure.data = Some(json!({ "supported": [MODERN], "requested": version }));
            return Err(failure);
        }
        let cached = |mut result: Value| {
            result["ttlMs"] = 3_600_000.into();
            result["cacheScope"] = "private".into();
            result
        };
        let mut result = match method {
            "server/discover" => cached(json!({
                "supportedVersions": [MODERN],
                "capabilities": { "tools": {} },
                "instructions": self.files.guide(),
            })),
            "tools/list" => cached(self.list()),
            "tools/call" => self.call(params)?,
            _ => return Err(failure(-32601, format!("{method} is not supported"))),
        };
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ SERVER_KEY: info() });
        Ok(result)
    }

    fn legacy(&self, method: &str, params: &Value) -> Result<Value, Failure> {
        match method {
            "initialize" => {
                let wanted = params["protocolVersion"].as_str();
                let version = wanted.filter(|version| LEGACY.contains(version));
                Ok(json!({
                    "protocolVersion": version.unwrap_or(LEGACY[0]),
                    "capabilities": { "tools": {} },
                    "serverInfo": info(),
                    "instructions": self.files.guide(),
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.list()),
            "tools/call" => self.call(params),
            _ => Err(failure(-32601, format!("{method} is not supported"))),
        }
    }

    fn list(&self) -> Value {
        json!({ "tools": self.files.tools() })
    }

    fn call(&self, params: &Value) -> Result<Value, Failure> {
        let name = params["name"].as_str();
        let name = name.ok_or_else(|| failure(-32602, "the name of the tool is missing"))?;
        if !self.files.tools().iter().any(|tool| tool["name"] == name) {
            return Err(failure(-32602, format!("Unknown tool: {name}")));
        }
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        let (content, failed) = match self.files.call(name, args) {
            Ok(content) => (content, false),
            // For the assistant, which can correct itself.
            Err(error) => (files::text(format!("{error:#}")), true),
        };
        Ok(json!({ "content": [content], "isError": failed }))
    }
}

fn info() -> Value {
    json!({ "name": "cybermind", "title": "CyberMind", "version": env!("CARGO_PKG_VERSION") })
}

fn error(id: Value, failure: Failure) -> Value {
    let mut error = json!({ "code": failure.code, "message": failure.message });
    if let Some(data) = failure.data {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}
