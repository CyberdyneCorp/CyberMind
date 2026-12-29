//! Talks to the server the way MCP clients do.

use std::path::Path;

use anyhow::Result;
use cybermind_mcp::OpenMap;
use serde_json::{Value, json};

fn talk(folder: &Path, requests: &[Value]) -> Vec<Value> {
    talk_with(vec![folder.to_owned()], None, requests)
}

fn talk_with(
    folders: Vec<std::path::PathBuf>,
    open: Option<Box<dyn OpenMap>>,
    requests: &[Value],
) -> Vec<Value> {
    let input: String = requests.iter().map(|r| format!("{r}\n")).collect();
    let mut output = Vec::new();
    cybermind_mcp::serve(folders, open, input.as_bytes(), &mut output).unwrap();
    let lines = std::str::from_utf8(&output).unwrap().lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn call(name: &str, args: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })
}

fn answer(folder: &Path, name: &str, args: Value) -> (String, bool) {
    let result = &talk(folder, &[call(name, args)])[0]["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    (text.to_owned(), result["isError"] == true)
}

#[test]
fn older_clients_start_with_a_handshake() {
    let folder = tempfile::tempdir().unwrap();
    let initialize = |version: &str| json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": { "protocolVersion": version, "capabilities": {} } });
    let answers = talk(
        folder.path(),
        &[
            initialize("2025-06-18"),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            initialize("1999-01-01"),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" }),
        ],
    );
    assert_eq!(answers.len(), 4, "notifications are not answered");
    assert_eq!(answers[0]["id"], "a");
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == "create_map"));
    assert!(
        tools
            .iter()
            .all(|tool| tool["inputSchema"]["type"] == "object")
    );
    assert_eq!(answers[2]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(answers[3]["error"]["code"], -32601);
}

#[test]
fn newer_clients_send_their_version_each_time() {
    let folder = tempfile::tempdir().unwrap();
    let request = |method: &str, version: &str| json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": version } } });
    let answers = talk(
        folder.path(),
        &[
            request("server/discover", "2026-07-28"),
            request("tools/list", "2026-07-28"),
            request("tools/list", "2030-01-01"),
        ],
    );
    assert_eq!(
        answers[0]["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    for answer in &answers[..2] {
        let result = &answer["result"];
        assert_eq!(result["resultType"], "complete");
        assert!(result["ttlMs"].is_number() && result["cacheScope"].is_string());
        assert_eq!(
            result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
            "cybermind"
        );
    }
    assert_eq!(answers[2]["error"]["code"], -32022);
}

#[test]
fn damaged_messages_do_not_stop_the_server() {
    let mut output = Vec::new();
    let input = b"{oops\n\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";
    cybermind_mcp::serve(vec![], None, &input[..], &mut output).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains("-32700") && output.lines().count() == 2);
}

#[test]
fn maps_are_created_changed_and_exported() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    for file in ["a.cybermind", "b.xmind"] {
        let outline = "- Trip\n  - Flight\n  - Hotel";
        let (made, failed) = answer(
            path,
            "create_map",
            json!({ "file": file, "outline": outline }),
        );
        assert!(!failed && made.contains("Flight"), "{made}");
        let number = made.split('[').find(|part| part.contains("Hotel")).unwrap();
        let number: u64 = number.split(']').next().unwrap().parse().unwrap();
        let args = json!({ "file": file, "parent": number, "outline": "- Breakfast" });
        let (added, failed) = answer(path, "add_topics", args);
        assert!(!failed, "{added}");
        let updates = json!([{ "topic": number, "task": "todo" }]);
        let args = json!({ "file": file, "updates": updates });
        assert!(!answer(path, "update_topics", args).1);
        let (text, _) = answer(path, "export_map", json!({ "file": file, "format": "txt" }));
        assert_eq!(text, "Trip\n\tFlight\n\tHotel\n\t\tBreakfast\n");
    }
    let (list, _) = answer(path, "list_maps", json!({}));
    assert_eq!(list.lines().count(), 2, "{list}");
    for format in ["png", "board"] {
        let args = json!({ "file": "a.cybermind", "format": format });
        let image = &talk(path, &[call("export_map", args)])[0];
        assert_eq!(image["result"]["content"][0]["mimeType"], "image/png");
    }
    let args = json!({ "file": "a.cybermind", "format": "pdf", "output": "a.pdf" });
    assert!(!answer(path, "export_map", args).1);
    assert!(
        std::fs::read(path.join("a.pdf"))
            .unwrap()
            .starts_with(b"%PDF")
    );
}

