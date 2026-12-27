//! A setup per kind of request: the message is classified, without a
//! model, by the command that sent it (the app's own requests start the
//! same way every time: Fix lints, Fill skeleton gaps, a card's quick
//! actions, a fresh value of one field, a follow-up round's request…)
//! and else by its words ([`classify`]); each [`Kind`] then has a
//! [`Setup`]: which parts of the request it leaves out, which it keeps
//! whatever the budget, whether it looks up real cards and the reasoning
//! effort it asks for when none was picked. `docs/agent.md`, "A setup per
//! kind of request".

use super::AgentContext;
use super::prompt_parts::{Priority, Section};

/// What a request is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// New cards, or reworking cards (the skeleton's gaps, a variant,
    /// missing fields, flagged cards).
    Design,
    /// Cards (or keywords, pages) into the set's language.
    Translate,
    /// Flavor text and art prompts.
    Flavor,
    /// The app's lints and checks.
    FixLints,
    /// Power level: costs and stats against real cards.
    Balance,
    /// Lore pages: the world, its characters, places and creature types.
    Lore,
    /// New names for cards, files, creature types or keywords.
    Rename,
    /// Print runs and boosters.
    Print,
    /// Anything else: questions, small edits.
    General,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Kind; 9] = [
        Kind::Design,
        Kind::Translate,
        Kind::Flavor,
        Kind::FixLints,
        Kind::Balance,
        Kind::Lore,
        Kind::Rename,
        Kind::Print,
        Kind::General,
    ];

    /// Its name, as the context inspector and the eval reports show it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Design => "design",
            Kind::Translate => "translate",
            Kind::Flavor => "flavor",
            Kind::FixLints => "fix lints",
            Kind::Balance => "balance",
            Kind::Lore => "lore",
            Kind::Rename => "rename",
            Kind::Print => "print",
            Kind::General => "general",
        }
    }
}

/// The request kind of `message` in `context` ([`classify`]).
pub fn of(context: &AgentContext, message: &str) -> Kind {
    classify(message, context.fresh.map(|request| request.field))
}

/// The reasoning effort the setup of `message`'s kind asks for
/// ([`Setup::effort`]), for a backend with none picked.
pub fn effort_for(context: &AgentContext, message: &str) -> Option<&'static str> {
    setup(of(context, message)).effort
}

/// The kind of `message`: by the command that sent it when the app wrote
/// it ([`by_command`]), else by its words ([`by_words`]). A follow-up
/// round is classified by the request it carries on with; `fresh`, the
/// field a fresh value is asked for, decides by itself.
pub fn classify(message: &str, fresh: Option<card::fresh::FreshField>) -> Kind {
    use card::fresh::FreshField;
    if let Some(field) = fresh {
        return match field {
            FreshField::FlavorText => Kind::Flavor,
            FreshField::Name => Kind::Rename,
            _ => Kind::Design,
        };
    }
    let message = followed_up(message);
    by_command(message).unwrap_or_else(|| by_words(message))
}

/// A follow-up round's message ([`super::prompt::follow_up_request`]):
/// the user's request it carries on with; any other message as it is.
fn followed_up(message: &str) -> &str {
    const FULL: &str = "The user's request, in full:\n";
    match message.starts_with(super::prompt::FOLLOW_UP_REQUEST) {
        true => message.rfind(FULL).map_or(message, |at| &message[at + FULL.len()..]),
        false => message,
    }
}

/// The kind of a request one of the app's commands wrote: each starts as
/// that command always starts it.
pub fn by_command(message: &str) -> Option<Kind> {
    let starts = |prefix: &str| message.starts_with(prefix);
    let quick = |prompts: &[(&str, &str)], label: &str| {
        prompts.iter().any(|(name, prompt)| *name == label && message.starts_with(prompt))
    };
    let sidebar = &crate::card_tab::sidebar::AGENT_PROMPTS;
    if starts(super::prompt::FIX_LINTS) || starts(super::check::REPAIR_REQUEST) || quick(sidebar, "Fix lint issues") {
        Some(Kind::FixLints)
    } else if starts("Balance check of ") {
        Some(Kind::Balance)
    } else if quick(sidebar, "Write flavor text")
        || quick(sidebar, "Suggest art prompt")
        || quick(sidebar, "Art prompt + art")
        || starts("Write an art_prompt for each of these cards")
    {
        Some(Kind::Flavor)
    } else if starts("Fill skeleton gaps:")
        || starts(super::prompt::MISSING_FIELDS_REQUEST)
        || starts(super::prompt::REVIEW_FLAGGED)
        || starts(super::play::flagged::REVIEW_FLAGGED_DECKS)
        || quick(sidebar, "Make a variant")
    {
        Some(Kind::Design)
    } else if starts("Add a creature-type line to these lore pages")
        || super::lore::CARD_PROMPTS.iter().chain(super::lore::PAGE_PROMPTS.iter()).any(|(_, p)| starts(p))
    {
        Some(Kind::Lore)
    } else {
        None
    }
}

/// The languages a request may name for a translation, lower case.
const LANGUAGES: [&str; 16] = [
    "swedish",
    "svenska",
    "german",
    "deutsch",
    "french",
    "spanish",
    "italian",
    "portuguese",
    "japanese",
    "chinese",
    "korean",
    "russian",
    "norwegian",
    "danish",
    "finnish",
    "dutch",
];

