//! Read-only tools for the agent: a small MCP server the app itself runs
//! (`mtg-ai-set-creator mcp --set <folder>`, [`server`]) so the model can
//! look things up instead of relying only on what the request carries:
//! a card's whole TOML, a search of the set's cards or lore, a lore page,
//! the lints and text fit of a draft, the set facts and real cards on
//! Scryfall ([`calls`]).
//!
//! The server only reads, and only inside the one set folder; the
//! answer's changes still go only through its actions block
//! ([`super::actions`]). Both CLI backends start it as their only MCP
//! server when the "Let the agent look things up" setting is on
//! ([`enabled`]): Codex with `-c mcp_servers.mtg_set.…` ([`codex_args`]),
//! Claude with `--mcp-config` and `--allowedTools` ([`claude_args`]).
//! The tool calls they report show in the chat's status line
//! ([`Calls`], "Looking up 3 cards…").

pub mod calls;
mod comments;
mod compare;
mod format_cards;
pub(crate) mod history;
mod play;
pub(crate) use play::names;
pub mod server;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The server's name in the CLIs' MCP config: its tools are
/// `mcp__mtg_set__read_card` to Claude, `mtg_set.read_card` to Codex.
pub const SERVER: &str = "mtg_set";

/// The subcommand that runs the server.
pub const SUBCOMMAND: &str = "mcp";

/// Every tool the server has, by name.
pub const TOOLS: [&str; 13] = [
    "read_card",
    "search_cards",
    "read_lore",
    "search_lore",
    "lint_card",
    "list_lints",
    "check_fit",
    "scryfall_search",
    "set_facts",
    "compare_sets",
    "how_to",
    "read_comments",
    "read_history",
];

/// Those it has in Constructed: over the cards of the open format's sets, and
/// the library's decks.
pub const PLAY_TOOLS: [&str; 9] = [
    "read_card",
    "search_cards",
    "how_to",
    "read_comments",
    "read_history",
    "read_decks",
    "draw_odds",
    "sample_hands",
    "suggest_swaps",
];

/// How a group of actions works, which the instructions only name: the
/// `how_to` tool gives it.
pub struct Topic {
    pub name: &'static str,
    /// The line the instructions have: its actions.
    pub about: &'static str,
    pub text: &'static str,
}

/// Who a tool's answer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    /// The model: cards and decks by the keys and files its actions take.
    Model,
    /// A person, in the chat of the built-in helper: names as they are
    /// printed, never a key or a file, small headings and short lists.
    Person,
}

/// `names` in one line, at most `most` of them: "Shock, Bolt and 12 more".
pub fn some_of(names: &[String], most: usize) -> String {
    match names.len() > most {
        true => format!("{} and {} more", names[..most].join(", "), names.len() - most),
        false => names.join(", "),
    }
}

/// Every tool of either server, once.
pub fn every_tool() -> impl Iterator<Item = &'static str> {
    TOOLS.into_iter().chain(PLAY_TOOLS.into_iter().filter(|tool| !TOOLS.contains(tool)))
}

/// Whether the agent gets the tools: the "Let the agent look things up"
/// setting (`MTG_AGENT_TOOLS`).
pub fn enabled() -> bool {
    crate::settings::get_bool(crate::settings::Key::AgentTools)
}

/// How a CLI starts the server for the set at `root`: this executable
/// with `mcp --set <root>`; none when the executable can't be found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub command: PathBuf,
    pub args: Vec<String>,
    /// The tools it has: [`TOOLS`], or [`PLAY_TOOLS`].
    pub tools: &'static [&'static str],
}

impl Server {
    /// The server for `root`, run by this executable.
    pub fn for_set(root: &Path) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        Some(Self::with_command(exe, root))
    }

    /// The server for a request in `root`: a set's, or with `play` the Play
    /// library's, over the collection in that folder of it ("": every collection).
    pub fn for_request(root: &Path, play: Option<&str>) -> Option<Self> {
        let server = Self::for_set(root)?;
        Some(match play {
            Some(collection) => server.over_collection(root, collection),
            None => server,
        })
    }

    /// This server over a collection of the Play library at `library`.
    pub fn over_collection(self, library: &Path, collection: &str) -> Self {
        // slash-ok: a real filesystem path the server opens, not shown.
        let mut args = vec![SUBCOMMAND.into(), "--play".into(), library.display().to_string()];
        if !collection.is_empty() {
            args.extend(["--collection".into(), collection.into()]);
        }
        Self { args, tools: &PLAY_TOOLS, ..self }
    }

    pub fn with_command(command: PathBuf, root: &Path) -> Self {
        // slash-ok: a real filesystem path the server opens, not shown.
        let set = root.display().to_string();
        Self { command, args: vec![SUBCOMMAND.into(), "--set".into(), set], tools: &TOOLS }
    }

    fn command_text(&self) -> String {
        // slash-ok: a real filesystem path the CLI runs, not shown.
        self.command.display().to_string()
    }
}

/// The `-c` overrides that give a Codex run our server, with only its
/// tools enabled. Values are TOML (a JSON string or array of strings is
/// valid TOML).
pub fn codex_args(server: &Server) -> Vec<String> {
    let key = |name: &str| format!("mcp_servers.{SERVER}.{name}");
    let pairs = [
        (key("command"), Value::from(server.command_text()).to_string()),
        (key("args"), Value::from(server.args.clone()).to_string()),
        (key("enabled"), "true".into()),
        (key("enabled_tools"), Value::from(server.tools.to_vec()).to_string()),
        (key("startup_timeout_sec"), "20".into()),
        (key("tool_timeout_sec"), "60".into()),
        // Read-only tools: no approval to ask for (`approval_policy` is "never").
        (key("default_tools_approval_mode"), "\"approve\"".into()),
    ];
    pairs.into_iter().flat_map(|(key, value)| ["-c".to_string(), format!("{key}={value}")]).collect()
}

