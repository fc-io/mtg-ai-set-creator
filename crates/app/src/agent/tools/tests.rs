use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::calls::Scope;
use super::calls::{self, MAX_OUTPUT, MAX_RESULTS};
use super::*;

const SET: &str = "name = \"Tiny\"\ncode = \"TNY\"\n";
const BOLT: &str = "name = \"Ember Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrarity = \"common\"\nrules_text = \"This spell deals 3 damage to any target.\"\nart_prompt = \"A bolt of fire\"\n";
const HOUND: &str = "name = \"Ash Hound\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature — Dog\"\nrarity = \"uncommon\"\nrules_text = \"Haste\"\npower = \"2\"\ntoughness = \"1\"\n";
const OWL: &str = "name = \"Tide Owl\"\nmana_cost = \"{2}{U}\"\ntype_line = \"Creature — Bird\"\nrarity = \"common\"\nrules_text = \"Flying\\nWhen this creature enters, draw a card.\"\npower = \"1\"\ntoughness = \"2\"\n";

/// A small set: three cards (one in a subfolder), two lore pages.
fn tiny_set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("set.toml", SET);
    write("card/ember_bolt.toml", BOLT);
    write("card/red/ash_hound.toml", HOUND);
    write("card/tide_owl.toml", OWL);
    write("lore/world.md", "# The World\n\nThe Ember Coast burns every summer.\n");
    write("lore/characters/keiga.md", "# Keiga\n\nA tide-star spirit of the coast.\n");
    dir
}

fn call(root: &Path, tool: &str, args: Value) -> anyhow::Result<String> {
    calls::call(root, tool, &args)
}

fn ok(root: &Path, tool: &str, args: Value) -> String {
    call(root, tool, args.clone()).unwrap_or_else(|err| panic!("{tool} {args}: {err:#}"))
}

fn err(root: &Path, tool: &str, args: Value) -> String {
    match call(root, tool, args.clone()) {
        Ok(text) => panic!("{tool} {args} answered: {text}"),
        Err(err) => format!("{err:#}"),
    }
}

#[test]
fn read_card_by_file_subfolder_and_name() {
    let set = tiny_set();
    let root = set.path();
    assert!(ok(root, "read_card", json!({"file": "ember_bolt.toml"})).contains("deals 3 damage"));
    assert!(ok(root, "read_card", json!({"file": "card/ember_bolt"})).contains("Ember Bolt"));
    let hound = ok(root, "read_card", json!({"file": "red/ash_hound.toml"}));
    assert!(hound.starts_with("# red/ash_hound.toml") && hound.contains("Haste"), "{hound}");
    assert!(ok(root, "read_card", json!({"file": "ash_hound.toml"})).contains("Haste"), "the base name alone");
    assert!(ok(root, "read_card", json!({"name": "tide owl"})).contains("Flying"));
    assert!(err(root, "read_card", json!({"file": "nope.toml"})).contains("no card file"));
    assert!(err(root, "read_card", json!({"name": "Nope"})).contains("No card"));
    assert!(err(root, "read_card", json!({})).contains("Give a file or a name"));
}

#[test]
fn nothing_outside_the_set_is_read() {
    let set = tiny_set();
    let root = set.path();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.toml"), "name = \"Secret\"\n").unwrap();
    std::fs::write(outside.path().join("secret.md"), "# Secret\n").unwrap();
    let secret = outside.path().join("secret.toml").display().to_string();
    for file in ["../set.toml", "../../etc/passwd", "/etc/passwd", secret.as_str(), "../lore/world.md", "set.toml"] {
        let answer = call(root, "read_card", json!({"file": file}));
        assert!(answer.is_err(), "{file}: {answer:?}");
        let answer = call(root, "lint_card", json!({"file": file}));
        assert!(answer.is_err(), "{file}: {answer:?}");
    }
    let secret_md = outside.path().join("secret.md").display().to_string();
    for page in ["../set.toml", "../card/ember_bolt.toml", "/etc/hosts", secret_md.as_str(), ".hidden.md", "world.toml"]
    {
        let answer = call(root, "read_lore", json!({"page": page}));
        assert!(answer.is_err(), "{page}: {answer:?}");
    }
    #[cfg(unix)]
    {
        // A card file or lore page that is a link out of the set isn't read.
        std::os::unix::fs::symlink(outside.path().join("secret.toml"), root.join("card/linked.toml")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.md"), root.join("lore/linked.md")).unwrap();
        assert!(err(root, "read_card", json!({"file": "linked.toml"})).contains("no card file"));
        assert!(err(root, "read_card", json!({"name": "Secret"})).contains("No card"));
        assert!(err(root, "read_lore", json!({"page": "linked.md"})).contains("no lore page"));
        assert!(!ok(root, "search_lore", json!({"query": "secret"})).contains("linked"));
        assert!(!ok(root, "search_cards", json!({"name": "secret"})).contains("linked"));
    }
}

