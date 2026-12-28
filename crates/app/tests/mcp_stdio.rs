//! The app's MCP server (`mtg-ai-set-creator mcp --set <dir>`) over real
//! stdio, as the Codex and Claude CLIs run it: a request per line in, an
//! answer per line out, nothing else on stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn the_server_answers_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Tiny\"\ncode = \"TNY\"\n").unwrap();
    std::fs::write(
        root.join("card/ember_bolt.toml"),
        "name = \"Ember Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrarity = \"common\"\nrules_text = \"Ember Bolt deals 3 damage to any target.\"\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_mtg-ai-set-creator"))
        .args(["mcp", "--set"])
        .arg(root)
        .env_remove("MTG_AGENT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: Value| -> Value {
        writeln!(stdin, "{request}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("{err}: {line:?}"))
    };
    let init = ask(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "mtg_set");
    let list = ask(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().filter_map(|tool| tool["name"].as_str()).collect();
    assert!(names.len() == tools.len() && ["read_card", "how_to"].iter().all(|name| names.contains(name)), "{names:?}");
    let card = ask(
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "read_card", "arguments": {"name": "Ember Bolt"}}}),
    );
    let text = card["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("deals 3 damage"), "{text}");
    let outside = ask(
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "read_lore", "arguments": {"page": "../set.toml"}}}),
    );
    assert_eq!(outside["result"]["isError"], true);
    drop(ask);
    drop(stdin);
    assert!(child.wait().unwrap().success(), "it ends when stdin closes");
}

#[test]
fn the_server_needs_a_set_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mtg-ai-set-creator"))
        .args(["mcp", "--set"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}
