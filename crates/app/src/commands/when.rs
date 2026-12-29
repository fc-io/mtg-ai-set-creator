//! When a command applies: what the active tab is ([`Scope`]).

/// When a command applies: the palette leaves out the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    /// The active tab is a card file.
    Card,
    /// The active tab is a card file or, in Constructed, a deck or a
    /// `format.toml`: a file with a Preview and its TOML.
    Views,
    /// The active tab is a card file or a deck, whose Preview has a sidebar,
    /// or one of Limited's events.
    Sidebar,
    /// The set still has the older `cards/` or `art/` folder.
    LegacyFolders,
    /// Never in the palette: a menu item only (the palette itself).
    MenuOnly,
}

/// What the palette and the menus know of the active tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub card: bool,
    /// In Constructed: a deck.
    pub deck: bool,
    /// In Constructed: a deck's Preview.
    pub deck_preview: bool,
    /// In Constructed: a `collection.toml` or a `format.toml`.
    pub collection_file: bool,
    /// In Constructed: there is a collection to act on (the active tab's, or
    /// the only one).
    pub collection: bool,
    /// In Constructed: Undo Import has a deck to take back.
    pub imported: bool,
    /// In Constructed: Undo Move or Copy has something to take back.
    pub transferred: bool,
    pub legacy_folders: bool,
    /// In Limited: there is a set to act on (the active tab's, the tree's
    /// selected one or the only one).
    pub limited_set: bool,
    /// In Limited: what the active tab's event allows.
    pub event: crate::draft_view::EventCan,
}

impl When {
    pub fn applies(self, scope: Scope) -> bool {
        match self {
            When::Always => true,
            When::Card => scope.card,
            When::Views => scope.card || scope.deck || scope.collection_file,
            When::Sidebar => scope.card || scope.deck || scope.event.is_event(),
            When::LegacyFolders => scope.legacy_folders,
            When::MenuOnly => false,
        }
    }
}
