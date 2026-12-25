//! The cards' own text in requests about many cards (Issues' "Fix all of
//! this kind", Review Flagged Cards), so the agent fixes them in one
//! answer instead of opening each card: per card the fields a lint is
//! about ([`lint_fields`]), or its whole file, while they fit in
//! [`TEXT_CHARS`]; a fix-lints job's follow-up round lists the cards that
//! still have the lint with their texts as they are then
//! ([`fix_lints_follow_up`]), and a review's the cards still flagged
//! ([`review_flagged_follow_up`]).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use card::Card;

use super::prompt::{FIX_LINTS, REVIEW_FLAGGED, file_name, review_flagged_request};

/// The most characters of card text in one request.
pub const TEXT_CHARS: usize = 40_000;
/// The most characters of one card's whole file.
const TOML_CHARS: usize = 3_000;

/// The fields of a face that lint `id` is about; empty when it has no
/// clear field (the layout, faces, art or translations), for the whole
/// file, which holds the `[lang.*]` tables.
pub fn lint_fields(id: &str) -> &'static [&'static str] {
    match id {
        "art-prompt-language" | "art-prompt-style" => &["art_prompt"],
        "etb-wording" | "reminder-text" | "ability-word" | "keywords-one-line" | "keyword-order" | "rules-hyphen"
        | "rules-symbol" | "keyword-parameters" => &["rules_text"],
        "self-name" => &["name", "rules_text"],
        "type-line-hyphen" | "type-line-dash" => &["type_line"],
        "mana-cost-syntax" => &["mana_cost"],
        "pt-non-creature" => &["type_line", "power", "toughness"],
        "loyalty-hyphen" | "loyalty-non-planeswalker" => &["type_line", "loyalty"],
        // The key can be any set-defined field, including a legacy spelling.
        "counter-invalid" | "counter-wrong-type" | "counter-ambiguous" => &[],
        "defense-non-battle" => &["type_line", "defense"],
        "face-name-missing" => &["name", "type_line"],
        "lore-speaker-missing" => &["flavor_text"],
        _ => &[],
    }
}

#[test]
fn counter_feedback_includes_the_actual_field() {
    let source = "name='Tower'\ntype_line='Fortress'\ndurability=-2";
    assert!(card_text(source, lint_fields("counter-invalid")).contains("durability=-2"));
}

/// What the agent sees of a card file's `text`: `fields` of the front and
/// of each face that sets its own, and of their translations
/// (`lang.sv.rules_text = "…"`), as TOML (`art_prompt = "…"`, "(none)"
/// when the front has no value); with no fields, or when it doesn't parse,
/// the whole file, cut at [`TOML_CHARS`].
pub fn card_text(text: &str, fields: &[&str]) -> String {
    let table = match fields.is_empty() {
        true => None,
        false => text.parse::<toml::Table>().ok(),
    };
    let Some(table) = table else { return whole(text) };
    let mut out = String::new();
    for field in fields {
        match table.get(*field) {
            Some(value) => {
                let _ = writeln!(out, "{field} = {value}");
            }
            None => {
                let _ = writeln!(out, "{field}: (none)");
            }
        }
    }
    for line in translated(&table, fields) {
        let _ = writeln!(out, "{line}");
    }
    let faces = table.get("faces").and_then(|faces| faces.as_array()).map(Vec::as_slice).unwrap_or_default();
    for (ix, face) in faces.iter().enumerate() {
        let Some(face) = face.as_table() else { continue };
        let own: Vec<String> =
            fields.iter().filter_map(|field| Some(format!("{field} = {}", face.get(*field)?))).collect();
        let name = face.get("name").and_then(|name| name.as_str()).unwrap_or("");
        if !own.is_empty() {
            let _ = writeln!(out, "face {} ({name}): {}", ix + 2, own.join("; "));
        }
        for line in translated(face, fields) {
            let _ = writeln!(out, "face {} ({name}): {line}", ix + 2);
        }
    }
    out
}

/// The `fields` a face's translations (`table`'s `[lang.<code>]`) have,
/// one line each (`lang.sv.rules_text = "…"`), so a fix changes every
/// language; only fields a translation can have (`card::lang::FIELDS`).
fn translated(table: &toml::Table, fields: &[&str]) -> Vec<String> {
    let Some(langs) = table.get("lang").and_then(|lang| lang.as_table()) else { return Vec::new() };
    let mut out = Vec::new();
    for (code, own) in langs {
        let Some(own) = own.as_table() else { continue };
        for field in fields.iter().filter(|field| card::lang::FIELDS.contains(field)) {
            if let Some(value) = own.get(*field) {
                out.push(format!("lang.{code}.{field} = {value}"));
            }
        }
    }
    out
}

