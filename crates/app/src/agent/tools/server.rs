//! The MCP server over stdio: newline-delimited JSON-RPC 2.0, as the
//! Model Context Protocol's stdio transport has it. It answers
//! `initialize`, `ping`, `tools/list` and `tools/call` ([`super::calls`]),
//! ignores notifications, and nothing else: no resources, prompts or
//! sampling. A small protocol, so no SDK (`rmcp` would bring tokio and
//! macros for four methods). Nothing but answers goes to stdout.
//!
//! `mtg-ai-set-creator mcp --set <folder>` runs it ([`run_cli`]); the CLI
//! backends start it themselves ([`super::codex_args`],
//! [`super::claude_args`]).

use serde_json::{Value, json};
use std::io::{BufRead, Write};

use super::calls::Scope;

/// The protocol versions the server speaks; it answers with the client's
/// when it is one of them, else the newest.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// The longest request line read (proposed TOML goes in one); a longer
/// one is answered with an error.
pub const MAX_LINE: usize = 256 * 1024;

pub const USAGE: &str = "mcp --set <set-dir> | mcp --play <play-library-dir> [--collection <folder>]";

/// `mcp --set <dir>` (or `--play <dir>`): serves the tools on stdin and
/// stdout until stdin closes.
pub fn run_cli(args: &[String]) {
    let Some(scope) = scope_of(args) else {
        eprintln!("usage: mtg-ai-set-creator {USAGE}");
        std::process::exit(2);
    };
    let (root, file) = match &scope {
        Scope::Set(root) => (root, "set.toml"),
        Scope::Collection { library, .. } => (library, card::play::SETS_FILE),
    };
    if !root.join(file).is_file() {
        let what = if file == "set.toml" { "a set folder" } else { "a Play library" };
        eprintln!("{} isn't {what} (no {file})", root.display());
        std::process::exit(2);
    }
    // A big format's cards take long to read: read them while the model
    // reads its request, for its first call to find them read (or wait
    // for the rest).
    if let Scope::Collection { library, folder } = scope.clone() {
        std::thread::spawn(move || super::calls::read_ahead(&library, folder.as_deref()));
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    if let Err(err) = serve(&scope, stdin.lock(), stdout.lock()) {
        eprintln!("mcp: {err}");
        std::process::exit(1);
    }
}

/// What the command line asks to serve; none when it isn't one.
pub fn scope_of(args: &[String]) -> Option<Scope> {
    let mut flags = crate::cli_args::Args::new(args);
    let set = flags.value("--set").ok()?;
    let play = flags.value("--play").ok()?;
    // `--format`: what it was called before.
    let collection = flags.value("--collection").ok()?.or(flags.value("--format").ok()?);
    if !flags.positional().ok()?.is_empty() {
        return None;
    }
    match (set, play, collection) {
        (Some(set), None, None) => Some(Scope::Set(set.into())),
        (None, Some(library), folder) => Some(Scope::Collection { library: library.into(), folder }),
        _ => None,
    }
}

/// Answers each request line of `input` on `output` until `input` ends.
pub fn serve(scope: &Scope, mut input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    loop {
        let line = match read_line(&mut input)? {
            Line::End => return Ok(()),
            Line::TooLong => Some(error(Value::Null, -32600, &format!("A request line is over {MAX_LINE} bytes."))),
            Line::Text(line) if line.trim().is_empty() => None,
            Line::Text(line) => answer(scope, &line),
        };
        if let Some(reply) = line {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
}

enum Line {
    Text(String),
    TooLong,
    End,
}

/// The next line, at most [`MAX_LINE`] bytes (the rest of a longer one is
/// skipped).
fn read_line(input: &mut impl BufRead) -> std::io::Result<Line> {
    let mut bytes = Vec::new();
    let mut too_long = false;
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(match (bytes.is_empty() && !too_long, too_long) {
                (true, _) => Line::End,
                (_, true) => Line::TooLong,
                _ => Line::Text(String::from_utf8_lossy(&bytes).into_owned()),
            });
        }
        let (chunk, done) = match buf.iter().position(|b| *b == b'\n') {
            Some(at) => (&buf[..at], Some(at + 1)),
            None => (buf, None),
        };
        if !too_long {
            if bytes.len() + chunk.len() > MAX_LINE {
                too_long = true;
                bytes.clear();
            } else {
                bytes.extend_from_slice(chunk);
            }
        }
        let used = done.unwrap_or(buf.len());
        input.consume(used);
        if done.is_some() {
            return Ok(if too_long { Line::TooLong } else { Line::Text(String::from_utf8_lossy(&bytes).into_owned()) });
        }
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// The answer to one request line; none for a notification.
pub fn answer(scope: &Scope, line: &str) -> Option<Value> {
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        // A response to us (we send no requests), or not a request.
        return request
            .get("id")
            .filter(|_| request.get("result").is_none() && request.get("error").is_none())
            .map(|id| error(id.clone(), -32600, "Invalid request"));
    };
    // A notification (`notifications/initialized`, a cancel): no answer.
    let id = request.get("id").cloned()?;
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => result(id, initialize(&params)),
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({"tools": tools_of(scope)})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            if !scope.tools().contains(&name) {
                return Some(error(id, -32602, &format!("Unknown tool: {name}")));
            }
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = match super::calls::call_in(scope, name, &args) {
                Ok(text) => (text, false),
                Err(err) => (format!("{err:#}"), true),
            };
            result(id, json!({"content": [{"type": "text", "text": text}], "isError": is_error}))
        }
        _ => error(id, -32601, &format!("Method not found: {method}")),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
    let version = VERSIONS.iter().find(|version| **version == asked).copied().unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": super::SERVER, "title": "Card Set Creator: the open set (read-only)", "version": env!("CARGO_PKG_VERSION")},
        "instructions": "Read-only lookups in the open set (cards, lore, lints, text fit, set facts) and real cards on Scryfall. Nothing here changes the set: changes go in your answer's actions block.",
    })
}

