//! What Constructed's menus, its tree's right-click menus and a deck's
//! commands do: new, renamed, duplicated, moved and deleted decks and
//! collections, each through `card::play::Library` (a step of the library's
//! history), and the ways to Play Mode's other pages.

use anyhow::{Context as _, Result};
use card::decks::{Part, Slot};
use card::play::split_key;

use super::super::palette::PaletteKind;
use super::*;
use crate::palette::Palette;

actions!(
    constructed,
    [
        NewCollection,
        NewDeck,
        /// A deck list pasted from another program.
        PasteDeckList,
        /// A deck from a Cockatrice or text file.
        ImportDeck,
        UndoImport,
        /// The last deck or folder moved or copied, back.
        UndoTransfer,
        /// The deck as text, on the clipboard.
        CopyDeckList,
        /// The deck as a Cockatrice `.cod`.
        ExportDeck,
        OpenFormatCards,
        /// The collection's decks, a row each.
        OpenCollectionOverview,
        EditFormatSets,
        RenameCollection,
        DeleteCollection,
        DrawSeven,
        PlayThisDeck,
        SuggestLands,
        DuplicateDeck,
        RenameDeck,
        ArchiveDeck,
        /// Play Mode's start screen, from Constructed.
        OpenPlayStart,
        /// The constructed games.
        OpenConstructedGames,
    ]
);

/// The key context of a workspace on the Play library, beside the editor's.
pub(in crate::workspace) const CONTEXT: &str = "Constructed";

/// Constructed's own keys: New Deck and New Deck Collection where the editor has
/// New Card and New Set.
pub(in crate::workspace) fn bind_constructed_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-n", NewDeck, Some(CONTEXT)),
        KeyBinding::new("secondary-shift-n", NewCollection, Some(CONTEXT)),
        KeyBinding::new("secondary-shift-c", OpenFormatCards, Some(CONTEXT)),
        KeyBinding::new("secondary-shift-o", OpenCollectionOverview, Some(CONTEXT)),
    ]);
}

