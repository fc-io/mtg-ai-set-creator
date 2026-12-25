//! Creature-type pages (`docs/lore.md`): every page in `lore/creature
//! types/` ([`crate::folders::CREATURE_TYPES_DIR`]), and any page whose
//! head has the line `Creature type: Dragon` (several: `Creature types:
//! Dragon, Drake`; Swedish `Varelsetyp:` or `Gubbtyp:`), describes a
//! creature type: the line's, else (in the folder) the one its title or
//! file name names ([`type_from_name`]). A card of the type refers to the page without linking it
//! ([`super::Reference::ByType`]), the page's Preview lists the cards
//! ([`cards_of_type`]), and the agent gets the page with a request about
//! such a card ([`by_type`]).
//!
//! A word may be written in the set's language: it is matched by its
//! English word, through the set's dictionary ([`english_type`]), since
//! cards keep their type lines in English.

use std::path::{Path, PathBuf};

use super::{Page, head, humanize, mentions};
use crate::Card;
use crate::folders::{CREATURE_TYPES_DIR, creature_types_dir, lore_dir};
use crate::lang::Dictionary;

/// The line, as the app writes it.
pub const TYPE_LINE: &str = "Creature type:";

/// The words a creature-type line may start with, longest first.
const LABELS: [&str; 6] = ["creature types", "creature type", "varelsetyper", "varelsetyp", "gubbtyper", "gubbtyp"];

/// The creature types `line` names when it is a creature-type line
/// (`Creature type: Dragon, Drake`, any case, with `*`/`_` emphasis
/// allowed: `**Varelsetyp:** Drake`); `None` when it isn't one.
pub fn creature_type_line(line: &str) -> Option<Vec<String>> {
    let marks = ['*', '_'];
    let trimmed = line.trim().trim_start_matches(marks);
    let lower = trimmed.to_lowercase();
    let label = LABELS.iter().find(|label| lower.starts_with(*label))?;
    // The labels are ASCII, so the byte length is the same in `trimmed`.
    let rest = trimmed[label.len()..].trim_start_matches(marks).strip_prefix(':')?;
    let types: Vec<String> = rest
        .split([',', ';', '/'])
        .map(|word| word.trim().trim_matches(|c: char| marks.contains(&c) || c == '.' || c.is_whitespace()))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();
    Some(types)
}

/// The creature types the head of `text` names, in order, each once.
pub(super) fn creature_types(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in head(text).filter_map(creature_type_line).flatten() {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(&word)) {
            out.push(word);
        }
    }
    out
}

/// `word` (a type in English or in the set's language) as the English
/// type line word: a word of the dictionary's type tables (`Drake` in a
/// Swedish set) gives its English key (`Dragon`), before an English word
/// spelled the same (the Swedish set calls a Drake `Drakling`); a word it
/// doesn't know stays.
pub fn english_type(word: &str, dict: &Dictionary) -> String {
    let word = word.trim();
    let lower = word.to_lowercase();
    [&dict.subtypes, &dict.types, &dict.supertypes]
        .iter()
        .find_map(|table| table.iter().find(|(_, value)| value.to_lowercase() == lower))
        .map(|(key, _)| key.clone())
        .unwrap_or_else(|| word.to_string())
}

/// The forms of a word of the set's language a page's name may use for
/// it: as it is, and plural (`Drake`: `drakar`, `draker`, …), lower case.
fn own_forms(own: &str) -> Vec<String> {
    let own = own.to_lowercase();
    let stem = own.strip_suffix(['e', 'a']).unwrap_or(&own).to_string();
    let mut forms = vec![own.clone(), format!("{own}r"), format!("{own}n")];
    forms.extend(["ar", "er", "or"].map(|end| format!("{stem}{end}")));
    forms
}

/// An English plural's singular: `Dragons` → `Dragon`, `Wolves` → `Wolf`,
/// `Faeries` → `Faerie`… close enough to find the word in a dictionary.
fn english_singulars(word: &str) -> Vec<String> {
    // The suffixes are ASCII, so cutting them keeps `word` whole.
    let cut = |suffix: &str| {
        let at = word.len().checked_sub(suffix.len())?;
        (word.is_char_boundary(at) && word[at..].eq_ignore_ascii_case(suffix)).then(|| &word[..at])
    };
    let mut out = vec![word.to_string()];
    out.extend(cut("ves").map(|stem| format!("{stem}f")));
    out.extend(cut("ies").map(|stem| format!("{stem}y")));
    out.extend(cut("es").map(str::to_string));
    if cut("ss").is_none() {
        out.extend(cut("s").map(str::to_string));
    }
    out
}

