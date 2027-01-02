//! Magic sets in a workspace, the set editor's or Constructed's: Add Magic
//! Set…, and in Constructed Find Sets With This Card… for the cards a deck
//! has only the names of. The dialog is [`crate::magic_set::dialog`]; the
//! downloads are the app's ([`crate::magic_set::jobs`]).
//!
//! A set that was asked for a collection is a set of its own in the sets
//! folder; when it is here, the collection lists its code, and the deck's
//! cards with only a name that it has become its cards. Nothing of the set
//! goes into the collection's folder.

use std::path::Path;

use anyhow::{Context as _, Result};
use card::deck_list::{Catalog, Found};
use card::decks::Slot;
use card::magic_set::cover::Wanted;
use card::play::{Collections, split_key};
use gpui_kit::*;

use super::*;
use crate::magic_set::dialog::{MagicSetEvent, MagicSets};
use crate::magic_set::jobs::{Added, Complete, jobs};
use crate::magic_set::{Own, here, own_sets};

actions!(
    workspace,
    [
        /// A set of real Magic cards, from Scryfall.
        AddMagicSet,
        /// The sets that have the cards the deck has only the names of.
        FindMissingCards,
    ]
);

/// What a set asked for is wanted for, once it is here.
#[derive(Clone, Debug, PartialEq)]
struct Waiting {
    /// Its code at Scryfall.
    scryfall: String,
    /// The collection it joins, and the deck whose names it fills in.
    collection: String,
    deck: Option<String>,
}

/// A workspace's part in adding Magic sets.
#[derive(Default)]
pub(super) struct Magic {
    pub(super) repair: Option<std::sync::Arc<crate::magic_set::repair::Review>>,
    pub(super) inventory: Option<(std::path::PathBuf, String)>,
    pub(super) verifying: Option<Task<()>>,
    dialog: Option<Entity<MagicSets>>,
    waiting: Vec<Waiting>,
    /// Whether it hears of sets that come.
    listening: bool,
    /// What the status bar last said of them.
    status: Option<String>,
}

/// What is said of a set whose art is still to come.
fn cards_added(name: &str) -> String {
    format!("The cards of {name} are added, its art is downloading.")
}

impl Workspace {
    /// The sets this window knows are on the computer.
    pub(super) fn own_sets(&self) -> Vec<Own> {
        let recent = crate::recent::RecentSets::load().sets.into_iter().map(|set| set.path);
        let known = self.constructed.iter().flat_map(|c| c.sets.list().iter().map(|set| set.path.clone()));
        own_sets(recent.chain(known).collect::<Vec<_>>())
    }

