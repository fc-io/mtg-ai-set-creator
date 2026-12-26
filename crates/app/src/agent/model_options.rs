//! What a model offers besides its id: the reasoning efforts it takes
//! (the thinking level, [`super::models::EFFORTS`]) and the speeds it can
//! answer at ([`Speed`]), as each CLI says them. The Draft Simulator's
//! pickers use it (`draft_view/setup.rs`); the agent panel offers efforts
//! only, for now (`TODO.md`).
//!
//! - Codex: its model catalog (`codex debug models`, else its
//!   `models_cache.json`) lists each model's `supported_reasoning_levels`
//!   and `service_tiers`; a tier named "Fast" (id `priority` today) is
//!   Fast, one with the id `ultrafast` Ultrafast. A run asks for one with
//!   `-c service_tier="<id>"`; Codex leaves out a tier the model doesn't
//!   advertise.
//! - Claude: Claude Code's `--fast-mode on` (hidden from its `--help`;
//!   checked against [`CLAUDE_FAST_MODE_SINCE`]) for a model whose price
//!   list in Claude's own `~/.claude.json` (`additionalModelCostsCache`,
//!   what its model menu reads) has a fast price. Fast mode may bill as
//!   extra usage on a subscription. No Ultrafast.
//!
//! Anything the CLIs don't say is unknown, and unknown is not offered.

use serde_json::Value;

use super::models::{Available, Choice, EFFORTS, Engine};

/// How fast a model answers. Standard sends no flag at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Speed {
    #[default]
    Standard,
    Fast,
    Ultrafast,
}

impl Speed {
    pub const ALL: [Speed; 3] = [Speed::Standard, Speed::Fast, Speed::Ultrafast];

    /// As a draft's file keeps it.
    pub fn id(self) -> &'static str {
        match self {
            Speed::Standard => "standard",
            Speed::Fast => "fast",
            Speed::Ultrafast => "ultrafast",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|speed| speed.id().eq_ignore_ascii_case(id.trim()))
    }

    pub fn label(self) -> &'static str {
        match self {
            Speed::Standard => "Standard",
            Speed::Fast => "Fast",
            Speed::Ultrafast => "Ultrafast",
        }
    }
}

/// A faster tier a model advertises: which speed, the value its CLI takes
/// (Codex's tier id, Claude's `on`) and what the CLI says about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub speed: Speed,
    pub value: String,
    pub description: String,
}

/// One model's options, as its CLI says them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelOptions {
    /// The efforts of [`EFFORTS`] it takes, in that order; `None`: not
    /// said.
    pub efforts: Option<Vec<String>>,
    /// Its faster tiers; Standard is always there.
    pub tiers: Vec<Tier>,
}

/// Each listed model's options in Codex's model catalog, by slug.
pub fn codex_catalog_options(json: &str) -> Vec<(String, ModelOptions)> {
    let Ok(value) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let models = value.get("models").and_then(Value::as_array).or_else(|| value.as_array());
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    models
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let slug = model.get("slug").and_then(Value::as_str)?;
            let efforts = model.get("supported_reasoning_levels").and_then(Value::as_array).map(|levels| {
                let named: Vec<String> = levels.iter().map(|level| text(level, "effort").to_lowercase()).collect();
                EFFORTS.iter().filter(|effort| named.iter().any(|n| n == *effort)).map(|e| e.to_string()).collect()
            });
            let mut tiers: Vec<Tier> = Vec::new();
            for tier in model.get("service_tiers").and_then(Value::as_array).into_iter().flatten() {
                let (id, name) = (text(tier, "id"), text(tier, "name"));
                let speed = match (id.to_lowercase().as_str(), name.to_lowercase().as_str()) {
                    ("ultrafast", _) | (_, "ultrafast") => Speed::Ultrafast,
                    (_, "fast") => Speed::Fast,
                    _ => continue,
                };
                if !id.is_empty() && !tiers.iter().any(|known| known.speed == speed) {
                    tiers.push(Tier { speed, value: id, description: text(tier, "description") });
                }
            }
            tiers.sort_by_key(|tier| tier.speed as u8);
            Some((slug.to_owned(), ModelOptions { efforts, tiers }))
        })
        .collect()
}

/// The oldest Claude Code checked to take `--fast-mode <on|off>`.
pub const CLAUDE_FAST_MODE_SINCE: (u32, u32, u32) = (2, 1, 352);

/// `claude --version`'s version ("2.1.352 (Claude Code)").
pub fn claude_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.split_whitespace().next()?.split('.').map(|part| part.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// The models with a fast-mode price in Claude's `~/.claude.json`.
pub fn claude_fast_models(claude_json: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(claude_json) else { return Vec::new() };
    let Some(costs) = value.get("additionalModelCostsCache").and_then(Value::as_object) else { return Vec::new() };
    costs.iter().filter(|(_, cost)| cost.get("fast").is_some_and(Value::is_object)).map(|(id, _)| id.clone()).collect()
}

/// Claude's `~/.claude.json` (in `$CLAUDE_CONFIG_DIR` when set).
pub fn claude_json() -> Option<String> {
    let path = match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(dir) => std::path::PathBuf::from(dir).join(".claude.json"),
        None => dirs::home_dir()?.join(".claude.json"),
    };
    std::fs::read_to_string(path).ok()
}