/// The English creature type a name (a creature-type page's title or file
/// name: `Drakar`, `dragons`) is about: a word of the set's language, or
/// its plural, gives its English key through `dict` (`Drakar` → `Dragon`
/// in a Swedish set); an English plural its singular when the dictionary
/// has it (`Dragons` → `Dragon`), else the name with a plain `s` taken
/// off; capitalized.
pub fn type_from_name(name: &str, dict: &Dictionary) -> String {
    let name = name.trim();
    let lower = name.to_lowercase();
    let tables = [&dict.subtypes, &dict.types];
    if let Some((key, _)) =
        tables.iter().find_map(|table| table.iter().find(|(_, own)| own_forms(own).contains(&lower)))
    {
        return key.clone();
    }
    let singulars = english_singulars(name);
    let known = singulars.iter().find_map(|word| {
        tables.iter().find_map(|table| table.keys().find(|key| key.eq_ignore_ascii_case(word)).cloned())
    });
    let word = known.unwrap_or_else(|| match lower.ends_with('s') && !lower.ends_with("ss") {
        true => name[..name.len() - 1].to_string(),
        false => name.to_string(),
    });
    crate::lang::dictionary::capitalise(&word)
}

impl Page {
    /// Whether it is in `lore/creature types/` (or a subfolder of it).
    pub fn in_type_folder(&self) -> bool {
        self.id.split('/').next().is_some_and(|first| first == CREATURE_TYPES_DIR) && self.id.contains('/')
    }

    /// Whether it describes a creature type: its head names one, or it is
    /// in `lore/creature types/`.
    pub fn is_creature_type_page(&self) -> bool {
        !self.creature_types.is_empty() || self.in_type_folder()
    }

    /// Its creature types as English type line words: its line's
    /// ([`english_type`]), else in the folder the one its title names, or
    /// its file name when the title has more than a word or two
    /// ([`type_from_name`]); none for another page.
    pub fn english_types(&self, dict: &Dictionary) -> Vec<String> {
        if !self.creature_types.is_empty() {
            return self.creature_types.iter().map(|word| english_type(word, dict)).collect();
        }
        if !self.in_type_folder() {
            return Vec::new();
        }
        let stem = humanize(self.id.rsplit('/').next().unwrap_or(&self.id));
        let name = match self.title.split_whitespace().count() {
            1 | 2 => self.title.as_str(),
            _ => stem.as_str(),
        };
        vec![type_from_name(name, dict)]
    }
}

/// Whether one of `card`'s faces has one of `types` (English words) on
/// its type line, as a whole word, any case.
pub fn is_of_type(card: &Card, types: &[String]) -> bool {
    (0..card.face_count())
        .filter_map(|ix| card.face(ix))
        .filter_map(|face| face.type_line)
        .any(|line| types.iter().any(|word| mentions(&line, word)))
}

/// The creature-type pages for `card`'s types, by id.
pub fn by_type<'a>(card: &Card, pages: &'a [Page], dict: &Dictionary) -> Vec<&'a Page> {
    pages.iter().filter(|page| page.is_creature_type_page() && is_of_type(card, &page.english_types(dict))).collect()
}

/// The cards of `page`'s creature types, by name (empty for a page with
/// none).
pub fn cards_of_type<'a>(page: &Page, dict: &Dictionary, cards: &'a [(PathBuf, Card)]) -> Vec<(&'a Path, &'a Card)> {
    let types = page.english_types(dict);
    if types.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(&Path, &Card)> =
        cards.iter().filter(|(_, card)| is_of_type(card, &types)).map(|(path, card)| (path.as_path(), card)).collect();
    out.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    out
}

/// `text` without the head lines the Preview shows as badges instead:
/// `Agent: always` and the creature-type lines.
pub fn without_badge_lines(text: &str) -> String {
    let mut in_head = true;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        in_head &= !line.trim_start().starts_with("##");
        if !(in_head && (super::is_always_line(line) || creature_type_line(line).is_some())) {
            out.push_str(line);
        }
    }
    out
}

/// `new` (a page's text an answer writes) with the creature-type lines
/// of `old` (its text before) put back under its title when the answer
/// left them all out: rewriting a page keeps what it is about.
pub fn keep_type_lines(old: &str, new: &str) -> String {
    let lines: Vec<&str> = head(old).filter(|line| creature_type_line(line).is_some()).collect();
    if lines.is_empty() || head(new).any(|line| creature_type_line(line).is_some()) {
        return new.to_string();
    }
    let block: String = lines.iter().map(|line| format!("{}\n", line.trim_end())).collect();
    let mut out = String::with_capacity(new.len() + block.len());
    let mut added = false;
    for line in new.split_inclusive('\n') {
        out.push_str(line);
        if !added && line.trim().starts_with("# ") {
            if !line.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&block);
            added = true;
        }
    }
    match added {
        true => out,
        false => format!("{block}{new}"),
    }
}

/// The English creature subtypes on the set's cards (the words after a
/// creature face's em dash), each with how many cards have it.
pub fn set_subtypes(cards: &[(PathBuf, Card)]) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for (_, card) in cards {
        let mut words: Vec<String> = Vec::new();
        for line in (0..card.face_count()).filter_map(|ix| card.face(ix)).filter_map(|face| face.type_line) {
            let (types, subtypes) = crate::lang::dictionary::split_type_line(&line);
            if !mentions(types, "Creature") && !mentions(types, "Kindred") && !mentions(types, "Tribal") {
                continue;
            }
            words.extend(subtypes.unwrap_or_default().split_whitespace().map(str::to_string));
        }
        words.sort();
        words.dedup();
        for word in words {
            *out.entry(word).or_insert(0) += 1;
        }
    }
    out
}