#[test]
fn search_cards_filters() {
    let set = tiny_set();
    let root = set.path();
    let names = |args: Value| {
        let text = ok(root, "search_cards", args);
        let mut names: Vec<String> =
            text.lines().skip(1).filter_map(|line| line.split(" | ").next()).map(String::from).collect();
        names.sort();
        names
    };
    assert_eq!(names(json!({"color": "R"})), ["ember_bolt.toml", "red/ash_hound.toml"]);
    assert_eq!(names(json!({"type": "creature"})), ["red/ash_hound.toml", "tide_owl.toml"]);
    assert_eq!(names(json!({"rarity": "common", "color": "U"})), ["tide_owl.toml"]);
    assert_eq!(names(json!({"mana_value": 2})), ["red/ash_hound.toml"]);
    assert_eq!(names(json!({"keyword": "flying"})), ["tide_owl.toml"]);
    assert_eq!(names(json!({"text": "damage"})), ["ember_bolt.toml"]);
    assert_eq!(names(json!({"name": "hound"})), ["red/ash_hound.toml"]);
    assert_eq!(names(json!({"color": "multicolor"})), Vec::<String>::new());
    let all = ok(root, "search_cards", json!({}));
    assert!(all.starts_with("3 of 3 cards match"), "{all}");
    assert!(all.contains("Ash Hound | {1}{R} (2) | Creature — Dog | uncommon | 2/1 | Haste"), "{all}");
    assert_eq!(ok(root, "search_cards", json!({"name": "zzz"})), "No cards match.");
    let one = ok(root, "search_cards", json!({"limit": 1}));
    assert!(one.contains("… 2 more"), "{one}");
}

#[test]
fn lore_pages_and_search() {
    let set = tiny_set();
    let root = set.path();
    let page = ok(root, "read_lore", json!({"page": "characters/keiga"}));
    assert!(page.starts_with("# lore/characters/keiga.md") && page.contains("tide-star"), "{page}");
    assert!(ok(root, "read_lore", json!({"page": "lore/world.md"})).contains("Ember Coast"));
    assert!(err(root, "read_lore", json!({"page": "nope.md"})).contains("no lore page"));
    let found = ok(root, "search_lore", json!({"query": "coast"}));
    assert!(found.starts_with("2 lore pages match"), "{found}");
    assert!(found.contains("world.md: The Ember Coast burns every summer."), "{found}");
    assert!(ok(root, "search_lore", json!({"query": "dragons"})).contains("No lore page"));
}

#[test]
fn lints_and_fit_of_a_card_or_a_draft() {
    let set = tiny_set();
    let root = set.path();
    assert_eq!(ok(root, "lint_card", json!({"file": "ember_bolt.toml"})), "ember_bolt.toml: no lints.");
    // An old ETB wording, proposed.
    let draft = "name = \"Old Owl\"\nmana_cost = \"{2}{U}\"\ntype_line = \"Creature — Bird\"\nrarity = \"common\"\nrules_text = \"When Old Owl enters the battlefield, draw a card.\"\npower = \"1\"\ntoughness = \"1\"\nart_prompt = \"An owl\"\n";
    let lints = ok(root, "lint_card", json!({"toml": draft}));
    assert!(lints.starts_with("The proposed card:") && lints.contains("etb"), "{lints}");
    assert!(err(root, "lint_card", json!({"toml": "name = "})).contains("doesn't parse"));
    let long = "x".repeat(calls::MAX_TOML + 1);
    assert!(err(root, "check_fit", json!({"toml": long})).contains("over"));

    assert!(ok(root, "check_fit", json!({"file": "ember_bolt.toml"})).contains("everything fits"));
    let wall = "Draw a card, then discard a card unless you sacrifice a creature. ".repeat(30);
    let crowded = format!(
        "name = \"Wall of Words\"\nmana_cost = \"{{U}}\"\ntype_line = \"Instant\"\nrarity = \"common\"\nrules_text = \"{wall}\"\n"
    );
    let fit = ok(root, "check_fit", json!({"toml": crowded}));
    assert!(fit.contains("don't fit the text box"), "{fit}");
}

