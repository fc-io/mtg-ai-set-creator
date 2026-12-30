//! Every setting: where it goes in `settings.toml`, its environment
//! variable, its default, and how the Settings tab shows it.

/// A group in the Settings tab and a table in `settings.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Agent,
    Art,
    Rendering,
    Recent,
    GitHub,
    Sample,
    Updates,
    Advanced,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Appearance,
        Section::Agent,
        Section::Art,
        Section::Rendering,
        Section::Recent,
        Section::GitHub,
        Section::Sample,
        Section::Updates,
        Section::Advanced,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Agent => "Agent",
            Section::Art => "Art",
            Section::Rendering => "Rendering",
            Section::Recent => "Recent Sets",
            Section::GitHub => "GitHub",
            Section::Sample => "Sample Set",
            Section::Updates => "Updates",
            Section::Advanced => "Advanced",
        }
    }

    pub fn table(self) -> &'static str {
        match self {
            Section::Appearance => "ui",
            Section::Agent => "agent",
            Section::Art => "art",
            Section::Rendering => "rendering",
            Section::Recent => "recent",
            Section::GitHub => "github",
            Section::Sample => "sample",
            Section::Updates => "updates",
            Section::Advanced => "advanced",
        }
    }
}

/// One of a dropdown's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
}

const fn choice(value: &'static str, label: &'static str) -> Choice {
    Choice { value, label }
}

/// How a value is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Choice(&'static [Choice]),
    Text,
    /// An agent backend's model: a list to pick from, or any id
    /// ([`crate::agent::models`]).
    Model(crate::agent::models::Engine),
    /// The agent's reasoning effort: "Default" (the CLI's, shown as the
    /// value it is) or one of [`crate::agent::models::EFFORTS`].
    Effort,
    /// An executable's path.
    Path,
    Bool,
    Number {
        min: u32,
        max: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Zoom,
    CardNames,
    AgentBackend,
    CodexModel,
    ClaudeModel,
    ReasoningEffort,
    CheckChanges,
    ReviewAnswers,
    AskLargeFilters,
    AgentTools,
    AgentExamples,
    ArtBackend,
    SymbolModel,
    ArtParallel,
    OpenAiImageModel,
    ArtQuality,
    FalModel,
    CodexArtModel,
    MfluxModel,
    MfluxSteps,
    RenderLog,
    LayoutOverlay,
    ReopenLast,
    RecentMax,
    GitHubClientId,
    AutoSync,
    SyncDelay,
    SampleRepo,
    UpdateChannel,
    AutoUpdate,
    UpdateRepo,
    CheckUpdates,
    OfferInstaller,
    CodexBin,
    ClaudeBin,
    MfluxBin,
}

const AGENTS: &[Choice] = &[
    choice("auto", "Automatic (Codex, then Claude, then stub)"),
    choice("codex", "Codex CLI"),
    choice("claude", "Claude CLI"),
    choice("stub", "Stub (offline, canned answers)"),
];

const ARTISTS: &[Choice] = &[
    choice("auto", "Automatic (Codex, OpenAI, fal.ai, mflux, placeholder)"),
    choice("codex", "Codex (ChatGPT sign-in)"),
    choice("openai", "OpenAI Images API"),
    choice("fal", "fal.ai Flux"),
    choice("mflux", "mflux (local)"),
    choice("placeholder", "Placeholder gradients"),
];

const UPDATE_CHANNELS: &[Choice] = &[choice("stable", "Stable"), choice("beta", "Beta (pre-releases too)")];

/// Settings ▸ Appearance ▸ Card names ([`crate::card_names`]).
const CARD_NAMES: &[Choice] = &[choice("set", "The set's language"), choice("english", "English")];

const QUALITIES: &[Choice] = &[
    choice("low", "Low"),
    choice("medium", "Medium"),
    choice("high", "High"),
    choice("xhigh", "Very high"),
    choice("max", "Max"),
];

/// The OpenAI Images API's model, unless the settings name another.
const IMAGE_MODEL: &str = "gpt-image-2.6-sunburst";
const FAST_IMAGE_MODEL: &str = "gpt-image-2.6-flare";
pub(crate) const IMAGE_MODELS: [&str; 2] = [IMAGE_MODEL, FAST_IMAGE_MODEL];

