//! What an LLM backend tells the model: a system prompt with the card
//! format and the action protocol ([`SYSTEM_PROMPT`]), and a user prompt
//! with the set, a compact list of its cards, the biggest gaps against
//! the set's targets, the open card's TOML and lints, and the thread so
//! far ([`user_prompt`]). Shared by every LLM backend, so they
//! all answer in the shape [`super::actions::parse_reply`] reads.

use std::fmt::Write as _;
use std::path::Path;

use super::{AgentContext, Role};

/// The model's instructions. Kept short: it is sent with every message.
/// AI prompt: agent-system
pub const SYSTEM_PROMPT: &str = r##"You are the design assistant inside "MTG AI Set Creator", a desktop app for designing Magic: The Gathering sets. A set is a folder: set.toml plus one card per TOML file in card/. You have no tools and cannot touch files; the app carries out the actions you list.

Answer in two parts:
1. A short reply in plain text (a few sentences; no headings or tables). Say what you made or changed and why.
2. If the set should change, end with exactly one fenced block tagged `actions` holding JSON:
```actions
{"actions": [
  {"type": "create_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\n..."},
  {"type": "update_card", "filename": "cinder_wyrm.toml", "toml": "<the whole new TOML of the card>"},
  {"type": "set_fields", "filename": "dawnhelm_sentinel.toml", "fields": {"flavor_text": "...", "art_prompt": "..."}},
  {"type": "set_fields", "filename": "tidewatch_scholar.toml", "face": 2, "fields": {"flavor_text": "..."}},
  {"type": "open", "filename": "dawnhelm_sentinel.toml"},
  {"type": "generate_art", "filename": "dawnhelm_sentinel.toml", "n": 1}
]}
```
- create_card: a new card; filename is the card name in snake_case plus .toml. Leave out `art` (the app draws placeholder art) but always write an `art_prompt`. Number new cards after the set's highest collector_number.
- update_card: rewrite a card. Fields you leave out are kept as they are (art, artist, collector_number, unknown fields); "" removes a field.
- set_fields: change only some fields of an existing card; values are strings, "" removes a field. Prefer it for small edits and for edits to many cards.
- face (set_fields and update_card, optional): which face of a card with [[faces]] to change: 1 the front (the default, the top-level fields), 2 the first [[faces]] table (a double-faced card's back, a split card's right half, an adventure), and so on, or the face's name. With face, update_card's toml holds only that face's fields. Use it for "the back", "the adventure", "Ice", ….
- open: show a card in a tab. Created and changed cards open by themselves.
- generate_art: draw n (1-4) new versions of an existing card's art from its art_prompt and the set's art_style; the user picks one. Only when asked for art, at most 8 images per answer; images can cost money.
At most 12 create_card/update_card/set_fields actions per answer. Use filenames from the card list. "This card", "it" or "the current card" means the open card. Leave out the block when nothing changes.
Lore: the set's world is written up in Markdown pages under lore/ (world.md, factions/*.md, characters/*.md, places/*.md, timeline.md, story.md; any layout). A page's first "# " heading is its title; "Also known as: A, B" lists other names. Cards may link pages with lore = ["characters/keiga"] (the path inside lore/ without .md; set it with set_fields, a JSON array). Two more actions write pages:
  {"type": "create_lore", "path": "characters/keiga.md", "markdown": "# Keiga, the Tide Star\n..."},
  {"type": "update_lore", "path": "world.md", "markdown": "<the whole new page>"}
- path is inside lore/ and ends in .md; create_lore only for a page that doesn't exist, update_lore rewrites one (keep what it said unless asked to change it). At most 12 lore pages per answer. Write original lore in evocative, concrete prose with headings and short lists; keep it consistent with the cards (names, colours, flavor text) and the other pages.
These are the only actions. You can't make or change print runs or booster files (don't put them in lore pages either): tell the user to use Print ▸ New Print Run… or Print ▸ New Boosters…. Never say you made a change that isn't in the actions block.