#[test]
fn set_facts_counts_the_cards() {
    let set = tiny_set();
    let facts = ok(set.path(), "set_facts", json!({}));
    assert!(facts.contains("3 cards"), "{facts}");
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("set.toml"), SET).unwrap();
    assert_eq!(ok(empty.path(), "set_facts", json!({})), "The set has no cards yet.");
}

#[test]
fn scryfall_search_checks_its_query_without_the_network() {
    let set = tiny_set();
    let root = set.path();
    assert!(err(root, "scryfall_search", json!({})).contains("Give a Scryfall query"));
    let long = "t:creature ".repeat(40);
    assert!(err(root, "scryfall_search", json!({"query": long})).contains("over"));
    let json = r#"{"object":"list","data":[
        {"name":"Shock","mana_cost":"{R}","cmc":1,"type_line":"Instant","oracle_text":"Shock deals 2 damage to any target.","rarity":"common"},
        {"name":"Grizzly Bears","mana_cost":"{1}{G}","cmc":2,"type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","rarity":"common"}]}"#;
    let cards = crate::agent::scryfall::parse_search(json).unwrap();
    let lines = calls::scryfall_lines("t:instant", &cards, 1);
    assert!(lines.contains("Shock | {R} | Instant | common |  | Shock deals 2 damage to any target."), "{lines}");
    assert!(lines.contains("… 1 more") && !lines.contains("Grizzly"), "{lines}");
    assert!(calls::scryfall_lines("q", &[], 5).contains("finds no cards"));
}

#[test]
fn answers_are_bounded() {
    let set = tiny_set();
    let root = set.path();
    let flavor = "A long tale. ".repeat(4_000);
    let big = format!("{BOLT}flavor_text = \"{flavor}\"\n");
    std::fs::write(root.join("card/ember_bolt.toml"), big).unwrap();
    let text = ok(root, "read_card", json!({"file": "ember_bolt.toml"}));
    assert!(text.chars().count() <= MAX_OUTPUT + 60, "{}", text.chars().count());
    assert!(text.contains("(cut: "), "says it was cut");
    for n in 0..60 {
        std::fs::write(root.join(format!("card/bear_{n}.toml")), HOUND.replace("Ash Hound", &format!("Bear {n}")))
            .unwrap();
    }
    let many = ok(root, "search_cards", json!({"limit": 500}));
    assert_eq!(
        many.lines().count(),
        1 + MAX_RESULTS + 1,
        "the header, at most MAX_RESULTS lines, and the rest's count"
    );
}

/// Every file of the folder and its contents, to see that nothing changed.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                out.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_server_never_writes() {
    let set = tiny_set();
    let root = set.path();
    let before = tree(root);
    let draft = BOLT.replace("Ember Bolt", "New Bolt");
    let calls = [
        ("read_card", json!({"file": "ember_bolt.toml"})),
        ("search_cards", json!({"text": "bolt"})),
        ("read_lore", json!({"page": "world.md"})),
        ("search_lore", json!({"query": "keiga"})),
        ("lint_card", json!({"toml": draft})),
        ("lint_card", json!({"file": "tide_owl.toml"})),
        ("check_fit", json!({"toml": draft})),
        ("check_fit", json!({"name": "Ash Hound"})),
        ("set_facts", json!({})),
    ];
    let input: String = calls
        .iter()
        .enumerate()
        .map(|(id, (name, args))| {
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
                .to_string()
                + "\n"
        })
        .collect();
    let mut output = Vec::new();
    server::serve(&Scope::Set(root.to_path_buf()), Cursor::new(input), &mut output).unwrap();
    let answers: Vec<Value> =
        String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers.len(), calls.len());
    for answer in &answers {
        assert_eq!(answer["result"]["isError"], false, "{answer}");
    }
    assert_eq!(tree(root), before, "no file was made, changed or removed");
}

