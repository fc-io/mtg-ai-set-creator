//! Who asked for an agent change and which AI made it, kept in the commit
//! itself as git trailers under the history message, so it travels with
//! a shared set's history to GitHub and every collaborator's News:
//!
//! ```text
//! Agent: created card/x.toml
//!
//! Agent: codex
//! Model: gpt-5.2-codex
//! Reasoning: high
//! Tool: codex-cli 0.177.3
//! Requested-by: Fredrik Carlsson <1+fc@users.noreply.github.com>
//! Prompt: Make a white flyer for the common slot
//! ```
//!
//! The commit's author is the person, as for their own edits (a shared
//! set's GitHub account, else the app's own name), so "You" stays you.
//! Older agent commits carry the author name "Agent" and no trailers
//! ([`crate::history::AGENT_NAME`]).

/// The `git log` format of a commit's trailers, one `Key: value` each,
/// separated by `\x1d`.
pub const TRAILERS_FORMAT: &str = "%(trailers:only,unfold,separator=%x1d)";

/// The most characters of the request a commit keeps ([`prompt`]).
pub const PROMPT_CHARS: usize = 200;

/// An agent change's trailers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AgentMark {
    /// `codex`, `claude`, `stub` (the built-in helper), or an image
    /// backend as it names itself ("Codex image", "OpenAI image").
    pub agent: String,
    /// The model as the backend reported it (`claude-opus-5-5`, not the
    /// alias `opus`), else as asked for.
    pub model: String,
    /// The reasoning effort (thinking level) it ran with; "default" when
    /// a CLI was given none.
    pub reasoning: String,
    /// The program and its version: "Claude Code 2.1.311", "codex-cli
    /// 0.177.3".
    pub tool: String,
    /// The person who asked: "Name <email>", or a name.
    pub requested_by: String,
    /// The start of what they asked ([`prompt`]); empty for art.
    pub prompt: String,
}

impl AgentMark {
    pub fn new(agent: &str, model: &str, requested_by: &str) -> Self {
        Self { agent: one_line(agent), model: one_line(model), requested_by: one_line(requested_by), ..Self::default() }
    }

    pub fn with_reasoning(mut self, reasoning: &str) -> Self {
        self.reasoning = one_line(reasoning);
        self
    }

    pub fn with_tool(mut self, tool: &str) -> Self {
        self.tool = one_line(tool);
        self
    }

    pub fn with_prompt(mut self, request: &str) -> Self {
        self.prompt = prompt(request);
        self
    }

