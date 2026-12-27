//! What a shared folder is: a set (a `set.toml` at its top) or a
//! deck collection of Play Mode (a `collection.toml`, `card::play`). Both
//! are shared and synced by the same code, folder by folder; what differs
//! is what they are called ([`Kind::noun`]), their README
//! ([`crate::readme`]) and where one from GitHub is put.

use std::path::Path;

/// What a folder, or a repository, holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Set,
    Collection,
}

/// The words a set's texts call it by, as whole words.
const SAID: [&str; 5] = ["this set", "the set", "the open set", "a shared set", "of a set"];

impl Kind {
    /// What the folder at `root` holds; `None` when it is neither. One
    /// with both files is a set.
    pub fn of(root: &Path) -> Option<Kind> {
        let has = |file: &str| root.join(file).is_file();
        if has(card::project::SET_FILE) {
            Some(Kind::Set)
        } else {
            // The second alone is from before the first.
            let own = has(card::play::COLLECTION_FILE) || has(card::play::FORMAT_FILE);
            own.then_some(Kind::Collection)
        }
    }

    /// "set" or "collection", in a sentence.
    pub fn noun(self) -> &'static str {
        match self {
            Kind::Set => "set",
            Kind::Collection => "collection",
        }
    }

    /// `text`, written of a set, said of this: "this set's repository" is
    /// "this collection's repository" of a collection, and unchanged of a set.
    pub fn say(self, text: &str) -> String {
        if self == Kind::Set {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find("set") {
            let (before, after) = (&rest[..at], &rest[at + "set".len()..]);
            out.push_str(before);
            // "this set", not "reset", "settings" or "set.toml".
            let ends = !after.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                && !after.strip_prefix('.').is_some_and(|more| more.starts_with(char::is_alphanumeric));
            let said = format!("{}set", out.to_lowercase());
            let whole = |words: &&str| {
                said.strip_suffix(*words).is_some_and(|before| !before.ends_with(|c: char| c.is_alphanumeric()))
            };
            out.push_str(if ends && SAID.iter().any(whole) { "collection" } else { "set" });
            rest = after;
        }
        out + rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sets_words_are_said_of_a_collection() {
        let said = |text| Kind::Collection.say(text);
        assert_eq!(said("A link in this set's repository"), "A link in this collection's repository");
        assert_eq!(said("Share this set on GitHub"), "Share this collection on GitHub");
        assert_eq!(
            said("The set is here; reset the settings in the set."),
            "The collection is here; reset the settings in the collection."
        );
        assert_eq!(said("the set.toml of 3 sets, offset"), "the set.toml of 3 sets, offset");
        assert_eq!(said("never comes from a shared set"), "never comes from a shared collection");
        assert_eq!(said("a card of another set"), "a card of another set");
        assert_eq!(Kind::Set.say("this set"), "this set");
    }

    #[test]
    fn a_folder_is_a_set_a_collection_or_neither() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Kind::of(dir.path()), None);
        std::fs::write(dir.path().join("format.toml"), "").unwrap();
        assert_eq!(Kind::of(dir.path()), Some(Kind::Collection));
        std::fs::write(dir.path().join("set.toml"), "").unwrap();
        assert_eq!(Kind::of(dir.path()), Some(Kind::Set));
    }
}