/// `scope`'s tools with their input schemas; a collection's say what they look
/// in, and how decks name a card.
fn tools_of(scope: &Scope) -> Vec<Value> {
    let mut tools = tool_list(matches!(scope, Scope::Collection { .. }));
    tools.retain(|tool| tool["name"].as_str().is_some_and(|name| scope.tools().contains(&name)));
    if matches!(scope, Scope::Collection { .. }) {
        for tool in &mut tools {
            let name = tool["name"].as_str().map(str::to_owned);
            tool["description"] = match name.as_deref() {
                Some("read_card") => {
                    "A card of the open format's sets: its whole TOML file, by its key (SWE:shock, in file) or name."
                }
                Some("search_cards") => {
                    let properties = &mut tool["inputSchema"]["properties"];
                    properties["set"] = json!({"type": "string", "description": "Only this set's printings."});
                    // What a search's last line says.
                    properties["page"] = json!({"type": "integer", "minimum": 1});
                    "The open format's cards matching every filter (none: all), a line each, a reprint once."
                }
                _ => continue,
            }
            .into();
        }
    }
    tools
}

/// Makes a local tool of its name, title, description, properties and the
/// ones required.
pub(super) type MakeTool = dyn Fn(&str, &str, &str, Value, &[&str]) -> Value;