/// The image models OpenAI has shut down (its deprecations page, December
/// 2026), each with what a settings file naming it means now
/// ([`super::migrate_image_model`]). Only those the page lists as shut
/// down, not merely deprecated: `gpt-image-2` works until February 2027.
const SHUT_DOWN_IMAGE_MODELS: [(&str, &str); 5] = [
    ("gpt-image-1", IMAGE_MODEL),
    ("gpt-image-1-mini", FAST_IMAGE_MODEL),
    ("gpt-image-1.5", IMAGE_MODEL),
    ("gpt-image-1.5-2025-12-16", IMAGE_MODEL),
    ("chatgpt-image-latest", IMAGE_MODEL),
];

/// What replaces the OpenAI image model `name`, if it is shut down.
pub(super) fn image_model_after(name: &str) -> Option<&'static str> {
    SHUT_DOWN_IMAGE_MODELS.iter().find(|(old, _)| *old == name.trim()).map(|(_, new)| *new)
}

impl Key {
    pub const ALL: [Key; 36] = [
        Key::Zoom,
        Key::CardNames,
        Key::AgentBackend,
        Key::CodexModel,
        Key::ClaudeModel,
        Key::ReasoningEffort,
        Key::CheckChanges,
        Key::ReviewAnswers,
        Key::AskLargeFilters,
        Key::AgentTools,
        Key::AgentExamples,
        Key::ArtBackend,
        Key::ArtParallel,
        Key::OpenAiImageModel,
        Key::ArtQuality,
        Key::FalModel,
        Key::CodexArtModel,
        Key::SymbolModel,
        Key::MfluxModel,
        Key::MfluxSteps,
        Key::RenderLog,
        Key::LayoutOverlay,
        Key::ReopenLast,
        Key::RecentMax,
        Key::GitHubClientId,
        Key::AutoSync,
        Key::SyncDelay,
        Key::SampleRepo,
        Key::UpdateChannel,
        Key::AutoUpdate,
        Key::UpdateRepo,
        Key::CheckUpdates,
        Key::OfferInstaller,
        Key::CodexBin,
        Key::ClaudeBin,
        Key::MfluxBin,
    ];

    pub fn section(self) -> Section {
        use Key::*;
        match self {
            Zoom | CardNames => Section::Appearance,
            AgentBackend | CodexModel | ClaudeModel | ReasoningEffort | CheckChanges | ReviewAnswers
            | AskLargeFilters | AgentTools | AgentExamples => Section::Agent,
            ArtBackend | ArtParallel | OpenAiImageModel | ArtQuality | FalModel | CodexArtModel | SymbolModel
            | MfluxModel | MfluxSteps => Section::Art,
            RenderLog | LayoutOverlay => Section::Rendering,
            ReopenLast | RecentMax => Section::Recent,
            GitHubClientId | AutoSync | SyncDelay => Section::GitHub,
            SampleRepo => Section::Sample,
            UpdateChannel | AutoUpdate | UpdateRepo | CheckUpdates | OfferInstaller => Section::Updates,
            CodexBin | ClaudeBin | MfluxBin => Section::Advanced,
        }
    }