/// Claude's fast mode, as a [`Tier`].
pub fn claude_fast_tier() -> Tier {
    Tier { speed: Speed::Fast, value: "on".into(), description: "Claude Code's fast mode".into() }
}

/// What a run of `choice` passes for its speed: Codex's tier id (from the
/// catalog's `options`, else the id Codex gives it today), Claude's
/// `--fast-mode on`; nothing for Standard or a speed the CLI lacks.
pub fn speed_args(choice: &Choice, options: Option<&ModelOptions>) -> Vec<String> {
    let listed = options.and_then(|options| options.tiers.iter().find(|tier| tier.speed == choice.speed));
    match (choice.engine, choice.speed) {
        (_, Speed::Standard) | (Engine::Stub, _) | (Engine::Claude, Speed::Ultrafast) => Vec::new(),
        (Engine::Codex, speed) => {
            let id = listed.map_or(if speed == Speed::Fast { "priority" } else { "ultrafast" }, |tier| &tier.value);
            vec!["-c".into(), format!("service_tier={}", Value::from(id))]
        }
        (Engine::Claude, Speed::Fast) => vec!["--fast-mode".into(), "on".into()],
    }
}

/// What the pickers offer for a choice, and why not more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// The thinking levels to pick besides Default; none: no picker.
    pub efforts: Vec<String>,
    /// Why there is no thinking picker.
    pub effort_note: Option<String>,
    /// The faster tiers to pick besides Standard; none: Standard only.
    pub tiers: Vec<Tier>,
    /// What the speeds are and why the others aren't offered.
    pub speed_note: String,
}

impl Offer {
    pub fn tier(&self, speed: Speed) -> Option<&Tier> {
        self.tiers.iter().find(|tier| tier.speed == speed)
    }
}

/// The note on Claude's fast mode: on a subscription it may be billed
/// apart from the plan.
pub const EXTRA_USAGE: &str = "may use extra usage credits";

/// What `available` lets a person pick for `choice` (its model as the
/// CLI takes it; for Codex `""` is its default, named by `available`).
pub fn offer(available: &Available, choice: &Choice) -> Offer {
    let model = match (choice.engine, choice.model.as_str()) {
        (Engine::Codex, "") => available.codex_default.clone().unwrap_or_default(),
        (_, model) => model.to_owned(),
    };
    let options = available.options(choice.engine, &model);
    let mut offer = Offer::default();
    match choice.engine {
        Engine::Stub => {
            offer.effort_note = Some("The built-in helper doesn't think.".into());
            offer.speed_note = "The built-in helper has one speed.".into();
            return offer;
        }
        Engine::Codex => {
            offer.efforts = options.and_then(|o| o.efforts.clone()).unwrap_or_else(all_efforts);
        }
        Engine::Claude if available.claude_effort => offer.efforts = all_efforts(),
        Engine::Claude => {
            offer.effort_note =
                Some("This Claude CLI doesn't take --effort. Update it to pick a thinking level.".into())
        }
    }
    if offer.efforts.is_empty() && offer.effort_note.is_none() {
        offer.effort_note = Some(format!("Codex's model catalog lists no thinking levels for {model}."));
    }
    let mut notes = Vec::new();
    match choice.engine {
        Engine::Codex if model.is_empty() => {
            notes.push("Your Codex config names no default model, so its speeds are unknown. Pick a model.".into())
        }
        Engine::Codex => match options {
            None => notes.push(format!("Codex's model catalog doesn't list {model}'s speeds.")),
            Some(options) => {
                offer.tiers = options.tiers.clone();
                for tier in &offer.tiers {
                    let what = if tier.description.is_empty() { "faster" } else { tier.description.as_str() };
                    notes.push(format!("{}: {what}.", tier.speed.label()));
                }
                for speed in [Speed::Fast, Speed::Ultrafast] {
                    if offer.tier(speed).is_none() {
                        notes.push(format!("{}: Codex's model catalog doesn't offer it for {model}.", speed.label()));
                    }
                }
            }
        },
        Engine::Claude => {
            match available.claude_version {
                Some(version) if version >= CLAUDE_FAST_MODE_SINCE => {
                    if available.claude_fast.contains(&model) {
                        offer.tiers.push(claude_fast_tier());
                        notes.push(format!("Fast: Claude Code's fast mode, {EXTRA_USAGE}."));
                    } else if !model.starts_with("claude-") {
                        notes.push(format!(
                            "Fast: unknown for the alias {model}. Pick a full model id, such as claude-opus-5-5."
                        ));
                    } else {
                        notes.push(format!("Fast: Claude reports no fast mode for {model}."));
                    }
                }
                Some((a, b, c)) => {
                    let (x, y, z) = CLAUDE_FAST_MODE_SINCE;
                    notes.push(format!("Fast: needs Claude Code {x}.{y}.{z} or later (this is {a}.{b}.{c})."));
                }
                None => notes.push("Fast: the Claude CLI's version is unknown.".into()),
            }
            notes.push("Ultrafast: Claude has none.".into());
        }
        Engine::Stub => (),
    }
    offer.speed_note = notes.join("\n");
    offer
}

fn all_efforts() -> Vec<String> {
    EFFORTS.iter().map(|effort| effort.to_string()).collect()
}

#[cfg(test)]
#[path = "model_options_tests.rs"]
mod tests;
