//! What the menus and the palette know of this window
//! ([`crate::commands::MenuState`]): the active tab, the card in it, the
//! GitHub account and whether the set is shared. Drawing sends it to the
//! menus ([`crate::menus::update`]), which are built again when it
//! changes; what needs the disk is kept in [`MenuFacts`], read again when
//! the set opens, its files change or a sync finishes.

use card::print_run;

use super::*;
use crate::commands::{MenuState, Scope};

/// What the menus know of the set from its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MenuFacts {
    has_runs: bool,
    legacy_folders: bool,
    sample_copy: bool,
    magic_set: bool,
}

impl Workspace {
    /// Reads the set's folder again for the menus (a few directory reads).
    pub(super) fn refresh_menu_facts(&mut self, cx: &App) {
        let root = self.root(cx);
        self.menu_facts = MenuFacts {
            has_runs: !print_run::all_paths(&root).is_empty(),
            legacy_folders: card::folders::has_legacy_folders(&root),
            magic_set: card::magic_set::is_real(&root),
            sample_copy: sync::sample::local_copy(&crate::project::sets_dir()).is_some(),
        };
    }

    /// The window as the menus and the palette see it.
    pub(super) fn menu_state(&self, cx: &App) -> MenuState {
        let tab = self.active_card_tab().map(|tab| tab.read(cx));
        let card = tab.is_some_and(|tab| tab.is_card());
        let account = crate::github::account::get(cx);
        let sync = self.sync_root(cx).map_or(&self.sync, |root| self.sync_of(&root));
        MenuState {
            draft_fullscreen: None,
            constructed: self.is_constructed().then_some(self.fullscreen),
            limited: (self.kind() == WorkspaceKind::Limited).then_some(self.fullscreen),
            scope: Scope {
                card,
                deck: tab.is_some_and(|tab| tab.deck().is_some()),
                deck_preview: self.previewed_deck(cx).is_some(),
                collection_file: tab.is_some_and(|tab| {
                    matches!(tab.kind(), crate::card_tab::TabKind::Collection | crate::card_tab::TabKind::Format)
                }),
                limited_set: self.active_limited_set(cx).is_some_and(|set| !set.missing),
                event: self.active_event(cx).map(|event| event.read(cx).event_can()).unwrap_or_default(),
                collection: self.is_constructed() && self.active_collection(cx).is_some(),
                imported: self.can_undo_import(),
                transferred: self.can_undo_transfer(),
                legacy_folders: self.menu_facts.legacy_folders,
            },
            card: match tab {
                Some(tab) if card => tab.menu_facts(cx),
                // Of a deck, only its flag: Clear Flag.
                Some(tab) => crate::commands::CardFacts { flagged: tab.is_flagged(cx), ..Default::default() },
                None => Default::default(),
            },
            github_user: account.signed_in.then(|| account.user.map(|user| user.login).unwrap_or_default()),
            remote: sync.remote.clone(),
            github_copy: sync.copy.is_some(),
            conflicts: sync.status.conflicts > 0,
            magic_set: self.menu_facts.magic_set,
            has_runs: self.menu_facts.has_runs,
            sample_copy: self.menu_facts.sample_copy,
            lore_page: tab.is_some_and(|tab| card::lore::is_page(&self.root(cx), tab.path())),
            zoom: crate::zoom::percent(cx),
            updates: crate::updates::active(),
            language: Some(&self.project.read(cx).set.language)
                .filter(|language| !card::lang::is_english(language))
                .map(|language| card::lang::english_name(language)),
            names_in_english: crate::card_names::in_english(),
            ai_off: crate::ai_gate::off(cx),
        }
    }

    /// Sends this window's state to the menus, if it is the active one.
    pub(super) fn push_menu_state(&mut self, window: &Window, cx: &mut App) {
        self.fullscreen = window.is_fullscreen();
        if window.is_window_active() {
            let state = self.menu_state(cx);
            crate::menus::update(state, cx);
        }
    }
}