/// The answers to `lines`, a request per line, as `serve` writes them.
fn serve(root: &Path, lines: &[Value]) -> Vec<Value> {
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let mut output = Vec::new();
    server::serve(&Scope::Set(root.to_path_buf()), Cursor::new(input), &mut output).unwrap();
    String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn speaks_mcp_over_lines() {
    let set = tiny_set();
    let root = set.path();
    let answers = serve(
        root,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": "three", "method": "tools/call", "params": {"name": "read_card", "arguments": {"name": "Ash Hound"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "read_card", "arguments": {"file": "../set.toml"}}}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "write_card", "arguments": {}}}),
            json!({"jsonrpc": "2.0", "id": 6, "method": "resources/list"}),
            json!({"jsonrpc": "2.0", "id": 7, "method": "ping"}),
        ],
    );
    assert_eq!(answers.len(), 7, "no answer to the notification: {answers:?}");
    let init = &answers[0]["result"];
    assert_eq!(init["protocolVersion"], "2025-06-18");
    assert_eq!(init["serverInfo"]["name"], SERVER);
    assert!(init["capabilities"]["tools"].is_object());

    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOLS);
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{tool}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        let network = tool["name"] == "scryfall_search";
        assert_eq!(tool["annotations"]["openWorldHint"], network, "{tool}");
    }

    assert_eq!(answers[2]["id"], "three");
    assert_eq!(answers[2]["result"]["isError"], false);
    assert!(answers[2]["result"]["content"][0]["text"].as_str().unwrap().contains("Haste"));
    assert_eq!(answers[3]["result"]["isError"], true, "an error the model reads: {}", answers[3]);
    assert_eq!(answers[4]["error"]["code"], -32602, "no such tool");
    assert_eq!(answers[5]["error"]["code"], -32601, "no resources");
    assert_eq!(answers[6]["result"], json!({}));
}