/// XMind has no diagrams that can be edited, so one would come back as a picture.
#[test]
fn diagrams_are_not_written_to_xmind_files() {
    let folder = tempfile::tempdir().unwrap();
    let create = |file: &str| {
        let args = json!({ "file": file, "outline": "flowchart TD\n  A[One] --> B[Two]\n" });
        answer(folder.path(), "create_map", args)
    };
    let (text, failed) = create("flow.xmind");
    assert!(failed && text.contains(".cybermind"), "{text}");
    assert!(!folder.path().join("flow.xmind").exists());
    let (text, failed) = create("flow.cybermind");
    assert!(!failed, "{text}");
    let (text, _) = answer(
        folder.path(),
        "read_diagram",
        json!({ "file": "flow.cybermind" }),
    );
    assert!(
        text.contains("flowchart TD") && text.contains("-->"),
        "{text}"
    );
}

#[test]
fn files_outside_the_folder_are_refused() {
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.md");
    std::fs::write(&secret, "# Secret").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    std::fs::write(path.join("notes.md"), "# Notes\n- a").unwrap();
    std::fs::write(path.join("taken.cybermind"), "mine").unwrap();
    let up = format!(
        "../{}/secret.md",
        outside.path().file_name().unwrap().display()
    );
    let mut files = vec![secret.display().to_string(), up];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, path.join("link.md")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("new.cybermind"),
            path.join("new.cybermind"),
        )
        .unwrap();
        files.push("link.md".to_owned());
        let args = json!({ "file": "new.cybermind", "outline": "- x" });
        assert!(answer(path, "create_map", args).1);
    }
    for file in files {
        let (text, failed) = answer(path, "read_map", json!({ "file": file }));
        assert!(failed && !text.contains("Secret"), "{file}: {text}");
    }
    assert!(
        answer(
            path,
            "create_map",
            json!({ "file": "taken.cybermind", "outline": "- x" })
        )
        .1
    );
    assert_eq!(
        std::fs::read(path.join("taken.cybermind")).unwrap(),
        b"mine"
    );
    assert!(!answer(path, "read_map", json!({ "file": "notes.md" })).1);
    let args = json!({ "file": "notes.md", "parent": 1, "outline": "- x" });
    let (text, failed) = answer(path, "add_topics", args);
    assert!(failed && text.contains("only be read"), "{text}");
    assert_eq!(
        std::fs::read(path.join("notes.md")).unwrap(),
        b"# Notes\n- a"
    );
}

struct Echo;

impl OpenMap for Echo {
    fn call(&self, tool: &str, args: Value) -> Result<String> {
        Ok(format!("{tool} {args}"))
    }
}

#[test]
fn without_a_file_the_open_map_is_used() {
    let request = [call("read_map", json!({ "depth": 1 }))];
    let answers = talk_with(vec![], Some(Box::new(Echo)), &request);
    assert_eq!(
        answers[0]["result"]["content"][0]["text"],
        "read_map {\"depth\":1}"
    );
    let answers = talk_with(vec![], None, &request);
    assert_eq!(answers[0]["result"]["isError"], true);
}

#[test]
fn the_open_map_is_reached_only_with_the_secret() {
    use cybermind_mcp::{AppMap, Live, OpenMap};
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("CyberMind/live.json");
    let map = AppMap::new(file.clone());
    let error = map.call("read_map", json!({})).unwrap_err().to_string();
    assert!(error.contains("start CyberMind"), "{error}");

    let live = Live::start(file.clone(), |tool, args| match tool.as_str() {
        "read_map" => Ok(format!("[1] Root {args}")),
        _ => anyhow::bail!("there is no tool called {tool}"),
    })
    .unwrap();
    let text = map.call("read_map", json!({ "depth": 1 })).unwrap();
    assert_eq!(text, "[1] Root {\"depth\":1}");
    let error = map.call("other", json!({})).unwrap_err().to_string();
    assert_eq!(error, "there is no tool called other");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // Somebody who found the port but cannot read the file.
    let contact: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let copy = folder.path().join("guess.json");
    std::fs::write(
        &copy,
        json!({ "port": contact["port"], "secret": "x" }).to_string(),
    )
    .unwrap();
    let error = AppMap::new(copy).call("read_map", json!({})).unwrap_err();
    assert!(error.to_string().contains("may not"), "{error}");

    drop(live);
    assert!(!file.exists());
    assert!(map.call("read_map", json!({})).is_err());
}