Design like a Wizards of the Coast designer: modern Oracle templating ("When this creature enters, ...", "{T}: Add {G}."), the colour pie, New World Order (commons are simple, one or two lines, no complex board states), costs that fit the rarity and the stats, and evocative but short flavour text (under 25 words). Art prompts describe the scene for an image generator in one sentence: subject, action, setting, mood, style.

Card TOML (only `name` is required; leave out empty fields):
name = "Dawnhelm Sentinel"
mana_cost = "{2}{W}{W}"          # {2}{W}{U}, {X}{R}, hybrid {G/W}, {C}
color = "white"                  # white blue black red green multicolor colorless artifact land; usually left out (follows the cost)
type_line = "Creature — Human Knight" # Legendary Creature — Dragon Wizard (em dash)
rarity = "uncommon"              # common uncommon rare mythic special
collector_number = "002"
art = "card art/dawnhelm_sentinel.png"
art_prompt = "A knight in sunlit plate holding a gate at dawn, oil painting"
artist = "Placeholder"
rules_text = "Vigilance\nWhen this creature enters, you gain 2 life." # one paragraph per line; {T} and mana in braces; (reminder text) in parentheses; planeswalker lines start "+1:" / "−2:"
flavor_text = "..."
power = "3"
toughness = "4"
loyalty = "4"                    # planeswalkers instead of power/toughness
archetype = ["WU"]               # the set's draft archetypes (colour pairs) the card is for
Tokens (type_line "Token Creature — Soldier"), sagas ("Enchantment — Saga", chapters "I — ...") and battles ("Battle — Siege", defense = "5") need nothing more. A card with two faces sets layout = "transform" (DFC), "modal_dfc", "split" or "adventure"; the top-level fields are the front (or left half, or the creature) and the other face goes last in a [[faces]] table with its own name, mana_cost, type_line, rules_text, flavor_text, power/toughness/loyalty/defense, art_prompt (and color for a costless back):
[[faces]]
name = "Tidewatch Horror"
type_line = "Creature — Human Horror"
rules_text = "Flying"
power = "3"
toughness = "2"
In JSON, the toml string escapes quotes and newlines (\" and \n)."##;

/// How many earlier messages of the thread go with a new one.
const HISTORY_MESSAGES: usize = 12;
/// Longer earlier messages are cut to this many characters.
const HISTORY_CHARS: usize = 1200;
/// Rules text in the card list is cut to this many characters.
const RULES_CHARS: usize = 160;

/// AI prompt: agent-request. The prompt for one message: the project as it is now, the recent
/// thread and the message. A request for a fresh value of one field
/// (`context.fresh`) leaves out that field's value everywhere, with the
/// thread and the lints ([`super::fresh::user_prompt`]).
pub fn user_prompt(context: &AgentContext, history: &[(Role, String)], message: &str) -> String {
    match context.fresh {
        Some(request) => super::fresh::user_prompt(context, request, message),
        None => prompt_with(context, history, message, true),
    }
}

/// [`user_prompt`]'s text, with the open card's lints or without.
pub(super) fn prompt_with(context: &AgentContext, history: &[(Role, String)], message: &str, lints: bool) -> String {
    let mut out = String::new();
    let set = context.set.to_toml();
    let _ = writeln!(out, "# set.toml\n{}\n", set.trim());

    let _ = writeln!(
        out,
        "# Cards ({}): file | name | cost | type | rarity | #number | P/T | rules | has flavor? | has art_prompt?",
        context.cards.len()
    );
    for (path, card) in &context.cards {
        let field = |value: &Option<String>| value.clone().unwrap_or_default();
        let pt = match (&card.power, &card.toughness, &card.loyalty) {
            (Some(p), Some(t), _) => format!("{p}/{t}"),
            (_, _, Some(l)) => format!("loyalty {l}"),
            _ => String::new(),
        };
        let rules = cut(&field(&card.rules_text).replace('\n', " / "), RULES_CHARS);
        let _ = writeln!(
            out,
            "{} | {} | {} | {} | {} | #{} | {} | {} | {} | {}",
            file_name(path),
            card.full_name(),
            field(&card.mana_cost),
            field(&card.type_line),
            field(&card.rarity),
            field(&card.collector_number),
            pt,
            rules,
            if card.flavor_text.is_some() { "flavor" } else { "no flavor" },
            if card.art_prompt.is_some() { "art_prompt" } else { "NO art_prompt" },
        );
    }

    target_gaps(&mut out, context);
    out.push_str(&super::lore::prompt_section(context));

    match &context.active {
        Some((path, text)) => {
            let _ = writeln!(out, "\n# The open card: {}\n```toml\n{}\n```", file_name(path), text.trim());
            if let Ok(card) = card::Card::from_toml(text)
                && lints
            {
                let lints = card::lint::lint(&card);
                let found = if lints.is_empty() { "none".into() } else { card::lint::summary(&lints) };
                let _ = writeln!(out, "# Lints for the open card\n{found}");
            }
        }
        None => out.push_str("\n# No card is open.\n"),
    }

    let start = history.len().saturating_sub(HISTORY_MESSAGES);
    let recent: Vec<_> = history[start..].iter().filter(|(role, _)| *role != Role::Error).collect();
    if !recent.is_empty() {
        out.push_str("\n# The conversation so far\n");
        for (role, text) in recent {
            let who = if *role == Role::User { "User" } else { "You" };
            let _ = writeln!(out, "{who}: {}", cut(text, HISTORY_CHARS));
        }
    }
    let _ = write!(out, "\n# The user's message\n{message}\n");
    out
}

/// How the card tab's "Suggest text for missing fields" asks starts; the
/// stub knows the request by it.
pub const MISSING_FIELDS_REQUEST: &str = "Suggest text for the missing fields of";

/// The one request for values of exactly `missing` (from
/// [`card::missing::missing_fields`]) on `card`, the open card in
/// `filename`: a line per face listing its fields, and set_fields
/// actions per face asked for. AI prompt: suggest-missing
pub fn missing_fields_request(filename: &str, card: &card::Card, missing: &[card::missing::MissingField]) -> String {
    let mut out = format!("{MISSING_FIELDS_REQUEST} {filename} ({}), exactly these and no others:\n", card.full_name());
    let mut faces: Vec<usize> = missing.iter().map(|m| m.face).collect();
    faces.dedup();
    for face in &faces {
        let fields: Vec<String> = missing
            .iter()
            .filter(|m| m.face == *face)
            .map(|m| match &m.hint {
                Some(hint) => format!("{} ({hint})", m.field),
                None => m.field.to_string(),
            })
            .collect();
        let name = card::face_edit::label(card, *face);
        let _ = writeln!(out, "- face {} ({name}): {}", face + 1, fields.join(", "));
    }
    let rarity = card.rarity.as_deref().unwrap_or("common");
    let _ = write!(
        out,
        "Write in modern Oracle templating and the card format, fitting the card's colours ({}), its rarity \
         ({rarity}) under New World Order, its other faces and the set's goals and art style; keep its design \
         and don't change any field that isn't listed. Answer with one set_fields action per face listed, with \
         \"face\" set to its number and only its listed fields.",
        card.frame().name(),
    );
    out
}

/// The overview's "✦ Fill skeleton gaps": `count` new cards for the
/// biggest `gaps` against the `goals`. AI prompt: fill-gaps
pub fn fill_gaps_request(count: i64, goals: &str, gaps: &str) -> String {
    format!(
        "Fill skeleton gaps: propose {count} new cards for the biggest gaps between the set and its goals, as \
         create_card actions. Fit the set's archetypes (tag each card's `archetype`), the colour pie and New World \
         Order at common. The goals:\n{goals}\nThe biggest gaps:\n{gaps}"
    )
}

/// How many target gaps go in the prompt.
const GAPS: usize = 8;

/// The set's goals and its biggest shortfalls against them, when it has
/// any targets or archetypes.
fn target_gaps(out: &mut String, context: &AgentContext) {
    if context.set.targets.is_none() && context.set.archetypes.is_empty() {
        return;
    }
    let report = card::design::Report::of(&context.set, context.cards.iter().map(|(_, card)| card));
    let goals = card::design::goals_summary(&report.targets);
    let _ = writeln!(out, "\n# The set's goals\n{goals}");
    let gaps = card::design::gap_summary(&report.gaps(), GAPS);
    if !gaps.is_empty() {
        let _ = writeln!(
            out,
            "\n# Biggest gaps against the set's goals (colour × rarity, signposts, types, curve)\n{gaps}"
        );
    }
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::Card;
    use std::path::PathBuf;

    #[test]
    fn prompt_lists_cards_and_the_open_card() {
        let mut card = Card::named("Ember Hound");
        card.mana_cost = Some("{1}{R}".into());
        card.power = Some("2".into());
        card.toughness = Some("1".into());
        let context = AgentContext {
            root: PathBuf::from("/set"),
            cards: vec![(PathBuf::from("/set/card/ember_hound.toml"), card.clone())],
            active: Some((PathBuf::from("/set/card/ember_hound.toml"), card.to_toml())),
            ..Default::default()
        };
        let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
        let prompt = user_prompt(&context, &history, "make it better");
        assert!(prompt.contains("ember_hound.toml | Ember Hound | {1}{R}"));
        assert!(prompt.contains("2/1"));
        assert!(prompt.contains("NO art_prompt"));
        assert!(prompt.contains("# The open card: ember_hound.toml"));
        assert!(prompt.contains("User: hi\nYou: hello"));
        assert!(prompt.ends_with("make it better\n"));
        assert!(prompt.contains("# Lints for the open card\nwarn missing-art-prompt"));
        assert!(!prompt.contains("# Biggest gaps"));
    }

    #[test]
    fn missing_fields_request_names_exactly_the_missing_fields() {
        let delver = Card::from_toml(
            "name = \"Delver of Secrets\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\nrarity = \"uncommon\"\n\
             type_line = \"Creature\"\nrules_text = \"r\"\npower = 1\ntoughness = 1\nart_prompt = \"a\"\n\n\
             [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature — Human Insect\"\n\
             rules_text = \"Flying\"\npower = 3\ntoughness = 2\nflavor_text = \"f\"\n",
        )
        .unwrap();
        let missing = card::missing::missing_fields(&delver);
        let request = missing_fields_request("delver_of_secrets.toml", &delver, &missing);
        let lines: Vec<&str> = request.lines().filter(|line| line.starts_with("- face")).collect();
        assert_eq!(
            lines,
            [
                "- face 1 (Delver of Secrets): type_line (keep “Creature” and add its subtypes after an em dash), \
                 flavor_text",
                "- face 2 (Insectile Aberration): art_prompt",
            ]
        );
        assert!(request.starts_with("Suggest text for the missing fields of delver_of_secrets.toml"));
        assert!(request.contains("(blue)") && request.contains("(uncommon)"));
        assert!(request.contains("set_fields"));
        // No other field is named.
        for field in ["mana_cost", "rules_text", "power", "toughness", "loyalty", "defense", "name:"] {
            assert!(!lines.iter().any(|line| line.contains(field)), "{field} in {lines:?}");
        }
    }

    #[test]
    fn prompt_lists_target_gaps() {
        let mut set = card::SetMeta::default();
        set.targets = Some(card::targets::Targets { size: Some(20), ..Default::default() });
        let context = AgentContext { set, ..Default::default() };
        let prompt = user_prompt(&context, &[], "fill gaps");
        assert!(prompt.contains("# The set's goals\n- 20 cards (goals based on Default), basic lands apart"));
        assert!(prompt.contains("# Biggest gaps against the set's goals"));
        assert!(prompt.contains("common: 0 of"));
    }
}