/// The tools with their input schemas, all read-only.
pub fn tool_list(play: bool) -> Vec<Value> {
    let string = |description: &str| json!({"type": "string", "description": description});
    let limit = json!({"type": "integer", "minimum": 1, "maximum": super::calls::MAX_RESULTS,
        "description": format!("How many lines at most (default {}).", super::calls::DEFAULT_RESULTS)});
    let file = string("The card's file as the card list names it: bolt.toml, red/bolt.toml.");
    let name = string("Or the card's name (any case).");
    let toml = string("A proposed card's whole TOML, to check before answering with it.");
    let tool = |name: &str, title: &str, description: &str, properties: Value, required: &[&str], network: bool| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
            "annotations": {"title": title, "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": network},
        })
    };
    let local = move |name: &str, title: &str, description: &str, properties: Value, required: &[&str]| {
        tool(name, title, description, properties, required, false)
    };
    let mut tools = vec![
        tool(
            "read_card",
            "Read a card",
            "A card of the set: its whole TOML file, by file or name.",
            json!({"file": file, "name": name}),
            &[],
            false,
        ),
        tool(
            "search_cards",
            "Search the set's cards",
            "The set's cards that match every filter given, a line each: file | name | cost (mana value) | type | rarity | P/T | rules.",
            json!({
                "text": string("Words in the name or rules text."),
                "name": string("Words in the name."),
                "type": string("Words in the type line: creature, \"Human Wizard\", instant."),
                "color": string("WUBRG letters the card has (\"R\", \"WU\"), colorless or multicolor."),
                "rarity": string("common, uncommon, rare or mythic."),
                "mana_value": {"type": "integer", "minimum": 0, "description": "The mana value, exactly."},
                "keyword": string("A keyword or phrase in the rules text: flying, \"enters tapped\"."),
                "limit": limit,
            }),
            &[],
            false,
        ),
        tool(
            "read_lore",
            "Read a lore page",
            "A lore page of the set, whole: its path inside lore/ (characters/keiga.md).",
            json!({"page": string("The page: characters/keiga.md (or characters/keiga).")}),
            &["page"],
            false,
        ),
        tool(
            "search_lore",
            "Search the set's lore",
            "The lore pages whose path or text mentions the words, with the lines that do.",
            json!({"query": string("Words to look for."), "limit": limit}),
            &["query"],
            false,
        ),
        tool(
            "lint_card",
            "Lint a card",
            "The app's lints (templating, Oracle wording, missing fields) for a card of the set or for proposed TOML.",
            json!({"toml": toml, "file": file, "name": name}),
            &[],
            false,
        ),
        tool(
            "list_lints",
            "List the set's lints",
            "Every problem the app's lints find on the set's cards, counted by kind, with how many fix_lints fixes. With kinds or cards, each on a line.",
            json!({
                "kinds": {"type": "array", "items": {"type": "string"}, "description": "Only these: etb-wording."},
                "cards": {"type": "array", "items": {"type": "string"}, "description": "Only these, by file or name."},
            }),
            &[],
            false,
        ),
        tool(
            "check_fit",
            "Check the text fits",
            "Whether a card's name, type line and rules and flavor text fit its frame at a readable size, for a card of the set or proposed TOML.",
            json!({"toml": toml, "file": file, "name": name}),
            &[],
            false,
        ),
        tool(
            "scryfall_search",
            "Search real cards on Scryfall",
            "Real Magic cards for precedent (templating, costs, rates), most played first, as compact Oracle lines. Takes Scryfall syntax: t:creature c=r mv=2 r:common o:\"enters\" game:paper.",
            json!({"query": string("A Scryfall search."), "limit": limit}),
            &["query"],
            true,
        ),
        tool(
            "set_facts",
            "Set facts",
            "The counts the app computes for the set: rarities, colors, types, curve, creature sizes and types, keywords, archetypes.",
            json!({}),
            &[],
            false,
        ),
        super::compare::tool(&local),
        tool(
            "how_to",
            "How actions work",
            "How the actions of a topic work.",
            json!({"topics": {"type": "array", "items": {"type": "string"}, "description": "The topics' names."}}),
            &["topics"],
            false,
        ),
    ];
    tools.push(super::comments::tool(&local));
    tools.push(super::history::tool(&local, play));
    tools.extend(super::play::list(&local));
    tools
}