/// Claude's `--mcp-config` JSON: only our server.
pub fn claude_mcp_config(server: &Server) -> String {
    json!({"mcpServers": {SERVER: {"type": "stdio", "command": server.command_text(), "args": server.args}}})
        .to_string()
}

/// Claude's names for `tools` of the server: `mcp__mtg_set__read_card`, ….
pub fn claude_tool_names(tools: &[&str]) -> Vec<String> {
    tools.iter().map(|tool| format!("mcp__{SERVER}__{tool}")).collect()
}

/// The flags that give a Claude run our server and allow only its tools
/// (`--tools ""` keeps the built-in ones off, `--strict-mcp-config` every
/// other server).
pub fn claude_args(server: &Server) -> Vec<String> {
    vec![
        "--mcp-config".into(),
        claude_mcp_config(server),
        "--allowedTools".into(),
        claude_tool_names(server.tools).join(","),
    ]
}

/// The phrase of [`super::prompt::SYSTEM_PROMPT`] that says the model has
/// no tools, replaced when it has ours.
const NO_TOOLS_PHRASE: &str = "You have no tools and cannot touch files;";

/// What the system prompt adds when the tools are on. AI prompt: agent-tools
pub const TOOLS_PROMPT: &str = "\n\nLookup tools: the app gives you read-only tools (the mtg_set MCP server). The request already carries the set's card list, the open card and the lore that matters; use the tools when you need more: read_card for a card's whole TOML, search_cards and search_lore to find cards or lore by name, text, type, color, rarity, mana value or keyword, read_lore for a whole page, set_facts for the set's counts, compare_sets for the set beside real Magic sets (curve, creatures, colors, removal; only those on this computer), scryfall_search for real Magic cards as precedent (templating, costs, rates), list_lints for every problem the app finds on the cards, counted by kind (never count them yourself), read_comments for a card's whole review thread, read_history for what changed, when, by whom and why (the request carries only the last changes), how_to for how the actions of a topic work. Before you answer with new or rewritten cards, you may check your draft TOML with lint_card and check_fit (does the text fit at a readable size) and fix what they find. What they give is for you: in your answer call cards and pages by name, never by file, id or key. Look up only what you need: a few calls, not every card. The tools never change the set: changes go only through your actions block, as above.";

/// The system prompt, with [`TOOLS_PROMPT`] when `tools`.
pub fn system_prompt(tools: bool) -> String {
    if !tools {
        return super::guide::whole();
    }
    let prompt = super::guide::shortened();
    let prompt = prompt.replacen(NO_TOOLS_PHRASE, "You cannot touch files except through your actions;", 1);
    format!("{prompt}{TOOLS_PROMPT}")
}

/// A chunk of the answer's stream that is a tool status, not text: it
/// starts with this character ([`status_chunk`]).
const STATUS_MARK: char = '\u{1}';

/// A stream chunk that sets the status line to `status`.
pub fn status_chunk(status: &str) -> String {
    format!("{STATUS_MARK}{status}")
}

/// The status in a stream chunk, when it is one.
pub fn status_of(chunk: &str) -> Option<&str> {
    chunk.strip_prefix(STATUS_MARK)
}

/// The tool calls a run has made so far, for the status line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calls {
    counts: BTreeMap<&'static str, usize>,
}

impl Calls {
    /// Counts a call of `tool` (a bare name, `mcp__mtg_set__read_card` or
    /// `mtg_set.read_card`); returns the new status, or none for a tool
    /// that isn't ours.
    pub fn take(&mut self, tool: &str) -> Option<String> {
        let name = every_tool().find(|name| {
            tool == *name || tool == format!("mcp__{SERVER}__{name}") || tool == format!("{SERVER}.{name}")
        })?;
        *self.counts.entry(name).or_default() += 1;
        Some(self.status())
    }

    /// "Looking up 3 cards, 1 lore page", most calls first.
    pub fn status(&self) -> String {
        let mut parts: Vec<(usize, &str)> = self.counts.iter().map(|(name, n)| (*n, *name)).collect();
        parts.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let parts: Vec<String> = parts.into_iter().map(|(n, name)| noun(name, n)).collect();
        match parts.is_empty() {
            true => String::new(),
            false => format!("Looking up {}", parts.join(", ")),
        }
    }
}

/// "3 cards", "1 Scryfall search".
fn noun(tool: &str, n: usize) -> String {
    let (one, many) = match tool {
        "read_card" => ("card", "cards"),
        "search_cards" => ("card search", "card searches"),
        "read_lore" => ("lore page", "lore pages"),
        "search_lore" => ("lore search", "lore searches"),
        "lint_card" => ("lint check", "lint checks"),
        "check_fit" => ("fit check", "fit checks"),
        "scryfall_search" => ("Scryfall search", "Scryfall searches"),
        "compare_sets" => ("comparison with other sets", "comparisons with other sets"),
        "list_lints" => ("look at the lints", "looks at the lints"),
        "read_history" => ("look at the history", "looks at the history"),
        "read_comments" => ("review", "reviews"),
        "read_decks" => ("read of the decks", "reads of the decks"),
        "draw_odds" => ("draw's odds", "draws' odds"),
        "sample_hands" => ("draw of sample hands", "draws of sample hands"),
        "suggest_swaps" => ("search for swaps", "searches for swaps"),
        "how_to" => ("instruction", "instructions"),
        _ => ("set facts", "set facts"),
    };
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
pub(crate) mod tests;
