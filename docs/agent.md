# The agent

The panel in the right dock (`⌘R`, focus it with `⌘⇧A`) is a chat about
the open set. The agent can design new cards, rework the open card, write
flavor text, fill in art prompts across the set, and so on. Its changes
are written to real files in `cards/`, which open in tabs; each change
shows in the chat as a chip ("Created cards/ember_hound.toml") that opens
the card.

- `⏎` sends, `⇧⏎` starts a new line.
- While the agent answers, its text streams in with animated dots; **Stop**
  cancels it (the backend's process is killed).
- Each project keeps its own thread while the app runs (switching sets with
  `⌘O` and back brings it back). Threads aren't saved to disk.

## Backends

The header shows the backend in use. `agent::choose_backend` (in
`crates/app/src/agent/mod.rs`) picks it at startup:

| `MTG_AGENT` | Backend |
| --- | --- |
| unset | The Claude CLI if a `claude` executable is found, else the stub |
| `claude` | The Claude CLI (falls back to the stub, with a note on stderr, if there is none) |
| `stub` | The stub: no LLM, understands a few fixed phrasings ("help" lists them) |

### Claude CLI (`agent/claude_cli.rs`)

Uses the locally installed and signed-in [Claude Code](https://claude.com/claude-code)
CLI, so no API key is needed. `claude` is looked up on `PATH`, then in
`/opt/homebrew/bin`, `/usr/local/bin` and `~/.claude/local` (an app started
from Finder has a short `PATH`). For each message it runs, in the project
folder:

```
claude -p --output-format stream-json --verbose --include-partial-messages \
  --model sonnet --system-prompt <prompt::SYSTEM_PROMPT> --tools "" \
  --setting-sources "" --strict-mcp-config --disable-slash-commands \
  --no-session-persistence
```

with the user prompt on stdin. Every tool is off and no settings, hooks,
MCP servers or `CLAUDE.md` files are loaded: the CLI only produces text,
and the app makes the changes. The process runs on a thread of its own, so
the window never waits for it.

- `MTG_CLAUDE_MODEL` picks the model (default `sonnet`; `haiku` is cheaper
  and faster, `opus` stronger).
- `MTG_CLAUDE_BIN` points at another `claude` executable.

A message costs about one cent with Sonnet and takes 10–40 seconds.

## The protocol

Every LLM backend shares two modules, so they behave the same:

- `agent/prompt.rs` — what the model is told. `SYSTEM_PROMPT` explains the
  card TOML (a compact form of `docs/card-format.md`), design guidelines
  and the action protocol. `user_prompt` adds `set.toml`, one line per card
  (file, name, cost, type, rarity, number, P/T, rules, whether it has
  flavor text and an art prompt), the open card's full TOML, the last dozen
  messages of the thread, and the new message.
- `agent/actions.rs` — what the model's answer means. The answer is plain
  text, then optionally one fenced block:

  ````
  ```actions
  {"actions": [
    {"type": "create_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\n…"},
    {"type": "update_card", "filename": "shivan_dragon.toml", "toml": "<the whole card>"},
    {"type": "set_fields",  "filename": "serra_angel.toml", "fields": {"flavor_text": "…"}},
    {"type": "open",        "filename": "serra_angel.toml"}
  ]}
  ```
  ````

  `parse_reply` turns the block into `AgentAction`s, and checks each one
  first: file names must be plain names of existing files in `cards/` (an
  answer can't write anywhere else), and every card's TOML must parse with
  the `card` crate. An action that fails is reported in the chat as an error
  and nothing is written for it; the others still apply. New cards without
  `art` get placeholder art in `art/<name>.png`. `set_fields` edits keep
  unknown fields. While the answer streams, the panel shows only the text
  before the block (`visible_text`).

The workspace then carries the actions out (`Workspace::apply_agent_actions`):
new cards are written with `card::project::create_card` (a free file name
after the card's name), updates go through the open tab if there is one (so
autosave, undo and the watcher behave as for typing) or straight to the
file, and both open the card.

## Adding a backend

A backend implements `AgentBackend` (`agent/mod.rs`):

```rust
pub trait AgentBackend: Send + Sync + 'static {
    fn name(&self) -> &str;                       // shown in the panel's header
    fn greeting(&self) -> &str { … }              // the thread's first message
    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>>;
}

pub struct AgentRequest {
    pub context: AgentContext,                    // the set, its cards, the open card
    pub message: String,
    pub history: Vec<(Role, String)>,             // the thread so far, oldest first
    pub stream: Option<UnboundedSender<String>>,  // send text as it arrives (optional)
}
```

`reply` runs on a background thread. Dropping the future means the user
pressed Stop: release whatever is running (kill the process, abort the
request) in a `Drop` impl, as `claude_cli::KillOnDrop` does.

For example, an Anthropic API backend (`agent/anthropic_api.rs`) using
`ANTHROPIC_API_KEY`:

1. In `reply`, build the request from `prompt::SYSTEM_PROMPT` (as `system`)
   and `prompt::user_prompt(&context, &history, &message)` (as the user
   message), with a model such as `claude-sonnet-5-5` and `stream: true`.
2. POST it to `https://api.anthropic.com/v1/messages` (headers `x-api-key`,
   `anthropic-version: 2023-06-01`) with any HTTP client (`gpui`'s
   `http_client`, or `reqwest` with blocking I/O on a thread of its own),
   send each `content_block_delta` text to `request.stream`, and collect the
   whole answer.
3. Return `actions::parse_reply(&context, &answer)`.
4. In `choose_backend`, return it when `MTG_AGENT=api` (or when
   `ANTHROPIC_API_KEY` is set and there is no `claude`).

A backend may also answer without the text protocol (tool use, structured
output); it then builds the `AgentReply` itself, but should still validate
cards with `Card::from_toml` before returning `CreateCard` or `UpdateCard`.
