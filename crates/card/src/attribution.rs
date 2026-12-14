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
    /// The model, if known.
    pub model: String,
    /// The reasoning effort, if one was set.
    pub reasoning: String,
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

    /// "Codex · gpt-5.2-codex", "Built-in helper", "OpenAI image ·
    /// gpt-image-1": News's and History's short form.
    pub fn ai(&self) -> String {
        match self.model.as_str() {
            "" => self.backend().to_string(),
            model => format!("{} · {model}", self.backend()),
        }
    }

    /// [`Self::ai`] with the reasoning: "Codex · gpt-5.2-codex, high".
    pub fn ai_full(&self) -> String {
        match self.reasoning.as_str() {
            "" => self.ai(),
            reasoning => format!("{}, {reasoning}", self.ai()),
        }
    }

    /// The tooltip's lines: who asked, the AI and what they asked.
    pub fn detail(&self) -> String {
        let mut lines = vec![];
        if !self.requested_by.is_empty() {
            lines.push(format!("Asked by {}", self.requested_by));
        }
        lines.push(format!("AI: {}", self.ai_full()));
        if !self.prompt.is_empty() {
            lines.push(format!("Asked: \u{201c}{}\u{201d}", self.prompt));
        }
        lines.join("\n")
    }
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
            .with_prompt("Make a white\n  flyer");
        assert_eq!(
            mark.message("Agent: created card/x.toml"),
            "Agent: created card/x.toml\n\nAgent: codex\nModel: gpt-5.2-codex\nReasoning: high\n\
             Requested-by: Fredrik Carlsson <1+fc@users.noreply.github.com>\nPrompt: Make a white flyer\n"
        );
        assert_eq!(AgentMark::parse(&mark.trailers().replace('\n', "\u{1d}")), Some(mark.clone()));
        assert_eq!(mark.ai(), "Codex · gpt-5.2-codex");
        assert_eq!(mark.ai_full(), "Codex · gpt-5.2-codex, high");
        assert_eq!(AgentMark::parse("Signed-off-by: x <y>"), None);
        assert_eq!(AgentMark::new("stub", "", "Bo").ai(), "Built-in helper");
        assert_eq!(AgentMark::new("OpenAI image", "gpt-image-1", "Bo").ai(), "OpenAI image · gpt-image-1");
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