/// Whether a folder in `lore/` called `name` is meant for creature-type
/// pages: `creature types` and its other spellings (`creature_types`,
/// `Creature-Types`, `creaturetypes`), or Swedish `varelsetyper` /
/// `gubbtyper`.
fn is_type_folder_name(name: &str) -> bool {
    let name: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    ["creaturetypes", "varelsetyper", "gubbtyper"].contains(&name.as_str())
}

/// The pages that look like creature-type pages without the line yet,
/// for Lore: Add Creature Types to Pages…: those in `creature types/`
/// (or a folder of another spelling of it), or whose title or file name names one of `subtypes` (English,
/// or in the set's language through `dict`, singular or plural), each
/// with the subtypes it names.
pub fn type_page_candidates<'a>(
    pages: &'a [Page],
    subtypes: &std::collections::BTreeMap<String, usize>,
    dict: &Dictionary,
) -> Vec<(&'a Page, Vec<String>)> {
    let forms = |word: &str| -> Vec<String> {
        let mut forms = vec![word.to_string(), format!("{word}s"), format!("{word}es")];
        forms.extend(dict.type_word(word).map(own_forms).unwrap_or_default());
        forms
    };
    pages
        .iter()
        .filter(|page| !page.is_readme() && page.creature_types.is_empty())
        .filter_map(|page| {
            let in_folder = page.id.split('/').rev().skip(1).any(is_type_folder_name);
            let names = format!("{}\n{}", page.title, humanize(page.id.rsplit('/').next().unwrap_or(&page.id)));
            let named: Vec<String> =
                subtypes.keys().filter(|word| forms(word).iter().any(|form| mentions(&names, form))).cloned().collect();
            (in_folder || !named.is_empty()).then_some((page, named))
        })
        .collect()
}

/// A set from before `lore/creature types/`: moves its folder of another
/// spelling (`lore/creature_types/`, `lore/Creature-Types/`,
/// [`is_type_folder_name`]) there, and repoints cards' `lore` links to
/// its pages ([`crate::moves::fixups`]). The folder name it had, `None`
/// when there was none, or `creature types/` exists already (then both
/// stay).
pub fn migrate_type_folder(root: &Path) -> anyhow::Result<Option<String>> {
    let lore = lore_dir(root);
    let names: Vec<String> = std::fs::read_dir(&lore)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    // By the names read, not `is_dir`, which ignores case on macOS.
    if names.iter().any(|name| name == CREATURE_TYPES_DIR) {
        return Ok(None);
    }
    let Some(old) = names.iter().find(|name| is_type_folder_name(name)).cloned() else { return Ok(None) };
    let (from, to) = (lore.join(&old), creature_types_dir(root));
    let before = crate::card_ids::ids(root);
    // Through another name first: `Creature Types` → `creature types` is
    // the same folder on a disk that ignores case.
    let between = lore.join(format!(".{CREATURE_TYPES_DIR}-moving"));
    crate::links::rename(&from, &between)?;
    crate::links::rename(&between, &to)?;
    let read = |path: &Path| std::fs::read_to_string(path).ok();
    let fixups = crate::moves::fixups(root, &[(from, to)], &before, &read);
    for (path, text) in fixups.texts {
        crate::project::atomic_write(&path, &text)?;
    }
    Ok(Some(old))
}

/// Whether [`migrate_type_folder`] has a folder to move.
pub fn type_folder_needs_migration(root: &Path) -> bool {
    let names: Vec<String> = std::fs::read_dir(lore_dir(root))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    !names.iter().any(|name| name == CREATURE_TYPES_DIR) && names.iter().any(|name| is_type_folder_name(name))
}

/// Set ▸ New Creature Type…: the page for the creature type `name` (as
/// typed, maybe in the set's language: `Troll`, `Drake`), its English
/// subtype read through `dict` ([`type_from_name`]): where it goes,
/// `lore/creature types/<name>.md` (numbered past a page already there),
/// and its text, `# <Name>`, the `Creature type:` line and headed
/// sections to fill in.
pub fn new_type_page(root: &Path, name: &str, dict: &Dictionary) -> (PathBuf, String) {
    let name = name.trim();
    let title = crate::lang::dictionary::capitalise(name);
    let english = type_from_name(name, dict);
    let stem = crate::project::slug(name);
    let dir = creature_types_dir(root);
    let mut path = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.md"));
        n += 1;
    }
    let text = format!(
        "# {title}\n{TYPE_LINE} {english}\n\nWhat a {title} is in this set, in a sentence or two.\n\n## Look\n\nBuild, \
         skin or scales, clothing, colors: what the art of every {title} card shows.\n\n## Behavior\n\nHow they \
         live, what they want and how they fight: for rules text and flavor text.\n\n## Art direction\n\nFor art \
         prompts: poses, settings, light and mood, and what to avoid.\n\n## Example cards\n\nThe set's {english} \
         cards show on this page by themselves; note ideas for more here.\n"
    );
    (path, text)
}
