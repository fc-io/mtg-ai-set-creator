//! What a file tab is on, from its path, and so which views it has: a
//! card, a print run or booster file and Markdown have a Preview of their
//! own, as do an art style (its parts and actions,
//! [`super::style_preview`]) and a keyword (the Keywords page's,
//! [`super::keyword_preview`]) and `goals.toml` (the goal settings,
//! [`super::goals_preview`]) and `set.toml` (its settings,
//! [`super::set_preview`]); any other TOML (`template.toml`,
//! `layouts/*.toml`, an old `pickorder.toml`) and plain text have only
//! their text and History, never a Preview that can't show anything.

use std::path::Path;

use card::{art_styles, goals, keywords, print_run, project};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    /// A card in `card/`.
    Card,
    /// A print run or booster file.
    Run,
    /// A style in `art styles/`.
    ArtStyle,
    /// A keyword in `keywords/`.
    Keyword,
    /// The set's `goals.toml`.
    Goals,
    /// The set's `set.toml`.
    Set,
    /// A Markdown page (lore, a README).
    Markdown,
    /// Any other TOML.
    Toml,
    /// Plain text.
    Text,
    /// A deck, a collection's `collection.toml` or its `format.toml` of the
    /// Play library, in Constructed ([`super::play`]); never told by the
    /// path alone.
    Deck,
    Collection,
    Format,
}

impl TabKind {
    pub fn of(path: &Path) -> TabKind {
        let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
        if project::is_card_file(path) {
            TabKind::Card
        } else if print_run::is_print_file(path) {
            TabKind::Run
        } else if art_styles::is_style_file(path) {
            TabKind::ArtStyle
        } else if keywords::files::is_keyword_file(path) {
            TabKind::Keyword
        } else if goals::is_goals_file(path) {
            TabKind::Goals
        } else if path.file_name().is_some_and(|name| name == project::SET_FILE) {
            TabKind::Set
        } else if ext == "md" || ext == "markdown" {
            TabKind::Markdown
        } else if ext == "toml" {
            TabKind::Toml
        } else {
            TabKind::Text
        }
    }

    /// Whether the tab has a Preview (a print run's List).
    pub fn has_preview(self) -> bool {
        !matches!(self, TabKind::Toml | TabKind::Text)
    }

    /// Whether the tab opens on its Preview: cards, runs and styles do;
    /// Markdown does unless there is nothing to show yet.
    pub fn opens_on_preview(self, text: &str) -> bool {
        match self {
            TabKind::Markdown => !text.trim().is_empty(),
            kind => kind.has_preview(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_a_set_has_a_preview_only_if_it_can_show_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
        let kind = |rel: &str| TabKind::of(&root.join(rel));
        assert_eq!(kind("card/bolt.toml"), TabKind::Card);
        assert_eq!(kind("cards/bolt.toml"), TabKind::Card);
        assert_eq!(kind("print runs/default.toml"), TabKind::Run);
        assert_eq!(kind("boosters/draft-night.toml"), TabKind::Run);
        assert_eq!(kind("art styles/classic-painterly.toml"), TabKind::ArtStyle);
        assert_eq!(kind("art styles/README.md"), TabKind::Markdown);
        assert_eq!(kind("keywords/pack.toml"), TabKind::Keyword);
        assert_eq!(kind("keywords/mechanics/pack.toml"), TabKind::Keyword);
        assert_eq!(kind("keywords/README.md"), TabKind::Markdown);
        assert_eq!(kind("lore/world.md"), TabKind::Markdown);
        assert_eq!(kind("goals.toml"), TabKind::Goals);
        assert_eq!(kind("template/goals.toml"), TabKind::Toml, "only the set folder's");
        assert_eq!(kind("set.toml"), TabKind::Set);
        for rel in ["template/template.toml", "template/layouts/m15.toml", "pickorder.toml"] {
            assert_eq!(kind(rel), TabKind::Toml, "{rel}");
            assert!(!kind(rel).has_preview() && !kind(rel).opens_on_preview("name = \"x\""), "{rel}");
        }
        // A style's reference folder holds images, not styles.
        assert_eq!(kind("art styles/references/x.toml"), TabKind::Toml);
        assert_eq!(kind("notes.txt"), TabKind::Text);
        assert!(!TabKind::Text.has_preview());
        for kind in [TabKind::Card, TabKind::Run, TabKind::ArtStyle, TabKind::Keyword, TabKind::Goals, TabKind::Set] {
            assert!(kind.has_preview() && kind.opens_on_preview(""), "{kind:?}");
        }
        assert!(TabKind::Markdown.has_preview() && !TabKind::Markdown.opens_on_preview(" \n"));
        assert!(TabKind::Markdown.opens_on_preview("# World"));
    }
}
