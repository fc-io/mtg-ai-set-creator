//! Where an answer's new cards go: in `card/`, unless the request clearly
//! targets a subfolder of it. A folder the message names with `@`
//! (`@card/red/`) decides; else the open card's folder (a card open from
//! `card/red/` makes new cards there). Several folders named, or none and
//! no card open in a subfolder: `card/`.

use std::path::Path;

/// The subfolder of `card/` (`red`, `red/goblins`; "" for `card/` itself)
/// new cards go in, for a request saying `message` with the files
/// `references` (relative to the set) while the card at `active` is open.
pub fn new_card_folder(root: &Path, active: Option<&Path>, message: &str, references: &[String]) -> String {
    let mut named: Vec<String> = Vec::new();
    for rel in references.iter().map(String::as_str).chain(at_paths(message)) {
        if let Some(folder) = card_folder_named(root, rel)
            && !named.contains(&folder)
        {
            named.push(folder);
        }
    }
    match named.as_slice() {
        [one] => one.clone(),
        [] => active.and_then(|file| card::art_versions::card_subfolder(root, file)).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The paths written after an `@` that starts a word: `@card/red/`.
fn at_paths(message: &str) -> impl Iterator<Item = &str> {
    message
        .split_whitespace()
        .filter_map(|word| word.strip_prefix('@'))
        .map(|path| path.trim_end_matches([',', '.', ';', ':', '!', '?', ')', '"', '\'']))
}

/// The subfolder of the card folder `rel` names as a folder: `card/red/`
/// or `card/red` (a folder there) is `red`. A card file doesn't name one.
fn card_folder_named(root: &Path, rel: &str) -> Option<String> {
    let inside = card::folders::strip_cards_dir(rel.trim())?;
    let folder = inside.trim_end_matches('/');
    let is_folder = inside.ends_with('/') || root.join(card::folders::cards_dir_name(root)).join(folder).is_dir();
    let safe =
        card::paths::is_inside(folder) && folder.split('/').all(|part| !part.is_empty() && !part.starts_with('.'));
    (is_folder && safe).then(|| folder.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["card/red", "card/blue/drakes"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        dir
    }

    #[test]
    fn the_open_cards_subfolder_takes_new_cards() {
        let dir = set();
        let root = dir.path();
        let red = root.join("card/red/goblin.toml");
        assert_eq!(new_card_folder(root, Some(&red), "make three goblins", &[]), "red");
        let deep = root.join("card/blue/drakes/drake.toml");
        assert_eq!(new_card_folder(root, Some(&deep), "another", &[]), "blue/drakes");
        let top = root.join("card/angel.toml");
        assert_eq!(new_card_folder(root, Some(&top), "make an angel", &[]), "");
        assert_eq!(new_card_folder(root, None, "make an angel", &[]), "");
    }

    #[test]
    fn a_folder_named_with_at_wins_over_the_open_card() {
        let dir = set();
        let root = dir.path();
        let red = root.join("card/red/goblin.toml");
        assert_eq!(new_card_folder(root, Some(&red), "two drakes for @card/blue/drakes/, please", &[]), "blue/drakes");
        assert_eq!(new_card_folder(root, None, "fill @card/red", &[]), "red");
        // A folder that isn't there yet, written as a folder.
        assert_eq!(new_card_folder(root, None, "start @card/green/ with elves", &[]), "green");
        // A referenced card isn't a folder: the open card decides.
        let refs = ["card/blue/drakes/drake.toml".to_string()];
        assert_eq!(new_card_folder(root, Some(&red), "like @card/blue/drakes/drake.toml", &refs), "red");
        // Two folders: card/.
        assert_eq!(new_card_folder(root, Some(&red), "@card/red/ and @card/blue/drakes/", &[]), "");
        // Not the card folder, or leaving it.
        assert_eq!(new_card_folder(root, None, "see @lore/red/", &[]), "");
        assert_eq!(new_card_folder(root, None, "@card/../x/", &[]), "");
    }
}
