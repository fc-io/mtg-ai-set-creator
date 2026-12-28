//! Decks from and to other programs, in Constructed: Paste Deck List… and
//! Import Deck… (the dialog is [`crate::deck_import`]), Undo Import, Copy
//! Deck List and Export to Cockatrice…. A deck list's file dropped on a
//! folder of the tree is imported into it.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, ensure};
use card::cockatrice_ids::{self, SetIds};
use card::deck_list::export;

use super::*;
use crate::deck_import::{DeckImport, ImportEvent, Made, read_file};

/// The deck imported last, for Undo Import.
pub(super) struct Imported {
    key: String,
    /// The format's sets before it got the deck's too.
    sets_before: Option<Vec<String>>,
}

/// The files a deck list is dropped as.
const EXTENSIONS: [&str; 4] = ["cod", "txt", "dec", "mwdeck"];

/// A deck to write: its cards by key, their sets and those sets' folders by
/// code.
struct ToWrite {
    deck: card::decks::DeckFile,
    cards: BTreeMap<String, card::Card>,
    sets: BTreeMap<String, card::SetMeta>,
    roots: BTreeMap<String, PathBuf>,
}

/// Whether `path` is named as a deck list's file.
pub(in crate::workspace) fn is_deck_list(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    EXTENSIONS.contains(&extension.as_str())
}