fn whole(text: &str) -> String {
    let text = text.trim_end();
    match text.char_indices().nth(TOML_CHARS) {
        Some((cut, _)) => format!("{}\n… (cut at {TOML_CHARS} characters)\n", &text[..cut]),
        None => format!("{text}\n"),
    }
}

/// The texts of `cards` (file, name, text) in their order while they fit
/// in [`TEXT_CHARS`] (the first always), after a line saying whose follow:
/// all of them, or "Texts for 52 of 130 cards follow; the rest come in the
/// next round".
pub fn texts_block(what: &str, cards: &[(String, String, String)]) -> String {
    let mut body = String::new();
    let mut given = 0;
    for (file, name, text) in cards {
        let entry = format!("--- {file} ({name})\n{text}");
        if given > 0 && body.len() + entry.len() > TEXT_CHARS {
            break;
        }
        body.push_str(&entry);
        given += 1;
    }
    let head = match given == cards.len() {
        true => format!("Each card's {what}, as it is now:"),
        false => format!(
            "Texts for {given} of {} cards follow ({what}, as it is now); the rest come in the next round:",
            cards.len()
        ),
    };
    format!("{head}\n{body}")
}

/// What a fix-lints request shows of each card: the lint's fields, or
/// the whole file.
fn what(id: &str) -> String {
    match lint_fields(id) {
        [] => "whole file".to_string(),
        fields => fields.join(", "),
    }
}

/// How to fix lint `id`, beyond [`FIX_LINTS`], for the lints whose fix
/// the agent writes.
pub(super) fn how_to_fix(id: &str) -> Option<String> {
    match id {
        "art-prompt-style" => Some(format!(
            "Rewrite each card's art_prompt to describe only the content. {} Keep its people, creatures, \
             places, action and viewpoint; drop only the style words, and don't put the art style's words in \
             their place. {SEVERAL_PROMPTS}",
            super::prompt::ART_PROMPT_CONTENT
        )),
        "art-prompt-language" => Some(format!(
            "Translate each card's art_prompt into English, quoting the card's names as they are. {SEVERAL_PROMPTS}"
        )),
        _ => None,
    }
}

/// For the lints on art prompts: a card may have several.
const SEVERAL_PROMPTS: &str = "Where art_prompt is a list, fix each prompt the message names (\"Art prompt 2\" is \
     the second) and write the whole list back with set_fields, in the same order, the others unchanged.";

/// The set a card file at `path` is in: the nearest folder above it with
/// a set.toml.
fn set_root(path: &Path) -> Option<&Path> {
    path.ancestors().skip(1).find(|dir| dir.join(card::project::SET_FILE).is_file())
}

/// The message Issues' "Fix all of this kind" sends: [`FIX_LINTS`], the
/// lint's id, each card's file, name and message, how to fix it
/// ([`how_to_fix`]), then the cards' texts ([`texts_block`]) as `read`
/// gives their files; for a lint about the art_prompt, each with the
/// style it is drawn in ([`crate::art::prompt::style_context`]), as
/// context. AI prompt: fix-lints
pub fn fix_lints_request_with(
    id: &str,
    cards: &[(PathBuf, String, String)],
    read: impl Fn(&Path) -> Option<String>,
) -> String {
    let mut out = format!("{FIX_LINTS}\n\nLint {id} ({} cards):\n", cards.len());
    for (path, name, message) in cards {
        let _ = writeln!(out, "- {} ({name}): {message}", file_name(path));
    }
    if let Some(how) = how_to_fix(id) {
        let _ = writeln!(out, "\n{how}");
    }
    let fields = lint_fields(id);
    // The styles, read once, for a lint about the art_prompt.
    let styles = fields.contains(&"art_prompt").then(|| {
        let root = cards.first().and_then(|(path, ..)| set_root(path));
        let set = root.and_then(|root| card::project::load_set(root).ok()).unwrap_or_default();
        let styles = root.map(card::art_styles::list).unwrap_or_else(card::art_styles::builtins);
        (set, styles)
    });
    let texts: Vec<(String, String, String)> = cards
        .iter()
        .map(|(path, name, _)| {
            let text = match read(path) {
                Some(text) => {
                    let mut shown = card_text(&text, fields);
                    if let (Some((set, styles)), Ok(card)) = (&styles, Card::from_toml(&text)) {
                        shown.push_str(&crate::art::prompt::style_context(styles, set, &card, None));
                    }
                    shown
                }
                None => "(unreadable)\n".into(),
            };
            (file_name(path), name.clone(), text)
        })
        .collect();
    if !texts.is_empty() {
        let _ = write!(out, "\n{}", texts_block(&what(id), &texts));
    }
    out
}