    /// The name in its table.
    pub fn name(self) -> &'static str {
        use Key::*;
        match self {
            Zoom => "zoom",
            CardNames => "card_names",
            AgentBackend | ArtBackend => "backend",
            CodexModel => "codex_model",
            ClaudeModel => "claude_model",
            ReasoningEffort => "reasoning_effort",
            CheckChanges => "check_changes",
            ReviewAnswers => "review_answers",
            AskLargeFilters => "ask_large_filters",
            AgentTools => "tools",
            AgentExamples => "real_card_examples",
            ArtParallel => "parallel",
            SymbolModel => "symbol_model",
            OpenAiImageModel => "openai_model",
            ArtQuality => "openai_quality",
            FalModel => "fal_model",
            CodexArtModel => "codex_model",
            MfluxModel => "mflux_model",
            MfluxSteps => "mflux_steps",
            RenderLog => "render_log",
            LayoutOverlay => "layout_overlay",
            ReopenLast => "reopen_last",
            RecentMax => "max",
            GitHubClientId => "client_id",
            AutoSync => "auto_sync",
            SyncDelay => "sync_delay",
            SampleRepo => "repo",
            UpdateChannel => "channel",
            AutoUpdate => "auto_install",
            UpdateRepo => "repo",
            CheckUpdates => "check",
            OfferInstaller => "offer_installer",
            CodexBin => "codex_bin",
            ClaudeBin => "claude_bin",
            MfluxBin => "mflux_bin",
        }
    }

    /// `(table, name)` in `settings.toml`.
    pub fn path(self) -> (&'static str, &'static str) {
        (self.section().table(), self.name())
    }

    /// The environment variable that overrides it.
    pub fn env(self) -> &'static str {
        use Key::*;
        match self {
            Zoom => "MTG_ZOOM",
            CardNames => "MTG_CARD_NAMES",
            AgentBackend => "MTG_AGENT",
            CodexModel => "MTG_CODEX_MODEL",
            ClaudeModel => "MTG_CLAUDE_MODEL",
            ReasoningEffort => "MTG_REASONING_EFFORT",
            CheckChanges => "MTG_CHECK_CHANGES",
            ReviewAnswers => "MTG_REVIEW_ANSWERS",
            AskLargeFilters => "MTG_ASK_LARGE_FILTERS",
            AgentTools => "MTG_AGENT_TOOLS",
            AgentExamples => "MTG_AGENT_EXAMPLES",
            ArtBackend => "MTG_ART",
            SymbolModel => "MTG_SYMBOL_MODEL",
            ArtParallel => "MTG_ART_PARALLEL",
            OpenAiImageModel => "MTG_OPENAI_IMAGE_MODEL",
            ArtQuality => "MTG_ART_QUALITY",
            FalModel => "MTG_FAL_MODEL",
            CodexArtModel => "MTG_CODEX_ART_MODEL",
            MfluxModel => "MTG_MFLUX_MODEL",
            MfluxSteps => "MTG_MFLUX_STEPS",
            RenderLog => "MTG_RENDER_LOG",
            LayoutOverlay => "MTG_DEBUG_OVERLAY",
            ReopenLast => "MTG_REOPEN_LAST",
            RecentMax => "MTG_RECENT_MAX",
            GitHubClientId => "MTG_GITHUB_CLIENT_ID",
            AutoSync => "MTG_AUTO_SYNC",
            SyncDelay => "MTG_SYNC_DELAY",
            SampleRepo => "MTG_SAMPLE_REPO",
            UpdateChannel => "MTG_UPDATE_CHANNEL",
            AutoUpdate => "MTG_AUTO_UPDATE",
            UpdateRepo => "MTG_UPDATE_REPO",
            CheckUpdates => "MTG_CHECK_UPDATES",
            OfferInstaller => "MTG_OFFER_INSTALLER",
            CodexBin => "MTG_CODEX_BIN",
            ClaudeBin => "MTG_CLAUDE_BIN",
            MfluxBin => "MTG_MFLUX_BIN",
        }
    }

    /// The value when neither the environment nor the file sets one
    /// (empty: left to the tool, or looked for).
    pub fn default(self) -> &'static str {
        use Key::*;
        match self {
            Zoom => "100",
            CardNames => crate::card_names::SET_LANGUAGE,
            AgentBackend | ArtBackend => "auto",
            CodexModel | CodexArtModel | SymbolModel | ReasoningEffort => "",
            ClaudeModel => "sonnet",
            ArtParallel => "2",
            OpenAiImageModel => IMAGE_MODEL,
            ArtQuality => "medium",
            FalModel => "fal-ai/flux/dev",
            MfluxModel => "schnell",
            MfluxSteps => "4",
            RenderLog | LayoutOverlay | ReviewAnswers => "false",
            ReopenLast | CheckChanges | AskLargeFilters | AgentTools | AgentExamples => "true",
            RecentMax => "20",
            // The OAuth App's client ID: `MTG_GITHUB_CLIENT_ID` at build time
            // (a fork's own app), else the project's.
            GitHubClientId => option_env!("MTG_GITHUB_CLIENT_ID").unwrap_or(sync::github::CLIENT_ID),
            AutoSync => "true",
            SyncDelay => "2",
            SampleRepo => sync::sample::DEFAULT_REPO,
            // A beta build starts on the beta channel.
            UpdateChannel => crate::updates::default_channel(),
            AutoUpdate => "true",
            UpdateRepo => crate::updates::DEFAULT_REPO,
            CheckUpdates | OfferInstaller => "true",
            CodexBin | ClaudeBin | MfluxBin => "",
        }
    }

    pub fn kind(self) -> Kind {
        use Key::*;
        match self {
            AgentBackend => Kind::Choice(AGENTS),
            ArtBackend => Kind::Choice(ARTISTS),
            ArtQuality => Kind::Choice(QUALITIES),
            UpdateChannel => Kind::Choice(UPDATE_CHANNELS),
            CardNames => Kind::Choice(CARD_NAMES),
            Zoom => Kind::Number { min: crate::zoom::MIN, max: crate::zoom::MAX },
            ArtParallel => Kind::Number { min: 1, max: 8 },
            MfluxSteps => Kind::Number { min: 1, max: 50 },
            RecentMax => Kind::Number { min: 1, max: 100 },
            SyncDelay => Kind::Number { min: 1, max: 60 },
            RenderLog | LayoutOverlay | ReopenLast | AutoSync | AutoUpdate | CheckUpdates | OfferInstaller
            | CheckChanges | ReviewAnswers | AskLargeFilters | AgentTools | AgentExamples => Kind::Bool,
            CodexBin | ClaudeBin | MfluxBin => Kind::Path,
            CodexModel => Kind::Model(crate::agent::models::Engine::Codex),
            ClaudeModel => Kind::Model(crate::agent::models::Engine::Claude),
            ReasoningEffort => Kind::Effort,
            OpenAiImageModel | FalModel | CodexArtModel | SymbolModel | MfluxModel | GitHubClientId | SampleRepo
            | UpdateRepo => Kind::Text,
        }
    }

    pub fn label(self) -> &'static str {
        use Key::*;
        match self {
            Zoom => "Zoom (%)",
            CardNames => "Card names",
            AgentBackend => "Backend",
            CodexModel => "Codex model",
            ClaudeModel => "Claude model",
            ReasoningEffort => "Reasoning effort",
            CheckChanges => "Check and fix the agent's changes",
            ReviewAnswers => "Review answers before writing them",
            AskLargeFilters => "Ask before large card searches",
            AgentTools => "Let the agent look things up",
            AgentExamples => "Show the agent real cards as examples",
            ArtBackend => "Backend",
            ArtParallel => "Images at once",
            OpenAiImageModel => "OpenAI model",
            ArtQuality => "OpenAI quality",
            FalModel => "fal.ai model",
            CodexArtModel => "Codex model",
            SymbolModel => "Set symbol model",
            MfluxModel => "mflux model",
            MfluxSteps => "mflux steps",
            RenderLog => "Render log",
            LayoutOverlay => "Layout overlay at launch",
            ReopenLast => "Reopen the last set",
            RecentMax => "Sets remembered",
            GitHubClientId => "OAuth App client ID",
            AutoSync => "Sync automatically",
            SyncDelay => "Minutes after the last edit",
            SampleRepo => "Repository",
            UpdateChannel => "Channel",
            AutoUpdate => "Install updates automatically",
            UpdateRepo => "Releases from",
            CheckUpdates => "Check for updates",
            OfferInstaller => "Offer the installer",
            CodexBin => "codex executable",
            ClaudeBin => "claude executable",
            MfluxBin => "mflux-generate executable",
        }
    }

    pub fn help(self) -> String {
        use Key::*;
        let text = match self {
            Zoom => {
                return format!(
                    "Every tab's text, cards and spacing; {}, {} and {} change it (50–300%).",
                    crate::keys::label("secondary-+"),
                    crate::keys::label("secondary--"),
                    crate::keys::label("secondary-0")
                );
            }
            CardNames => {
                "For a set in another language: card tabs, Issues, overviews and pickers name the cards as \
                 they are drawn, or in English. File names stay; View ▸ Show Card Names in English switches."
            }
            AgentBackend => "Who answers in the agent panel. Automatic picks the first one installed.",
            CodexModel => "Default: Codex's own (from ~/.codex/config.toml). Custom… takes any model id.",
            ClaudeModel => "An alias (each the latest of its family) or a full model id; Custom… takes any.",
            ReasoningEffort => {
                "How long the agent thinks: lower answers sooner. Default: Codex's model_reasoning_effort \
                 (else xhigh), Claude's own."
            }
            CheckChanges => {
                "After each answer, check the files it wrote (lints, art prompts, text that doesn't fit) and ask \
                 the agent once to fix what it got wrong."
            }
            ReviewAnswers => {
                "Before an answer's changes are written, ask the agent once to check it against the request, the \
                 set and its checks, and correct it. Each answer takes longer and uses more tokens."
            }
            AskLargeFilters => {
                "Ask before sending five or more messages to AI for one card search. Choosing “Always Allow” \
                 turns this off."
            }
            AgentTools => {
                "Give the agent read-only tools: it can read cards and lore, search the set and real cards on \
                 Scryfall, and check its drafts' lints and text fit. Its changes still go through the chat."
            }
            AgentExamples => {
                "When asked to design or rework cards, look up a few real Magic cards of the same colors, type, \
                 rarity and cost on Scryfall and give them to the agent as examples. Needs the internet; without \
                 it, requests go without them."
            }
            ArtBackend => {
                "Who draws “Generate art”. Automatic uses Codex when it is signed in to ChatGPT, else the first that can run."
            }
            ArtParallel => "How many images draw at once: a batch’s cards, and Codex runs for several images.",
            OpenAiImageModel => {
                "gpt-image-2.6-sunburst (fine detail), or gpt-image-2.6-flare (faster, at the same price)."
            }
            ArtQuality => {
                "The OpenAI Images API's quality: cost against detail. Very high and Max need a 2.5 or 2.6 model."
            }
            FalModel => "fal-ai/flux/dev, or fal-ai/flux/schnell (cheaper, faster).",
            CodexArtModel => "The model that calls Codex's image tool. Empty: Codex's default.",
            SymbolModel => {
                "Choose in Set symbol overview, or enter provider:model (codex, openai, fal or mflux). Empty: use the art default."
            }
            MfluxModel => "schnell (fast) or dev.",
            MfluxSteps => "More steps: slower, more detail.",
            RenderLog => "Log every card image made, with times, on stderr.",
            LayoutOverlay => {
                return format!(
                    "Start with the layout overlay on ({} toggles it).",
                    crate::keys::label("alt-secondary-shift-l")
                );
            }
            ReopenLast => "Open the set used last when started without a folder; else the sample set.",
            RecentMax => "How many sets the switcher and File ▸ Open Recent remember.",
            GitHubClientId => {
                "The GitHub OAuth App “Sign in with GitHub” uses (Device Flow on). Empty: paste a token instead."
            }
            AutoSync => "Sync shared sets on opening and closing, a while after edits stop, and every few minutes.",
            SyncDelay => "How long after the last edit a shared set syncs by itself.",
            SampleRepo => {
                "The GitHub repository (owner/name) whose sample-set-v… releases File ▸ Open Sample Set downloads."
            }
            UpdateChannel => "Stable: releases only. Beta: pre-releases as well, whichever is newer.",
            AutoUpdate => {
                "Download updates in the background and install them when the app quits. Off: the status bar \
                 says when one is out."
            }
            UpdateRepo => "The GitHub repository whose releases the updates come from.",
            CheckUpdates => {
                "Look for a new version at launch and every 6 hours. Off: only Help ▸ Check for Updates… looks."
            }
            OfferInstaller => {
                "In a copy that doesn't update itself (the .zip, .dmg or .tar.gz): offer once a launch to install \
                 the one that does. “Don't Ask Again” turns it off."
            }
            CodexBin => "Empty: looked for on PATH and in the usual places.",
            ClaudeBin => "Empty: looked for on PATH and in the usual places.",
            MfluxBin => "Empty: looked for on PATH and in the usual places.",
        };
        text.to_string()
    }

    /// Whether changing it changes which agent or art backend runs.
    pub fn affects_agent(self) -> bool {
        matches!(
            self,
            Key::AgentBackend
                | Key::CodexModel
                | Key::ClaudeModel
                | Key::ReasoningEffort
                | Key::CodexBin
                | Key::ClaudeBin
        )
    }

    pub fn affects_art(self) -> bool {
        (self.section() == Section::Art && self != Key::SymbolModel) || matches!(self, Key::CodexBin | Key::MfluxBin)
    }

    /// `value` as it is written in the file: a switch as a boolean, a
    /// number as an integer, anything else as a string.
    pub(super) fn toml_value(self, value: &str) -> anyhow::Result<toml_edit::Value> {
        Ok(match self.kind() {
            Kind::Bool => super::parse_bool(value).into(),
            Kind::Number { min, max } => {
                let n: u32 = value.trim().parse().map_err(|_| anyhow::anyhow!("{value} isn't a number"))?;
                i64::from(n.clamp(min, max)).into()
            }
            Kind::Choice(choices) => {
                let value = value.trim();
                if !choices.iter().any(|choice| choice.value == value) {
                    anyhow::bail!("{value} isn't one of the choices");
                }
                value.into()
            }
            Kind::Effort => {
                let value = value.trim().to_lowercase();
                if !crate::agent::models::EFFORTS.contains(&value.as_str()) {
                    anyhow::bail!("{value} isn't one of {}", crate::agent::models::EFFORTS.join(", "));
                }
                value.into()
            }
            Kind::Text | Kind::Path | Kind::Model(_) => value.trim().into(),
        })
    }
}

/// A new `settings.toml`.
pub(super) const NEW_FILE: &str = "# Card Set Creator (with AI integration) settings. Only values changed from the default are here;\n\
# the Settings tab writes this file and follows edits to it.\n\
# Every key and its MTG_* environment override: docs/settings.md\n";