impl Workspace {
    /// Constructed's actions, in place of the set's.
    pub(in crate::workspace) fn constructed_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let el = el.on_action(cx.listener(|this, _: &OpenFilters, window, cx| this.open_filters(window, cx)));
        /// An action on the collection in the active tab.
        fn on_collection(
            this: &mut Workspace,
            cx: &mut Context<Workspace>,
            act: impl FnOnce(&mut Workspace, String, &mut Context<Workspace>),
        ) {
            match this.active_collection(cx) {
                Some(folder) => act(this, folder, cx),
                None => {
                    this.notice = Some("Open a format's cards or one of its decks first".into());
                    cx.notify();
                }
            }
        }
        /// An action on the deck in the active tab.
        fn on_deck(
            this: &mut Workspace,
            cx: &mut Context<Workspace>,
            act: impl FnOnce(&mut Workspace, String, &mut Context<Workspace>),
        ) {
            match this.active_deck(cx).and_then(|deck| deck.read(cx).key().map(str::to_owned)) {
                Some(key) => act(this, key, cx),
                None => {
                    this.notice = Some("Open a deck first".into());
                    cx.notify();
                }
            }
        }
        let el = self.expand_action(self.back_to_the_page_first(el, cx), cx);
        self.flag_actions(self.github_actions(el, cx), cx)
            .on_action(cx.listener(|this, _: &NewCollection, window, cx| this.ask_new_collection(window, cx)))
            .on_action(cx.listener(|this, _: &NewDeck, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.ask_new_deck(folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &PasteDeckList, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.ask_paste_deck(&folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &ImportDeck, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.ask_import_deck(folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &UndoImport, window, cx| this.undo_import(window, cx)))
            .on_action(cx.listener(|this, _: &UndoTransfer, window, cx| this.undo_transfer(window, cx)))
            .on_action(cx.listener(|this, _: &CopyDeckList, _, cx| {
                on_deck(this, cx, |this, key, cx| {
                    let result = this.copy_deck_list(&key, cx);
                    this.say_error(result, cx);
                })
            }))
            .on_action(cx.listener(|this, _: &ExportDeck, window, cx| {
                on_deck(this, cx, |this, key, cx| {
                    let result = this.ask_export_deck(&key, window, cx);
                    this.say_error(result, cx);
                })
            }))
            .on_action(cx.listener(|this, _: &OpenFormatCards, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.open_format_cards(&folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &OpenCollectionOverview, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.open_decks_overview(&folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &EditFormatSets, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.ask_format_sets(&folder, window, cx))
            }))
            .on_action(cx.listener(|this, _: &RenameCollection, window, cx| {
                on_collection(this, cx, |this, folder, cx| this.start_rename(this.collection_path(&folder), window, cx))
            }))
            .on_action(cx.listener(|this, _: &DeleteCollection, window, cx| {
                on_collection(this, cx, |this, folder, cx| {
                    let result = this.delete_collection(&folder, window, cx);
                    this.say_error(result, cx);
                })
            }))
            .on_action(cx.listener(|this, _: &DrawSeven, window, cx| this.draw_seven(window, cx)))
            .on_action(
                cx.listener(|this, _: &PlayThisDeck, _, cx| {
                    on_deck(this, cx, |this, key, cx| this.play_deck(&key, cx))
                }),
            )
            .on_action(cx.listener(|this, _: &SuggestLands, _, cx| {
                if let Some(deck) = this.active_deck(cx) {
                    let result = deck.update(cx, |deck, cx| deck.suggest_lands(cx));
                    this.say_error(result, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DuplicateDeck, window, cx| {
                on_deck(this, cx, |this, key, cx| this.ask_duplicate_deck(key, window, cx))
            }))
            .on_action(cx.listener(|this, _: &RenameDeck, window, cx| {
                on_deck(this, cx, |this, key, cx| {
                    if let Some(path) = this.deck_file(&key) {
                        this.start_rename(path, window, cx)
                    }
                })
            }))
            .on_action(cx.listener(|this, _: &ArchiveDeck, window, cx| {
                on_deck(this, cx, |this, key, cx| {
                    let result = this.delete_deck(&key, window, cx);
                    this.say_error(result, cx);
                })
            }))
            .on_action(cx.listener(|_, _: &OpenPlayStart, _, cx| cx.emit(ConstructedEvent::Go(PlayPage::Start))))
            .on_action(cx.listener(|_, _: &OpenPlayLimited, _, cx| cx.emit(ConstructedEvent::Go(PlayPage::Limited))))
            .on_action(cx.listener(|_, _: &OpenConstructedGames, _, cx| cx.emit(ConstructedEvent::Go(PlayPage::Games))))
    }

    /// Asks for a name with the editor's name prompt (New Creature Type…'s).
    fn ask_name(
        &mut self,
        question: String,
        text: &str,
        hint: &'static str,
        kind: PaletteKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| Palette::prompt(question, text, hint, window, cx));
        self.show_palette(view, kind, window, cx);
    }

    pub(in crate::workspace) fn ask_rename_game(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let game = self.library_or_err()?.game(id)?;
        self.ask_name(
            format!("Rename game: {}", game.display_name()),
            game.custom_name.as_deref().unwrap_or_default(),
            "Enter a game name, or leave it blank to use the matchup",
            PaletteKind::RenameGame(id.to_owned()),
            window,
            cx,
        );
        Ok(())
    }

    pub(in crate::workspace) fn rename_game(&mut self, id: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        let library = self.library_or_err()?;
        library.rename_game(id, name)?;
        let paths = HashSet::from([library.root().join(crate::game_view::file(id))]);
        self.games_changed(&paths, None, cx);
        cx.emit(ConstructedEvent::Library);
        Ok(())
    }

    /// New Deck… in the collection `folder`, or in a folder of its decks
    /// (`Modern/Aggro`).
    pub(in crate::workspace) fn ask_new_deck(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let (own, dir) = split_key(&folder).unwrap_or((&folder, ""));
        let mut place = self.collection(own).map_or_else(|| own.to_owned(), |collection| collection.name.clone());
        if !dir.is_empty() {
            place = format!("{dir} ({place})");
        }
        let hint = "A file in the collection's decks/ folder, named after the deck";
        self.ask_name(format!("New deck in {place}: its name?"), "", hint, PaletteKind::NewDeck(folder), window, cx);
    }

    pub(in crate::workspace) fn ask_duplicate_deck(
        &mut self,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = format!("{} copy", card::decks::without_ending(&self.deck_name(&key)));
        let hint = "The copy goes beside the deck, in its folder";
        self.ask_name(
            "Duplicate deck: the copy's name?".into(),
            &name,
            hint,
            PaletteKind::DuplicateDeck(key),
            window,
            cx,
        );
    }

    /// Draw Seven: a sample hand, in the deck's Preview.
    pub(in crate::workspace) fn draw_seven(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_card_tab().cloned() else { return };
        let Some(deck) = tab.read(cx).deck().cloned() else { return };
        tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Preview, window, cx));
        deck.update(cx, |deck, cx| {
            deck.draw_seven();
            cx.notify();
        });
        self.focus_active_tab(window, cx);
    }

    /// Saves what an open deck's preview waits to write.
    pub(super) fn save_deck(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(view) = self.open_deck_view(key) {
            view.update(cx, |view, cx| view.save_now(cx));
        }
    }

    fn library_or_err(&self) -> Result<Library> {
        self.library().cloned().context("There is no Play library.")
    }

    /// Adds `cards`, a copy of each, to their sections of the deck `deck`, in
    /// one step: through its preview when it is open, else to its file,
    /// committed.
    pub(crate) fn add_to_deck(&mut self, deck: &str, cards: &[(Part, Slot)], cx: &mut Context<Self>) -> Result<()> {
        let Some((first, card)) = cards.first() else { return Ok(()) };
        if let Some(view) = self.open_deck_view(deck) {
            view.update(cx, |view, cx| view.add_cards(cards, cx))?;
        } else {
            let library = self.library_or_err()?;
            let mut file = library.deck(deck)?;
            let folder = split_key(deck).map(|(folder, _)| folder).unwrap_or_default();
            // To place them: the cards of an overview of the collection, if open.
            let pool = self.all_items().find_map(|item| match item {
                TabItem::FormatCards(view) if view.read(cx).folder() == folder => Some(view.read(cx).cards()),
                _ => None,
            });
            let before = file.cards();
            crate::deck_view::add_each(&mut file, cards, [None; 3], &pool.unwrap_or_default())?;
            library.save_deck_and_commit(deck, &file)?;
            if let Some(constructed) = self.constructed.as_mut() {
                constructed.steps.entry(deck.to_owned()).or_default().borrow_mut().did(before, file.cards());
            }
            self.library_edited(cx);
        }
        let what = match (cards, card) {
            ([_], Slot::Card(key)) => key.clone(),
            ([_], Slot::Basic(index)) => card::decks::basic_name(*index).to_owned(),
            _ => format!("{} cards", cards.len()),
        };
        let name = self.deck_name(deck);
        self.notice = Some(match cards.iter().all(|(part, _)| part == first) {
            true => format!("Added {what} to {name} ({}).", first.title()).into(),
            false => format!("Added {what} to {name}.").into(),
        });
        cx.notify();
        Ok(())
    }

    /// A new deck called `name` in the collection in `folder`, or in a folder
    /// of its decks (`Modern/Aggro`), opened.
    pub(crate) fn new_deck(
        &mut self,
        folder: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let (collection, dir) = split_key(folder).unwrap_or((folder, ""));
        let key = self.library_or_err()?.new_deck_in(collection, dir, name)?;
        self.open_folders_of(&key);
        self.library_edited(cx);
        self.open_deck(&key, window, cx);
        Ok(key)
    }

    /// A copy of the deck `key` called `name`, opened.
    pub(crate) fn duplicate_deck(
        &mut self,
        key: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        self.save_deck(key, cx);
        let copy = self.library_or_err()?.duplicate_deck(key, name)?;
        self.library_edited(cx);
        self.open_deck(&copy, window, cx);
        Ok(copy)
    }

    /// Renames a deck (its file follows its name); its tabs follow.
    pub(crate) fn rename_deck(&mut self, key: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        self.save_deck(key, cx);
        let new = self.library_or_err()?.rename_deck(key, name)?;
        self.deck_moved(key, &new, cx);
        self.library_edited(cx);
        Ok(())
    }

    /// Moves a deck to the library's archive; its tabs close.
    pub(crate) fn delete_deck(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.save_deck(key, cx);
        let name = self.deck_name(key);
        let library = self.library_or_err()?;
        let with = match library.deck_thread(key).len() {
            0 => String::new(),
            n => format!(" with its {}", crate::ui::count(n, "review comment", "review comments")),
        };
        library.delete_deck(key)?;
        if let Some(path) = self.deck_file(key) {
            self.close_path(&path, window, cx);
        }
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.views.remove(key);
        }
        self.notice = Some(format!("Moved {name}{with} to the archive (Decks ▸ Archive…)").into());
        self.library_edited(cx);
        Ok(())
    }

    /// Play This Deck: from its preview when it is open.
    pub(crate) fn play_deck(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.open_deck_view(key) {
            Some(view) => {
                let result = view.update(cx, |view, cx| view.play(cx));
                self.say_error(result, cx);
            }
            None => cx.emit(ConstructedEvent::Play(key.to_owned(), None)),
        }
    }

    /// A new collection of `codes`, called `name` or after its sets, its cards
    /// opened.
    pub(crate) fn new_collection(
        &mut self,
        codes: &[String],
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let collection = self.library_or_err()?.new_collection(codes, name)?;
        self.expanded.extend(self.collection_folders(&collection.folder));
        self.library_edited(cx);
        self.open_format_cards(&collection.folder, window, cx);
        Ok(collection.folder)
    }

    /// Writes what a collection's open decks and its `format.toml` tabs wait
    /// to write.
    fn save_collection(&mut self, folder: &str, cx: &mut Context<Self>) {
        let dir = self.collection_path(folder);
        let tabs = self.all_items().filter_map(TabItem::as_card);
        let tabs: Vec<_> = tabs.filter(|tab| tab.read(cx).path().starts_with(&dir)).cloned().collect();
        for tab in tabs {
            tab.update(cx, |tab, cx| tab.write_now(cx));
        }
    }

    /// After the collection `old` was written as the one in `new`: everything
    /// on it follows, its `format.toml` tabs too.
    pub(super) fn collection_written(&mut self, old: &str, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.collection_moved(old, new, cx);
        let dir = self.collection_path(new);
        let tabs = self.all_items().filter_map(TabItem::as_card);
        let tabs: Vec<_> = tabs.filter(|tab| tab.read(cx).path().parent() == Some(dir.as_path())).cloned().collect();
        for tab in tabs {
            tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
        }
    }

    /// Renames a collection, and its folder; its tabs follow.
    pub(crate) fn rename_collection(
        &mut self,
        folder: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.save_collection(folder, cx);
        let collection = self.library_or_err()?.rename_collection(folder, name)?;
        self.collection_written(folder, &collection.folder, window, cx);
        if collection.name != name.trim() && collection.name.starts_with(name.trim()) {
            let (now, name) = (&collection.name, name.trim());
            self.notice = Some(format!("Another collection is called {name}, so this one is {now}").into());
        }
        Ok(())
    }

    /// Gives a collection other sets (its folder may follow its name); its folder now.
    pub(crate) fn set_format_sets(
        &mut self,
        folder: &str,
        codes: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        self.save_collection(folder, cx);
        let collection = self.library_or_err()?.set_format_sets(folder, codes)?;
        self.collection_written(folder, &collection.folder, window, cx);
        Ok(collection.folder)
    }

    /// Deletes a collection: its decks go to the archive, its tabs close.
    pub(crate) fn delete_collection(
        &mut self,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.save_collection(folder, cx);
        let name = self.collection(folder).map_or(folder.to_owned(), |f| f.name.clone());
        let dir = self.collection_path(folder);
        let shared = card::history::is_shared(&dir);
        self.library_or_err()?.delete_collection(folder)?;
        let paths: std::collections::HashSet<PathBuf> =
            self.all_items().map(|item| item.path(cx).to_path_buf()).filter(|path| path.starts_with(&dir)).collect();
        for path in paths {
            self.close_path(&path, window, cx);
        }
        self.expanded.retain(|path| !path.starts_with(&dir));
        self.notice = Some(match shared {
            false => format!("Deleted the collection {name}: its decks are in the archive").into(),
            true => format!(
                "Deleted the collection {name} on this computer: its decks are in the archive, and GitHub's copy stays as \
                 it is"
            )
            .into(),
        });
        self.library_edited(cx);
        Ok(())
    }

    /// Restore, in the Archive tab: puts a deck, or a folder of them, back, and opens it.
    pub(in crate::workspace) fn restore_deck(
        &mut self,
        id: &str,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let restored = self.library_or_err()?.restore(id)?;
        restored.keys.iter().for_each(|key| self.open_folders_of(key));
        self.library_edited(cx);
        self.notice = Some(format!("Restored {}", restored.name).into());
        if let Some(key) = restored.keys.first().filter(|_| open) {
            self.open_deck(key, window, cx);
        }
        Ok(())
    }

    /// The name typed for `path`'s row: a deck's or a collection's.
    pub(in crate::workspace) fn rename_library_row(
        &mut self,
        path: &Path,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        anyhow::ensure!(!name.trim().is_empty(), "A name can't be empty");
        if let Some(key) = self.deck_key_of(path) {
            return if self.deck_name(&key) == name.trim() { Ok(()) } else { self.rename_deck(&key, name, cx) };
        }
        if let Some(key) = self.folder_key_of(path) {
            return self.rename_folder_of_decks(&key, name, cx);
        }
        let folder = self.collection_of(path).context("Only decks, their folders and collections can be renamed.")?;
        if self.collection(&folder).is_some_and(|collection| collection.name == name.trim()) {
            return Ok(());
        }
        self.rename_collection(&folder, name, window, cx)
    }
}