/// [`fix_lints_request_with`] reading the card files.
pub fn fix_lints_request(id: &str, cards: &[(PathBuf, String, String)]) -> String {
    fix_lints_request_with(id, cards, |path| std::fs::read_to_string(path).ok())
}

/// Lints found across cards rather than on one, which a card's own lints
/// can't say are fixed: their cards stay listed.
const SET_WIDE: &[&str] = &["art-key-shared"];

/// A fix-lints job's request for its next round, from its first
/// `request`: the cards it listed that still have the lint in the set at
/// `root`, with their texts as they are now. `None` for other requests.
pub fn fix_lints_follow_up(request: &str, root: &Path) -> Option<String> {
    let rest = request.strip_prefix(FIX_LINTS)?;
    let list = rest.trim_start().strip_prefix("Lint ")?;
    let (id, list) = list.split_once(' ')?;
    let set = card::project::load_set(root).unwrap_or_default();
    let art = card::art_match::ArtFolders::new(root);
    let mut left = Vec::new();
    for (path, card) in listed_cards(list, root) {
        let message = match SET_WIDE.contains(&id) {
            true => Some(String::new()),
            false => card::lint::lint_for_set(&card, &set)
                .into_iter()
                .chain(card::lint::art::card_art_lints_in(&art, &card))
                .find(|lint| lint.id == id)
                .map(|lint| lint.message),
        };
        if let Some(message) = message {
            left.push((path, card.name.clone(), message));
        }
    }
    if left.is_empty() {
        return Some(format!("{FIX_LINTS}\n\nLint {id}: no listed card has it any more; nothing is left.\n"));
    }
    Some(fix_lints_request(id, &left))
}

/// The cards of a request's list ("- file (name): …" lines after its
/// first line) in the set at `root`, as they are now; gone ones left out.
fn listed_cards(list: &str, root: &Path) -> Vec<(PathBuf, Card)> {
    let paths: std::collections::HashMap<String, PathBuf> =
        card::project::card_files(root).into_iter().map(|path| (file_name(&path), path)).collect();
    list.lines()
        .skip(1)
        .take_while(|line| line.starts_with("- "))
        .filter_map(|line| line[2..].find(".toml").map(|end| &line[2..2 + end + 5]))
        .filter_map(|file| {
            let path = paths.get(file)?;
            let card = Card::from_toml(&std::fs::read_to_string(path).ok()?).ok()?;
            Some((path.clone(), card))
        })
        .collect()
}

/// A Review Flagged Cards job's request for its next round, from its
/// first `request`: the cards it listed that are still flagged, with their
/// comments and files as they are now. `None` for other requests.
pub fn review_flagged_follow_up(request: &str, root: &Path) -> Option<String> {
    let list = request.strip_prefix(REVIEW_FLAGGED)?.trim_start();
    let left: Vec<(PathBuf, Card)> =
        listed_cards(list, root).into_iter().filter(|(_, card)| card.is_flagged()).collect();
    if left.is_empty() {
        return Some(format!("{REVIEW_FLAGGED}\n\nNo listed card is flagged any more; nothing is left.\n"));
    }
    Some(review_flagged_request(root, &left))
}

/// The whole files of review-flagged `cards`, within [`TEXT_CHARS`]: from
/// disk, or the card as TOML when its file can't be read.
pub fn flagged_texts(cards: &[(PathBuf, Card)]) -> String {
    let texts: Vec<(String, String, String)> = cards
        .iter()
        .map(|(path, card)| {
            let text = std::fs::read_to_string(path).unwrap_or_else(|_| card.to_toml());
            (file_name(path), card.name.clone(), whole(&text))
        })
        .collect();
    texts_block("whole file", &texts)
}

#[cfg(test)]
#[path = "lint_texts_tests.rs"]
mod tests;