    /// The trailer block, one line each, empty ones left out.
    pub fn trailers(&self) -> String {
        let agent = if self.agent.is_empty() { "agent" } else { self.agent.as_str() };
        [
            ("Agent", agent),
            ("Model", &self.model),
            ("Reasoning", &self.reasoning),
            ("Tool", &self.tool),
            ("Requested-by", &self.requested_by),
            ("Prompt", &self.prompt),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n")
    }

    /// The commit message: `summary`, then the trailers.
    pub fn message(&self, summary: &str) -> String {
        format!("{}\n\n{}\n", summary.trim_end(), self.trailers())
    }

    /// The mark in a commit's trailers ([`TRAILERS_FORMAT`], or one a
    /// line); `None` without an `Agent` trailer.
    pub fn parse(trailers: &str) -> Option<AgentMark> {
        let mut mark = AgentMark::default();
        let mut agent = false;
        for line in trailers.split(['\u{1d}', '\n']) {
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim().to_string();
            match key.trim().to_ascii_lowercase().as_str() {
                "agent" => {
                    agent = true;
                    mark.agent = value;
                }
                "model" => mark.model = value,
                "reasoning" => mark.reasoning = value,
                "tool" => mark.tool = value,
                "requested-by" => mark.requested_by = value,
                "prompt" => mark.prompt = value,
                _ => {}
            }
        }
        agent.then_some(mark)
    }

    /// The backend as people say it: "Codex", "Claude", "Built-in
    /// helper", else as recorded.
    pub fn backend(&self) -> &str {
        match self.agent.to_ascii_lowercase().as_str() {
            "codex" => "Codex",
            "claude" => "Claude",
            "stub" | "helper" => "Built-in helper",
            "" | "agent" => "Agent",
            _ => &self.agent,
        }
    }

    /// The model as people say it: Claude's ids by name and version
    /// (`claude-opus-4-5-20251101` → "Claude Opus 4.5"), else "Codex
    /// gpt-5.2-codex", "OpenAI image gpt-image-1", or the backend alone.
    pub fn model_name(&self) -> String {
        if let Some(name) = claude_name(&self.model) {
            return name;
        }
        match self.model.as_str() {
            "" => self.backend().to_string(),
            model => format!("{} {model}", self.backend()),
        }
    }

    /// News's and History's short form: the model, then the thinking
    /// level, "Claude Opus 4.5 · thinking high", "Codex gpt-5.2-codex ·
    /// high", "Built-in helper".
    pub fn ai(&self) -> String {
        match (self.reasoning.as_str(), self.agent.eq_ignore_ascii_case("claude")) {
            ("", _) => self.model_name(),
            (reasoning, true) => format!("{} · thinking {reasoning}", self.model_name()),
            (reasoning, false) => format!("{} · {reasoning}", self.model_name()),
        }
    }

    /// The tooltip's lines: who asked, the model's full id, the thinking
    /// level, the tool's version and what they asked.
    pub fn detail(&self) -> String {
        let mut lines = vec![];
        if !self.requested_by.is_empty() {
            lines.push(format!("Asked by {}", self.requested_by));
        }
        lines.push(match self.model.as_str() {
            "" => format!("AI: {}", self.backend()),
            model => format!("AI: {} · {model}", self.backend()),
        });
        if !self.reasoning.is_empty() {
            lines.push(format!("Thinking: {}", self.reasoning));
        }
        if !self.tool.is_empty() {
            lines.push(format!("Tool: {}", self.tool));
        }
        if !self.prompt.is_empty() {
            lines.push(format!("Asked: \u{201c}{}\u{201d}", self.prompt));
        }
        lines.join("\n")
    }
}

/// "Claude Opus 4.5" for `claude-opus-4-5` or `claude-opus-4-5-20251101`,
/// "Claude Sonnet 4" for `claude-sonnet-4-20250514`; `None` for anything
/// that isn't a Claude model id (an alias such as `opus`).
fn claude_name(id: &str) -> Option<String> {
    let rest = id.strip_prefix("claude-")?;
    let mut family = None;
    let mut version = Vec::new();
    for part in rest.split('-') {
        match part.parse::<u32>() {
            // A date (20251101) ends it.
            Ok(_) if part.len() >= 6 => break,
            Ok(_) => version.push(part),
            Err(_) if family.is_none() && version.is_empty() => family = Some(part),
            // `claude-3-5-sonnet`: the family after the version.
            Err(_) if family.is_none() => family = Some(part),
            Err(_) => break,
        }
    }
    let family = family?;
    let mut name = format!("Claude {}{}", family[..1].to_uppercase(), &family[1..]);
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    Some(name)
}

/// `value` on one line, whitespace collapsed: a trailer can't hold more.
fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a commit keeps of a request: one line, the first
/// [`PROMPT_CHARS`] characters (then "…"), with anything that looks like a
/// key or token ("sk-…", "ghp_…", a long run of letters and digits)
/// replaced by "[redacted]".
pub fn prompt(request: &str) -> String {
    let words: Vec<String> =
        request.split_whitespace().map(|word| if secret(word) { "[redacted]".into() } else { word.into() }).collect();
    let line = words.join(" ");
    match line.char_indices().nth(PROMPT_CHARS) {
        Some((at, _)) => format!("{}\u{2026}", line[..at].trim_end()),
        None => line,
    }
}

/// Whether `word` looks like a key, token or password rather than prose.
fn secret(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    const PREFIXES: [&str; 8] = ["sk-", "sk_", "ghp_", "gho_", "ghs_", "github_pat_", "xox", "AKIA"];
    if PREFIXES.iter().any(|prefix| word.starts_with(prefix)) && word.len() >= 16 {
        return true;
    }
    let token = word.chars().all(|c| c.is_ascii_alphanumeric() || "-_+/=".contains(c));
    let digits = word.chars().any(|c| c.is_ascii_digit());
    let letters = word.chars().any(|c| c.is_ascii_alphabetic());
    token && digits && letters && word.len() >= 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_its_trailers() {
        let mark = AgentMark::new("codex", "gpt-5.2-codex", "Fredrik Carlsson <1+fc@users.noreply.github.com>")
            .with_reasoning("high")
            .with_tool("codex-cli 0.177.3")
            .with_prompt("Make a white\n  flyer");
        assert_eq!(
            mark.message("Agent: created card/x.toml"),
            "Agent: created card/x.toml\n\nAgent: codex\nModel: gpt-5.2-codex\nReasoning: high\n\
             Tool: codex-cli 0.177.3\nRequested-by: Fredrik Carlsson <1+fc@users.noreply.github.com>\n\
             Prompt: Make a white flyer\n"
        );
        assert_eq!(AgentMark::parse(&mark.trailers().replace('\n', "\u{1d}")), Some(mark.clone()));
        assert_eq!(mark.ai(), "Codex gpt-5.2-codex · high");
        assert_eq!(AgentMark::parse("Signed-off-by: x <y>"), None);
        assert_eq!(AgentMark::new("stub", "", "Bo").ai(), "Built-in helper");
        assert_eq!(AgentMark::new("OpenAI image", "gpt-image-1", "Bo").ai(), "OpenAI image gpt-image-1");
        let claude = AgentMark::new("claude", "claude-opus-4-5-20251101", "Bo")
            .with_reasoning("high")
            .with_tool("Claude Code 2.1.311");
        assert_eq!(claude.ai(), "Claude Opus 4.5 · thinking high");
        assert_eq!(
            claude.detail(),
            "Asked by Bo\nAI: Claude · claude-opus-4-5-20251101\nThinking: high\nTool: Claude Code 2.1.311"
        );
        assert_eq!(
            AgentMark::new("claude", "opus", "Bo").with_reasoning("default").ai(),
            "Claude opus · thinking default"
        );
    }

    #[test]
    fn names_claude_models_by_family_and_version() {
        assert_eq!(claude_name("claude-opus-5-5").as_deref(), Some("Claude Opus 5.5"));
        assert_eq!(claude_name("claude-sonnet-4-20250514").as_deref(), Some("Claude Sonnet 4"));
        assert_eq!(claude_name("claude-3-5-haiku-20241022").as_deref(), Some("Claude Haiku 3.5"));
        assert_eq!(claude_name("claude-fable-5-1").as_deref(), Some("Claude Fable 5.1"));
        assert_eq!(claude_name("opus"), None);
        assert_eq!(claude_name("gpt-5.2"), None);
    }

    #[test]
    fn keeps_the_start_of_the_request_without_secrets() {
        assert_eq!(prompt("use key sk-abcdefghijklmnopqrstuvwxyz123456 please"), "use key [redacted] please");
        assert_eq!(prompt("token: ghp_ABCDEFGHIJKLMNOPqrstuvwxyz0123"), "token: [redacted]");
        assert_eq!(prompt("Serra Angel, 4/4 flyer for {3}{W}{W}"), "Serra Angel, 4/4 flyer for {3}{W}{W}");
        let long = "word ".repeat(100);
        let kept = prompt(&long);
        assert_eq!(kept.chars().count(), PROMPT_CHARS);
        assert!(kept.ends_with('\u{2026}'));
    }
}