#[test]
fn bad_lines_get_errors_and_the_server_goes_on() {
    let set = tiny_set();
    let root = set.path();
    let huge = format!("{}\n", "x".repeat(server::MAX_LINE + 10));
    let input = format!(
        "not json\n\n{huge}{}\n{}\n",
        json!({"jsonrpc": "2.0", "id": 9, "result": {}}),
        json!({"jsonrpc": "2.0", "id": 10, "method": "ping"})
    );
    let mut output = Vec::new();
    server::serve(&Scope::Set(root.to_path_buf()), Cursor::new(input), &mut output).unwrap();
    let answers: Vec<Value> =
        String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers.len(), 3, "{answers:?}");
    assert_eq!(answers[0]["error"]["code"], -32700);
    assert_eq!(answers[1]["error"]["code"], -32600, "the long line");
    assert_eq!(answers[2]["id"], 10);
    // An unknown protocol version gets the newest.
    let init = server::answer(
        &Scope::Set(root.to_path_buf()),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}})
            .to_string(),
    )
    .unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn codex_gets_our_server_with_only_its_tools() {
    let server = Server::with_command(PathBuf::from("/Applications/App.app/mtg"), Path::new("/sets/My \"Set\""));
    let args = codex_args(&server);
    assert!(args.chunks(2).all(|pair| pair[0] == "-c"), "{args:?}");
    // Each value is TOML, as `-c` reads it.
    let mut table = toml::Table::new();
    for pair in args.chunks(2) {
        let (key, value) = pair[1].split_once('=').unwrap();
        let value: toml::Value = toml::from_str::<toml::Table>(&format!("x = {value}")).unwrap()["x"].clone();
        let key = key.strip_prefix(&format!("mcp_servers.{SERVER}.")).expect("only our server's keys");
        table.insert(key.to_string(), value);
    }
    assert_eq!(table["command"].as_str(), Some("/Applications/App.app/mtg"));
    let server_args: Vec<&str> = table["args"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(server_args, ["mcp", "--set", "/sets/My \"Set\""]);
    let enabled: Vec<&str> = table["enabled_tools"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(enabled, TOOLS);
    assert_eq!(table["enabled"].as_bool(), Some(true));
    assert_eq!(table["default_tools_approval_mode"].as_str(), Some("approve"));
}

#[test]
fn claude_gets_only_our_server_and_its_tools() {
    let server = Server::with_command(PathBuf::from("/bin/mtg"), Path::new("/sets/a"));
    let config: Value = serde_json::from_str(&claude_mcp_config(&server)).unwrap();
    let servers = config["mcpServers"].as_object().unwrap();
    assert_eq!(servers.keys().collect::<Vec<_>>(), [SERVER]);
    assert_eq!(servers[SERVER]["command"], "/bin/mtg");
    assert_eq!(servers[SERVER]["args"], json!(["mcp", "--set", "/sets/a"]));
    let args = claude_args(&server);
    assert_eq!(args[0], "--mcp-config");
    assert_eq!(args[2], "--allowedTools");
    let allowed: Vec<&str> = args[3].split(',').collect();
    assert_eq!(allowed.len(), TOOLS.len());
    assert!(allowed.iter().all(|tool| tool.starts_with("mcp__mtg_set__")), "{allowed:?}");
    assert!(allowed.contains(&"mcp__mtg_set__read_card"));
}

/// `text`, shown to a person, has no card's key (`SWE:shock`), file, deck's key,
/// version's id or title-sized heading in it.
pub(crate) fn assert_for_a_person(text: &str) {
    for line in text.lines() {
        assert!(!line.starts_with('#'), "a big heading: {line}\n{text}");
        for word in line.split(|c: char| c.is_whitespace() || "()|,*“”".contains(c)) {
            let key = word.split_once(':').is_some_and(|(code, id)| {
                !code.is_empty()
                    && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    && !id.is_empty()
                    && code.chars().any(|c| c.is_ascii_uppercase())
            });
            let id = word.len() >= 8
                && word.bytes().all(|b| b.is_ascii_hexdigit())
                && word.bytes().any(|b| b.is_ascii_digit());
            let file = word.contains(".toml") || word.contains(".md") || word == "key";
            assert!(!key && !id && !file, "{word} is the model's: {line}\n{text}");
        }
    }
}

#[test]
fn the_system_prompt_says_what_the_tools_are_for() {
    let plain = system_prompt(false);
    assert_eq!(plain, crate::agent::guide::whole());
    assert!(plain.contains(NO_TOOLS_PHRASE), "the phrase the tools replace is still in the prompt");
    let tools = system_prompt(true);
    assert!(!tools.contains(NO_TOOLS_PHRASE));
    assert!(tools.ends_with(TOOLS_PROMPT));
    for tool in TOOLS {
        assert!(TOOLS_PROMPT.contains(tool), "{tool}");
    }
    assert!(TOOLS_PROMPT.contains("actions block"));
}

#[test]
fn tool_calls_make_a_status_line() {
    let mut calls = Calls::default();
    assert_eq!(calls.status(), "");
    assert_eq!(calls.take("mcp__mtg_set__read_card").as_deref(), Some("Looking up 1 card"));
    assert_eq!(calls.take("mtg_set.read_card").as_deref(), Some("Looking up 2 cards"));
    calls.take("read_card");
    assert_eq!(calls.take("scryfall_search").as_deref(), Some("Looking up 3 cards, 1 Scryfall search"));
    assert_eq!(calls.take("Bash"), None, "not ours");
    assert_eq!(calls.take("mcp__other__read_card"), None);
    let chunk = status_chunk("Looking up 1 card");
    assert_eq!(status_of(&chunk), Some("Looking up 1 card"));
    assert_eq!(status_of("Plain text"), None);
}

/// Each call reads the set as it is then: a card edited (to text of the
/// same length too), added, deleted or renamed since the last call, a
/// folder linked in from outside the set (never read) or from inside it,
/// and a folder swapped for a link out of the set.
#[test]
fn each_call_reads_the_set_as_it_is_now() {
    let set = tiny_set();
    let root = set.path();
    let names = |root: &Path| ok(root, "search_cards", json!({"limit": 40}));
    assert!(names(root).contains("Ember Bolt"));
    // Edited, the same length.
    std::fs::write(root.join("card/ember_bolt.toml"), BOLT.replace("deals 3", "deals 4")).unwrap();
    assert!(ok(root, "read_card", json!({"file": "ember_bolt.toml"})).contains("deals 4 damage"));
    assert!(ok(root, "lint_card", json!({"file": "ember_bolt.toml"})).contains("ember_bolt"));
    // Added, renamed, deleted.
    std::fs::write(root.join("card/red/fire_imp.toml"), HOUND.replace("Ash Hound", "Fire Imp")).unwrap();
    assert!(names(root).contains("Fire Imp"));
    std::fs::rename(root.join("card/red/fire_imp.toml"), root.join("card/red/flame_imp.toml")).unwrap();
    assert!(ok(root, "read_card", json!({"name": "Fire Imp"})).starts_with("# red/flame_imp.toml"));
    std::fs::remove_file(root.join("card/red/flame_imp.toml")).unwrap();
    assert!(!names(root).contains("Fire Imp"));
    assert!(ok(root, "set_facts", json!({})).contains('3'));
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.toml"), "name = \"Secret\"\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("card/out")).unwrap();
        assert!(!names(root).contains("Secret"), "a folder linked from outside");
        std::fs::remove_file(root.join("card/out")).unwrap();
        // A folder of the set linked in again: inside the set.
        std::fs::create_dir_all(root.join("more")).unwrap();
        std::fs::write(root.join("more/gull.toml"), OWL.replace("Tide Owl", "Sea Gull")).unwrap();
        std::os::unix::fs::symlink(root.join("more"), root.join("card/more")).unwrap();
        let found = names(root);
        assert_eq!(found.contains("Sea Gull"), call(root, "read_card", json!({"name": "Sea Gull"})).is_ok());
        // The subfolder swapped for a link out of the set.
        assert!(names(root).contains("Ash Hound"));
        std::fs::rename(root.join("card/red"), outside.path().join("red")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("red"), root.join("card/red")).unwrap();
        assert!(!names(root).contains("Ash Hound"), "{}", names(root));
        assert!(err(root, "read_card", json!({"file": "red/ash_hound.toml"})).contains("no card file"));
    }
}

/// A call reads only the card files changed since the last: none when
/// nothing changed, the one edited.
#[test]
fn a_call_reads_only_the_card_files_changed_since_the_last() {
    let set = tiny_set();
    let root = set.path();
    let reads = || calls::READS.with(std::cell::Cell::get);
    ok(root, "set_facts", json!({}));
    let before = reads();
    let first = ok(root, "search_cards", json!({"limit": 40}));
    assert_eq!(reads() - before, 0, "nothing changed");
    std::fs::write(root.join("card/tide_owl.toml"), OWL.replace("Tide Owl", "Tide Hawk")).unwrap();
    let before = reads();
    let again = ok(root, "search_cards", json!({"limit": 40}));
    assert_eq!(reads() - before, 1, "the edited card");
    assert_eq!(again, first.replace("Tide Owl", "Tide Hawk"));
}

#[test]
fn a_color_the_cost_doesnt_tell_is_searched_and_said() {
    let set = tiny_set();
    let whelp = "name = \"Whelp\"\nmana_cost = \"{0}\"\ncolor = \"red\"\ntype_line = \"Creature — Dragon\"\n\
                 rarity = \"common\"\npower = \"1\"\ntoughness = \"1\"\n";
    std::fs::write(set.path().join("card/whelp.toml"), whelp).unwrap();
    let red = ok(set.path(), "search_cards", json!({"color": "R", "mana_value": 0}));
    assert!(red.contains("Whelp | {0} (0) red | Creature — Dragon"), "{red}");
    assert!(!ok(set.path(), "search_cards", json!({"color": "colorless"})).contains("Whelp"));
}