/// The kind of a message a person wrote, by its words, the first that
/// fits: translate, print, rename, fix lints, balance, then lore or
/// flavor alone (with no new card asked for), design, else general.
pub fn by_words(message: &str) -> Kind {
    let lower = message.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| card::lore::mentions(&lower, word));
    let within = |parts: &[&str]| parts.iter().any(|part| lower.contains(part));
    // Asks for new cards: never just flavor, lore or a translation.
    // A kind of card, as a request to make one names it.
    let card_kinds = [
        "creature",
        "creatures",
        "instant",
        "instants",
        "sorcery",
        "sorceries",
        "enchantment",
        "enchantments",
        "artifact",
        "artifacts",
        "planeswalker",
        "saga",
        "token",
        "land",
        "lands",
        "common",
        "commons",
        "uncommon",
        "uncommons",
        "rare",
        "rares",
        "mythic",
        "mythics",
    ];
    let creates = has(&["design", "create", "new card", "new cards", "redesign", "variant", "signpost", "skeleton"])
        || within(&["-drop", " drop", "a card", "two cards", "three cards", "cards for"])
        || (has(&["make", "add", "give me", "i want", "i need"]) && has(&card_kinds));
    let designs = creates
        || has(&["make", "add", "rework", "archetype", "commons", "uncommons", "rares", "mythics"])
        || has(&["common", "uncommon", "rare", "mythic", "creature", "planeswalker", "saga", "token"]);
    if has(&["translate", "translation", "translations", "localize", "lang.sv"])
        || (has(&LANGUAGES) && !has(&["name", "names", "named"]) && !creates)
    {
        Kind::Translate
    } else if has(&["print run", "print runs", "booster", "boosters", "sheet", "sheets", "sealed", "proxies", "pdf"])
        || within(&["print run", "draft night"])
    {
        Kind::Print
    } else if has(&["rename", "renamed", "renaming", "new name", "file names", "filenames", "now called"])
        || (has(&["change", "replace"]) && within(&["creature type", "subtype"]) && has(&["to"]))
    {
        Kind::Rename
    } else if has(&["lint", "lints", "templating", "oracle wording", "warnings"]) {
        Kind::FixLints
    } else if has(&[
        "balance",
        "balanced",
        "overcosted",
        "undercosted",
        "overpowered",
        "underpowered",
        "too strong",
        "too weak",
        "power level",
        "on rate",
        "nerf",
        "buff",
        "playable",
    ]) {
        Kind::Balance
    } else if has(&["lore", "lore page", "world", "story", "backstory", "faction", "character page", "timeline"])
        && !has(&["card", "cards", "uncommon", "common", "rare", "mythic", "creature"])
    {
        Kind::Lore
    } else if has(&["flavor", "flavour", "flavor text", "art prompt", "art prompts", "art_prompt"]) && !creates {
        Kind::Flavor
    } else if designs {
        Kind::Design
    } else {
        Kind::General
    }
}

/// What goes in for a kind of request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub kind: Kind,
    /// The parts it leaves out, by [`Section::key`].
    pub skip: &'static [&'static str],
    /// The parts it keeps whatever the budget ([`Priority::Relevant`]).
    pub keep: &'static [&'static str],
    /// It looks up real cards like the one asked for
    /// ([`super::examples`]).
    pub examples: bool,
    /// The reasoning effort it asks for when none was picked (the
    /// panel's header, the setting); `None`: the CLI's own.
    pub effort: Option<&'static str>,
}

/// The parts only a design request needs.
const DESIGN_ONLY: [&str; 2] = ["examples", "goals"];

/// The setup of `kind`.
pub fn setup(kind: Kind) -> Setup {
    let setup = |skip, keep, examples, effort| Setup { kind, skip, keep, examples, effort };
    match kind {
        Kind::Design => setup(&[], &[], true, None),
        Kind::Balance => setup(&["voice", "print", "lore"], &["facts", "set map"], true, None),
        Kind::Translate => setup(
            &["examples", "voice", "set map", "goals", "facts", "print", "art styles", "lore"],
            &["language", "dictionary", "wording", "rules"],
            false,
            Some("high"),
        ),
        Kind::Flavor => {
            setup(&["examples", "set map", "goals", "facts", "print", "other sets"], &["voice"], false, Some("high"))
        }
        Kind::FixLints => setup(
            &[
                "examples",
                "voice",
                "set map",
                "goals",
                "facts",
                "print",
                "other sets",
                "art styles",
                "lore",
                "lore pages",
            ],
            &["checks", "keywords"],
            false,
            Some("medium"),
        ),
        Kind::Lore => setup(&["examples", "set map", "goals", "print", "facts"], &["voice"], false, None),
        Kind::Rename => setup(&["examples", "set map", "goals", "facts", "print"], &[], false, Some("medium")),
        Kind::Print => setup(
            &["examples", "voice", "set map", "goals", "art styles", "wording", "lore", "lore pages", "other sets"],
            &["print"],
            false,
            Some("medium"),
        ),
        Kind::General => setup(&DESIGN_ONLY[..1], &[], false, None),
    }
}

/// `sections` as `setup` wants them: the parts it skips left out
/// ([`Section::skip`]), the ones it keeps raised to
/// [`Priority::Relevant`]. The thread, the message, the open card and
/// the `@` files are never skipped.
pub fn shape(setup: &Setup, sections: &mut [Section]) {
    for section in sections.iter_mut() {
        if setup.skip.contains(&section.key) {
            section.skip(setup.kind.label());
        } else if setup.keep.contains(&section.key) && !section.text.is_empty() {
            section.priority = Priority::Relevant;
        }
    }
}

#[cfg(test)]
#[path = "request_kind_tests.rs"]
mod tests;