impl Workspace {
    /// Opens the import into `folder`: a collection's folder, or a folder of
    /// its decks (`Modern/Aggro`). Pasted, or `file`'s.
    fn show_import(
        &mut self,
        folder: &str,
        file: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let (own, dir) = split_key(folder).unwrap_or((folder, ""));
        let collection = self.collection(own).cloned().context("Pick a collection for the deck first.")?;
        ensure!(collection.format.error.is_none(), "Fix the collection's format.toml first.");
        let library = self.library().cloned().context("There is no Play library.")?;
        let file = match file {
            Some(path) => Some((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), read_file(path)?)),
            None => None,
        };
        let dir = dir.trim_end_matches('/').to_owned();
        let dialog = cx.new(|cx| DeckImport::new(library, collection, dir, file, window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this, _, event: &ImportEvent, window, cx| match event {
                ImportEvent::Create(made) => this.make_imported(made, window, cx),
                ImportEvent::FindSets(wanted) => {
                    let folder = this.import_dialog().map(|import| import.read(cx).collection_folder().to_owned());
                    this.show_magic_sets(folder, None, wanted.clone(), window, cx);
                }
                ImportEvent::Dismiss => this.close_import(window, cx),
            },
        ));
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.import = Some(dialog);
        }
        self.notice = None;
        cx.notify();
        Ok(())
    }

    fn close_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.import = None;
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// The import's dialog, over the window.
    pub(in crate::workspace) fn import_dialog(&self) -> Option<Entity<DeckImport>> {
        self.constructed.as_ref()?.import.clone()
    }

    /// Create Deck: the collection gets the sets the deck needs, then the deck.
    /// Either it is made, or the dialog says why and stays.
    fn make_imported(&mut self, made: &Made, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.imported_deck(made, window, cx);
        match result {
            Ok((key, sets_before)) => self.deck_imported(&key, sets_before, &made.notes, window, cx),
            Err(err) => {
                if let Some(import) = self.import_dialog() {
                    import.update(cx, |import, cx| import.failed(format!("{err:#}"), cx));
                }
            }
        }
    }

    /// The new deck's key, and the format's sets from before when it got
    /// others.
    fn imported_deck(
        &mut self,
        made: &Made,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(String, Option<Vec<String>>)> {
        let library = self.library().cloned().context("There is no Play library.")?;
        let before = library.collection(&made.collection)?.format.sets;
        let mut folder = made.collection.clone();
        for code in &made.sets {
            folder = self.join_collection(&folder, code, window, cx)?;
        }
        if folder != made.collection
            && let (Some(import), Some(collection)) = (self.import_dialog(), self.collection(&folder).cloned())
        {
            // Should the deck not be made, the dialog goes on with it.
            import.update(cx, |import, cx| import.set_collection(collection, window, cx));
        }
        let (key, _) = library.new_deck_from_in(&folder, &made.dir, &made.name, &made.deck)?;
        Ok((key, (!made.sets.is_empty()).then_some(before)))
    }

    fn deck_imported(
        &mut self,
        key: &str,
        sets_before: Option<Vec<String>>,
        left_out: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_import(window, cx);
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.imported = Some(Imported { key: key.to_owned(), sets_before });
        }
        // Sets still on their way are for this deck now.
        self.magic_sets_wait_for(key);
        self.open_folders_of(key);
        self.library_edited(cx);
        self.open_deck(key, window, cx);
        let name = key.rsplit('/').next().unwrap_or(key);
        let mut notice = format!("Imported {name}. Decks ▸ Undo Import takes it back.");
        for line in left_out.iter().take(3) {
            notice.push_str(&format!(" {line}"));
        }
        self.notice = Some(notice.into());
        cx.notify();
    }

    /// Paste Deck List…, into `folder` (as [`Self::show_import`]).
    pub(crate) fn ask_paste_deck(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.show_import(folder, None, window, cx);
        self.say_error(result, cx);
    }

    /// Import Deck…: asks for the file.
    pub(in crate::workspace) fn ask_import_deck(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.import_deck_file(&folder, &file, window, cx)).ok();
        })
        .detach();
    }

    /// Shows the import of the deck list `file` into `folder`.
    pub(crate) fn import_deck_file(&mut self, folder: &str, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.show_import(folder, Some(file), window, cx);
        self.say_error(result, cx);
    }

    pub(in crate::workspace) fn paste_deck_in_row(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.folder_key_of(&path) {
            self.ask_paste_deck(&key, window, cx);
        }
    }

    pub(in crate::workspace) fn import_deck_in_row(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.folder_key_of(&path) {
            self.ask_import_deck(key, window, cx);
        }
    }

    /// Files from the desktop dropped on the row at `row`: the deck list
    /// among them, into that folder (a deck's own; a collection's `decks/`).
    pub(super) fn drop_files_on_row(
        &mut self,
        row: &Path,
        files: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A deck first: a folder's key is made from any path in `decks/`.
        let folder = match (self.deck_key_of(row), self.folder_key_of(row)) {
            (Some(deck), _) => Some(card::play::folder_of(&deck)),
            (None, Some(key)) => Some(key),
            (None, None) => self.collection_of(row),
        };
        let lists: Vec<&PathBuf> = files.iter().filter(|file| is_deck_list(file)).collect();
        match (folder, lists.as_slice()) {
            (Some(folder), [file]) => self.import_deck_file(&folder, file, window, cx),
            (_, []) => self.say_error(Err(anyhow::anyhow!("Only deck lists (.cod, .txt) can be dropped here.")), cx),
            _ => self.say_error(Err(anyhow::anyhow!("Drop one deck list at a time.")), cx),
        }
    }

    /// The deck Undo Import would take back.
    pub(in crate::workspace) fn can_undo_import(&self) -> bool {
        let imported = self.constructed.as_ref().and_then(|c| c.imported.as_ref());
        imported.is_some_and(|imported| self.deck_summary(&imported.key).is_some())
    }

    /// Undo Import: the deck imported last goes to the archive.
    pub(super) fn undo_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let there = self.can_undo_import();
        let imported = self.constructed.as_mut().and_then(|c| c.imported.take()).filter(|_| there);
        let result = match imported {
            Some(imported) => self.take_back(&imported, window, cx),
            None => Err(anyhow::anyhow!("There is no import to undo.")),
        };
        self.say_error(result, cx);
    }

    fn take_back(&mut self, imported: &Imported, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.delete_deck(&imported.key, window, cx)?;
        let (Some(before), Some((folder, _))) = (&imported.sets_before, split_key(&imported.key)) else {
            return Ok(());
        };
        self.drop_unused_sets(folder, before, window, cx)
    }

    /// Takes the sets the collection in `folder` got since it had `before`
    /// off its format again, but those a deck of it uses.
    pub(super) fn drop_unused_sets(
        &mut self,
        folder: &str,
        before: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let library = self.library().cloned().context("There is no Play library.")?;
        let collection = library.collection(folder)?;
        let used: Vec<String> = card::decks::stems(&library.collection_dir(folder))
            .iter()
            .filter_map(|stem| library.deck(&deck_key(folder, stem)).ok())
            .flat_map(|deck| crate::deck_view::deck_codes(&deck))
            .collect();
        let keep: Vec<String> = collection
            .format
            .sets
            .iter()
            .filter(|code| before.contains(code) || used.contains(code))
            .cloned()
            .collect();
        if keep != collection.format.sets && !keep.is_empty() {
            self.set_format_sets(folder, &keep, window, cx)?;
        }
        Ok(())
    }

    /// The deck `key` to write, with the edits of its preview.
    fn deck_to_write(&mut self, key: &str, cx: &mut Context<Self>) -> Result<ToWrite> {
        self.save_deck(key, cx);
        let library = self.library().cloned().context("There is no Play library.")?;
        let deck = library.deck(key)?;
        let (sets, _) = library.sets();
        let codes = crate::deck_view::deck_codes(&deck);
        let pool = card::play::Pool::load_unstamped(&sets, &codes);
        let roots: BTreeMap<String, PathBuf> = sets.roots_of(&codes).into_iter().collect();
        let metas = roots.iter();
        let metas =
            metas.filter_map(|(code, root)| Some((code.clone(), card::project::load_set(root).ok()?))).collect();
        Ok(ToWrite { deck, cards: pool.cards, sets: metas, roots })
    }

    /// What an export says it left out, after `done`.
    fn say_exported(&mut self, done: String, left_out: &[String], cx: &mut Context<Self>) {
        let mut notice = done;
        if !left_out.is_empty() {
            notice.push_str(&format!(" Left out: {}", left_out.join(" ")));
        }
        self.notice = Some(notice.into());
        cx.notify();
    }

    /// Copy Deck List: the deck as text, on the clipboard.
    pub(crate) fn copy_deck_list(&mut self, key: &str, cx: &mut Context<Self>) -> Result<()> {
        let from = self.deck_to_write(key, cx)?;
        let list = export::to_text(&from.deck, &from.cards, &from.sets);
        ensure!(!list.text.is_empty(), "That deck has no cards to copy.");
        cx.write_to_clipboard(ClipboardItem::new_string(list.text));
        let mut done = format!("Copied {} as a deck list.", self.deck_name(key));
        if !list.may_miss.is_empty() {
            const SHOWN: usize = 5;
            let mut names = list.may_miss.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("; ");
            if list.may_miss.len() > SHOWN {
                names.push_str(&format!("; and {} more", list.may_miss.len() - SHOWN));
            }
            done.push_str(&format!(
                " Cockatrice may not find these cards in a pasted list: {names}. Export to Cockatrice (.cod) works for them."
            ));
        }
        self.say_exported(done, &list.left_out, cx);
        Ok(())
    }

    /// Export to Cockatrice (.cod)…: asks where to.
    pub(crate) fn ask_export_deck(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let from = self.deck_to_write(key, cx)?;
        let ids = from.roots.iter().filter_map(|(code, root)| Some((code.clone(), SetIds::of(root)?))).collect();
        let deck = export::to_cod(&from.deck, &from.cards, &from.sets, &ids);
        let to_export = sets_to_export(&from, &deck);
        let dir = dirs_home();
        let file = format!("{}.cod", key.rsplit('/').next().unwrap_or("deck"));
        let picked = cx.prompt_for_new_path(&dir, Some(&file));
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = picked.await.ok().and_then(Result::ok).flatten() else { return };
            this.update(cx, |this, cx| {
                let result = card::project::atomic_write(&path, &deck.text)
                    .with_context(|| format!("Can't write {}", path.display()));
                match result {
                    // slash-ok: a real path, shown as it is.
                    Ok(()) => {
                        this.say_exported(format!("Exported to {}.{to_export}", path.display()), &deck.left_out, cx)
                    }
                    Err(err) => this.say_error(Err(err), cx),
                }
            })
            .ok();
        })
        .detach();
        Ok(())
    }
}

/// What to do first for Cockatrice to show the printings of `deck`: export
/// those of its sets whose export hasn't their IDs. Nothing if all have.
fn sets_to_export(from: &ToWrite, deck: &export::Export) -> String {
    let missing = deck.uuids.iter().filter_map(|(code, uuids)| {
        let (root, set) = (from.roots.get(code)?, from.sets.get(code)?);
        let name = if set.name.trim().is_empty() { code.as_str() } else { set.name.trim() };
        (!cockatrice_ids::exported(root, set, uuids.iter())).then_some(name)
    });
    let missing: Vec<&str> = missing.collect();
    if missing.is_empty() {
        return String::new();
    }
    format!(
        " For Cockatrice to show the right printings, export {} to Cockatrice too, and load that there.",
        missing.join(", ")
    )
}

/// Where a save panel starts: the person's home folder.
fn dirs_home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}