    /// Add Magic Set…: every set; into the active collection in Constructed.
    pub(super) fn add_magic_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let collection = if self.is_constructed() { self.active_collection(cx) } else { None };
        self.show_magic_sets(collection, None, Vec::new(), window, cx);
    }

    /// Find Sets With This Card…, or Find Missing Cards…: the sets that
    /// have `wanted`, for the deck `deck` (or the import) of `collection`.
    pub(super) fn show_magic_sets(
        &mut self,
        collection: Option<String>,
        deck: Option<String>,
        wanted: Vec<Wanted>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.listen_for_magic_sets(window, cx);
        let name =
            collection.as_deref().and_then(|folder| self.collection(folder)).map(|collection| collection.name.clone());
        let own = self.own_sets();
        let dialog = cx.new(|cx| MagicSets::new(name, wanted, own, window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this, _, event: &MagicSetEvent, window, cx| {
                match event {
                    MagicSetEvent::Dismiss => this.close_magic_sets(window, cx),
                    MagicSetEvent::Chosen(_) | MagicSetEvent::Download(_) => {}
                    MagicSetEvent::Learned(said) => {
                        if let Some(import) = this.import_dialog() {
                            import.update(cx, |import, cx| import.learned(said, cx));
                        }
                    }
                    MagicSetEvent::Open(root) => {
                        this.close_magic_sets(window, cx);
                        this.switch_to(root.clone(), window, cx);
                    }
                    MagicSetEvent::Wanted(codes) => {
                        if let Some(collection) = &collection {
                            this.magic.waiting.extend(codes.iter().map(|code| Waiting {
                                scryfall: code.clone(),
                                collection: collection.clone(),
                                deck: deck.clone(),
                            }));
                        }
                        // Those here already join at once, with no download.
                        let own = this.own_sets();
                        for set in codes.iter().filter_map(|code| here(&own, code)) {
                            let scryfall = set.scryfall.clone().unwrap_or_default();
                            let result = this.magic_set_joins(&scryfall, set, window, cx);
                            this.magic_said(result, cx);
                        }
                    }
                }
            },
        ));
        self.magic.dialog = Some(dialog);
        cx.notify();
    }

    /// Hears of sets that come, from the first time one may.
    fn listen_for_magic_sets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.magic.listening {
            self.magic.listening = true;
            let jobs = jobs(cx);
            self._subscriptions.push(cx.subscribe_in(&jobs, window, |this, _, added: &Added, window, cx| {
                this.magic_set_added(added, window, cx);
            }));
            self._subscriptions.push(cx.subscribe(&jobs, |this, _, Complete(name, missing): &Complete, cx| {
                // The rest of what was said of it stays.
                let done = match missing {
                    0 => format!("Added {name}."),
                    n => format!("Added {name}; {} couldn't be downloaded.", crate::ui::count(*n, "image", "images")),
                };
                if let Some(said) = this.notice.as_ref().filter(|said| said.contains(&cards_added(name))) {
                    this.notice = Some(said.replace(&cards_added(name), &done).into());
                    cx.notify();
                }
            }));
            // Its progress, in the status bar: drawn again when it says
            // something new, not at every tick of the downloads.
            self._subscriptions.push(cx.observe(&jobs, |this, _, cx| {
                let status = crate::magic_set::jobs::status(cx);
                if status != this.magic.status {
                    this.magic.status = status;
                    cx.notify();
                }
            }));
        }
    }

    /// The picker of a format's sets: of the collection `editing`, or a new one.
    pub(super) fn show_set_picker(
        &mut self,
        editing: Option<String>,
        chosen: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.listen_for_magic_sets(window, cx);
        let own = self.own_sets();
        // Every set on this computer can be picked.
        if let Some(library) = self.library().cloned() {
            let new = own.iter().filter(|set| {
                let known = self.constructed.iter().flat_map(|c| c.sets.list().iter());
                !known.into_iter().any(|have| card::platform::canonical_or_same(&have.path) == set.path)
            });
            let new: Vec<Own> = new.cloned().collect();
            if new.iter().filter(|set| library.know_set(&set.path, &set.name, &set.code).is_ok()).count() > 0 {
                self.library_edited(cx);
            }
        }
        let yours = self.sets_to_pick(editing.as_deref());
        let title = match editing.as_deref().and_then(|folder| self.collection(folder)) {
            Some(collection) => format!("Edit the Sets of {}", collection.name),
            None => "New Deck Collection".to_owned(),
        };
        let named = editing.is_none().then(|| Collections { list: self.collections().to_vec() });
        let official =
            editing.as_deref().and_then(|folder| self.collection(folder)).and_then(|c| c.format.official.clone());
        let dialog = cx.new(|cx| {
            let mut dialog = MagicSets::choose(title, editing, yours, chosen, own, window, cx);
            dialog.restore_format(official, window, cx);
            if let Some(others) = named {
                dialog.ask_name(others, window, cx);
            }
            dialog
        });
        self._subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this, dialog, event: &MagicSetEvent, window, cx| {
                match event {
                    MagicSetEvent::Dismiss => this.close_magic_sets(window, cx),
                    MagicSetEvent::Download(sets) => this.download_magic_sets(sets.clone(), window, cx),
                    MagicSetEvent::Chosen(chosen) => match this.sets_chosen(chosen, window, cx) {
                        Ok(()) => this.close_magic_sets(window, cx),
                        // Still there, to try again.
                        Err(err) => dialog.update(cx, |dialog, cx| dialog.failed(format!("{err:#}"), cx)),
                    },
                    MagicSetEvent::Wanted(_) | MagicSetEvent::Learned(_) | MagicSetEvent::Open(_) => {}
                }
            },
        ));
        self.magic.dialog = Some(dialog);
        cx.notify();
    }

    /// Downloads sets a collection lists already: each its code at Scryfall,
    /// the one it is to have here, and its name.
    pub(super) fn download_magic_sets(
        &mut self,
        sets: Vec<(String, String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.listen_for_magic_sets(window, cx);
        jobs(cx).update(cx, |jobs, cx| {
            for (scryfall, code, name) in sets {
                let info = card::magic_set::scryfall::SetInfo { code: scryfall, name, ..Default::default() };
                jobs.add(info, code, cx);
            }
        });
        cx.notify();
    }

    pub(super) fn close_magic_sets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.magic.dialog = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn magic_dialog(&self) -> Option<Entity<MagicSets>> {
        self.magic.dialog.clone()
    }

    fn magic_said(&mut self, result: Result<String>, cx: &mut Context<Self>) {
        self.notice = Some(result.unwrap_or_else(|err| format!("{err:#}")).into());
        cx.notify();
    }

    /// A download has all of its set's cards.
    fn magic_set_added(&mut self, added: &Added, window: &mut Window, cx: &mut Context<Self>) {
        let own = Own {
            path: added.root.clone(),
            name: added.name.clone(),
            code: added.code.clone(),
            scryfall: Some(added.scryfall.clone()),
        };
        let mut result = self.magic_set_joins(&added.scryfall, &own, window, cx);
        if added.update {
            result = result.map(|_| match added.notes.len() {
                0 => format!("{} has no new cards.", added.name),
                n => format!("Added {} to {}.", crate::ui::count(n, "new card", "new cards"), added.name),
            });
            return self.magic_said(result, cx);
        }
        if let (Ok(said), false) = (&mut result, added.notes.is_empty()) {
            said.push_str(&format!(
                " {} of a kind the app has no frame for: {}.",
                crate::ui::count(added.notes.len(), "card is", "cards are"),
                added.notes.iter().take(3).cloned().collect::<Vec<_>>().join("; ")
            ));
        }
        // In Constructed the picker lists it once the library is read again
        // ([`Self::set_came`]), not at each set of an import.
        let refresh = !self.is_constructed() || result.is_err();
        self.magic_said(result, cx);
        if refresh {
            self.refresh_magic_dialog(cx);
        }
    }

    /// The picker, if open, lists the sets on this computer as they are now.
    pub(super) fn refresh_magic_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.magic.dialog.clone() {
            let own = self.own_sets();
            let editing = dialog.read(cx).editing().map(str::to_owned);
            let yours = self.sets_to_pick(editing.as_deref());
            dialog.update(cx, |dialog, cx| dialog.set_own(own, yours, cx));
        }
    }

    /// The set `own` is here: Play Mode knows it, the collections that waited
    /// for it list it, and the decks have its cards for their names.
    fn magic_set_joins(
        &mut self,
        scryfall: &str,
        own: &Own,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        // Its art may still be on its way: said until it is there.
        let mut said = match crate::magic_set::download::left(&own.path).is_empty() {
            true => format!("Added {}.", own.name),
            false if crate::magic_set::download::was_cut_short(&own.path) => cards_added(&own.name),
            false => format!("Added {}. Use Get Its Art to download images.", own.name),
        };
        let Some(library) = self.library().cloned() else { return Ok(said) };
        // Committed with the others that come, read again in the
        // background: an import goes on with its next set.
        let code = library.know_set_uncommitted(&own.path, &own.name, &own.code)?;
        self.commit_sets_soon(cx);
        self.set_came(cx);
        let (mine, rest) = std::mem::take(&mut self.magic.waiting).into_iter().partition(|w| w.scryfall == scryfall);
        self.magic.waiting = rest;
        let mine: Vec<Waiting> = mine;
        for waiting in mine {
            // The import that asked is still open: it has the set as one of
            // the collection's, which gets it when the deck is made.
            let import = self
                .import_dialog()
                .filter(|import| waiting.deck.is_none() && import.read(cx).collection_folder() == waiting.collection);
            if let Some(import) = import {
                import.update(cx, |import, cx| import.add_set(&code, window, cx));
                continue;
            }
            let folder = self.join_collection(&waiting.collection, &code, window, cx)?;
            let name = self.collection(&folder).map_or_else(|| folder.clone(), |collection| collection.name.clone());
            said.push_str(&format!(" It is one of the sets of {name}."));
            if let Some(deck) = &waiting.deck {
                let key = match split_key(deck) {
                    Some((_, stem)) => card::play::deck_key(&folder, stem),
                    None => deck.clone(),
                };
                let linked = self.fill_names(&key, &code, cx)?;
                if linked > 0 {
                    said.push_str(&format!(" {} now its cards.", crate::ui::count(linked, "name is", "names are")));
                }
            }
        }
        Ok(said)
    }

    /// The sets the import asked for that aren't here yet are for the deck
    /// it became.
    pub(super) fn magic_sets_wait_for(&mut self, key: &str) {
        let Some((collection, _)) = split_key(key) else { return };
        for waiting in self.magic.waiting.iter_mut().filter(|waiting| waiting.deck.is_none()) {
            (waiting.collection, waiting.deck) = (collection.to_owned(), Some(key.to_owned()));
        }
    }

    /// Lists the set `code` among the collection's; its folder now, as a collection
    /// named after its sets is renamed.
    pub(super) fn join_collection(
        &mut self,
        folder: &str,
        code: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let collection = self.collection(folder).cloned().context("The collection is gone.")?;
        if collection.format.sets.iter().any(|set| set == code) {
            return Ok(collection.folder);
        }
        let codes: Vec<String> = collection.format.sets.iter().cloned().chain([code.to_owned()]).collect();
        let now = self.set_format_sets(folder, &codes, window, cx)?;
        if now == folder {
            return Ok(now);
        }
        // The others that wait follow it.
        for waiting in self.magic.waiting.iter_mut().filter(|waiting| waiting.collection == folder) {
            waiting.collection = now.clone();
            if let Some((_, stem)) = waiting.deck.as_deref().and_then(split_key) {
                waiting.deck = Some(card::play::deck_key(&now, stem));
            }
        }
        Ok(now)
    }

    /// Makes the deck's cards with only a name that the set `code` has its
    /// cards; how many names.
    fn fill_names(&mut self, key: &str, code: &str, cx: &mut Context<Self>) -> Result<usize> {
        let library = self.library().cloned().context("There is no Play library.")?;
        let (sets, _) = library.sets();
        let pool = card::play::Pool::load_unstamped(&sets, &[code.to_owned()]);
        let metas = sets.roots_of(&[code.to_owned()]).into_iter();
        let metas = metas.filter_map(|(code, root)| Some((code, card::project::load_set(&root).ok()?))).collect();
        let catalog = Catalog::new(&pool.cards, &metas);
        let link = |deck: &mut card::decks::DeckFile| {
            let mut linked = 0;
            for (key, found) in card::deck_list::matches_now(deck, &catalog) {
                if let Found::Card(card) = found {
                    deck.link_name(&key, &Slot::Card(card));
                    linked += 1;
                }
            }
            linked
        };
        if let Some(view) = self.open_deck_view(key) {
            return view.update(cx, |view, cx| {
                let mut linked = 0;
                view.edit(cx, |deck, _| {
                    linked = link(deck);
                    Ok(())
                })?;
                view.save_now(cx);
                Ok(linked)
            });
        }
        let mut deck = library.deck(key)?;
        let linked = link(&mut deck);
        if linked > 0 {
            library.save_deck_and_commit(key, &deck)?;
            self.library_edited(cx);
        }
        Ok(linked)
    }

    /// Find Missing Cards…: for the active deck's names.
    pub(super) fn find_missing_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_deck(cx) else {
            self.notice = Some("Open a deck first".into());
            return cx.notify();
        };
        let names = view.read(cx).names_only();
        if names.is_empty() {
            self.notice = Some("Every card of this deck is in a set.".into());
            return cx.notify();
        }
        self.find_sets_with(&view, names, window, cx);
    }

    /// The sets that have `names`, for the deck shown in `view`.
    pub(super) fn find_sets_with(
        &mut self,
        view: &Entity<crate::deck_view::DeckView>,
        names: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = view.read(cx).key().map(str::to_owned) else { return };
        let collection = split_key(&key).map(|(folder, _)| folder.to_owned());
        let wanted = names.into_iter().map(|name| Wanted { name, set: None }).collect();
        self.show_magic_sets(collection, Some(key), wanted, window, cx);
    }

    /// Art of Magic sets under a name its card doesn't find, renamed, in the
    /// background.
    pub(super) fn mend_magic_art(&mut self, roots: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let source = jobs(cx).read(cx).source();
        cx.background_spawn(async move {
            for root in &roots {
                crate::magic_set::download::mend_art_names(root);
            }
            crate::magic_set::symbol::backfill(&*source, &roots);
        })
        .detach();
    }

    /// Goes on with the art of the set just opened, when it was cut short.
    pub(super) fn resume_magic_art(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.check_original(cx);
        self.mend_magic_art(vec![root.to_path_buf()], cx);
        if crate::magic_set::download::was_cut_short(root) {
            jobs(cx).update(cx, |jobs, cx| jobs.resume(root, cx));
        }
    }

    /// The names of the Magic sets among those of the collection in `root`.
    pub(super) fn magic_sets_of(&self, root: &Path) -> Vec<String> {
        let Some(constructed) = &self.constructed else { return Vec::new() };
        let collection = constructed
            .collections
            .iter()
            .find(|collection| constructed.library.collection_dir(&collection.folder) == root);
        let sets = collection
            .into_iter()
            .flat_map(|collection| collection.format.sets.iter())
            .filter_map(|code| constructed.sets.get(code));
        sets.filter(|set| card::magic_set::is_real(&set.path)).map(|set| set.name.clone()).collect()
    }

    /// Why the open set can't be shared, when Share is clicked.
    pub(super) fn say_not_shareable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = "This set can't be shared on GitHub";
        let said = window.prompt(PromptLevel::Info, title, Some(card::magic_set::NOT_SHAREABLE), &["OK"], cx);
        cx.spawn(async move |_, _| {
            said.await.ok();
        })
        .detach();
    }

    /// The Magic set `scryfall` that a collection from someone else calls
    /// `code`: to add from Scryfall.
    pub(super) fn add_named_magic_set(
        &mut self,
        scryfall: &str,
        code: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_magic_sets(None, None, Vec::new(), window, cx);
        if let Some(dialog) = self.magic.dialog.clone() {
            dialog.update(cx, |dialog, cx| dialog.preselect(scryfall, code, cx));
        }
    }
}
