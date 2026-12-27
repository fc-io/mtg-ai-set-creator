//! Folders of a collection's decks, in Constructed's tree: what New Folder…,
//! renaming, dragging and Move to Archive do on the Play library, where a
//! set's tree does them on its files ([`super::super::tree_moves`]). The
//! rows, menus, fields and drags are the editor's; the changes are
//! `card::play::Library`'s, each a step in its history, and here the open
//! tabs, previews and folders follow them.

use anyhow::{Context as _, Result};
use card::play::{Moved, folder_key_of_rel, folder_of, folder_rel, is_in, rekey};

use super::super::tree_moves::OPEN_AFTER;
use super::*;

impl Workspace {
    /// The key of the folder of decks at `path`: `Modern/Aggro`, and
    /// `Modern/` for a collection's `decks/`; none in an editor.
    pub(in crate::workspace) fn folder_key_of(&self, path: &Path) -> Option<String> {
        folder_key_of_rel(&card::paths::try_rel(self.library()?.root(), path)?)
    }

    /// Opens the tree down to the deck or folder `key`.
    pub(super) fn open_folders_of(&mut self, key: &str) {
        let Some((collection, _)) = split_key(key) else { return };
        self.expanded.extend(self.collection_folders(collection));
        let Some(root) = self.library().map(|library| library.root().to_path_buf()) else { return };
        let mut folder = folder_of(key);
        while !folder.ends_with('/') {
            self.expanded.insert(root.join(folder_rel(&folder)));
            folder = folder_of(&folder);
        }
    }

    /// A card dragged from a card overview is over the row at `path`: a
    /// closed folder opens after a moment, to reach the decks in it.
    pub(super) fn card_over_row(&mut self, path: &Path, is_dir: bool, cx: &mut Context<Self>) {
        let Some(constructed) = self.constructed.as_mut().filter(|c| c.card_over.as_deref() != Some(path)) else {
            return;
        };
        constructed.card_over = Some(path.to_path_buf());
        self.open_on_hover = (is_dir && !self.expanded.contains(path)).then(|| {
            let path = path.to_path_buf();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(OPEN_AFTER).await;
                this.update(cx, |this, cx| {
                    let over = this.constructed.as_mut().and_then(|c| c.card_over.take());
                    if over.as_ref() == Some(&path) && cx.has_active_drag() {
                        this.expanded.insert(path);
                        this.refresh_tree_rows(cx);
                        cx.notify();
                    }
                })
                .ok();
            })
        });
    }

    fn folders_library(&self) -> Result<Library> {
        self.library().cloned().context("There is no Play library.")
    }

    /// New Deck… on a folder's row.
    pub(in crate::workspace) fn new_deck_in_row(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.folder_key_of(&path) {
            self.ask_new_deck(key, window, cx);
        }
    }

    /// New Folder… in the folder at `parent`: "New Folder", its name to
    /// edit.
    pub(in crate::workspace) fn new_folder_of_decks(
        &mut self,
        parent: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let parent = self.folder_key_of(parent).context("Folders are made among a collection's decks.")?;
        let key = self.folders_library()?.new_folder(&parent, "New Folder")?;
        self.open_folders_of(&key);
        self.save_session(cx);
        self.refresh_entries_from(cx);
        self.start_rename(self.root(cx).join(folder_rel(&key)), window, cx);
        Ok(())
    }

    /// Why `path`'s row can't be called `typed`.
    pub(in crate::workspace) fn library_name_error(&self, path: &Path, typed: &str) -> Option<SharedString> {
        if typed.trim().is_empty() {
            return Some("A name can't be empty".into());
        }
        // A deck's or collection's name may be any; its file is named after it.
        let key = self.folder_key_of(path)?;
        self.library()?.folder_renamed(&key, typed).err().map(|err| format!("{err:#}").into())
    }

    pub(super) fn rename_folder_of_decks(&mut self, key: &str, name: &str, cx: &mut Context<Self>) -> Result<()> {
        self.save_decks_in(key, cx);
        let moved = self.folders_library()?.rename_folder_of_decks(key, name)?;
        if moved.from != moved.to {
            self.folder_moved(&moved, cx);
        }
        Ok(())
    }

    /// The deck or folder at `from` dropped on the row of `into`: into that
    /// folder, or a collection's `decks/` when the row is the collection's or one
    /// of its files.
    pub(in crate::workspace) fn move_library_row(
        &mut self,
        from: &Path,
        into: &Path,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let into = match self.folder_key_of(into) {
            Some(key) => key,
            None => deck_key(&self.collection_of(into).context("Decks go into a collection's decks.")?, ""),
        };
        let (key, is_dir) = match (self.deck_key_of(from), self.folder_key_of(from)) {
            (Some(key), _) => (key, false),
            (None, Some(key)) => (key, true),
            _ => anyhow::bail!("Only decks and their folders move."),
        };
        match is_dir {
            true => self.save_decks_in(&key, cx),
            false => self.save_deck(&key, cx),
        }
        let name = self.deck_name(&key);
        let Some(moved) = self.folders_library()?.move_into(&key, is_dir, &into)? else { return Ok(()) };
        self.open_folders_of(&moved.to);
        if is_dir {
            self.folder_moved(&moved, cx);
        } else {
            self.deck_moved(&moved.from, &moved.to, cx);
            self.library_edited(cx);
        }
        let to = folder_of(&moved.to);
        self.tree_selected = Some(self.root(cx).join(match is_dir {
            true => folder_rel(&moved.to),
            false => card::play::deck_rel(&moved.to),
        }));
        self.notice = Some(format!("Moved {name} to {}", self.folder_name(&to)).into());
        Ok(())
    }

    /// What a folder is called: "Aggro/Red in Modern", "Modern".
    fn folder_name(&self, key: &str) -> String {
        let (collection, dir) = split_key(key).unwrap_or((key, ""));
        let collection = self.collection(collection).map_or(collection, |collection| &collection.name);
        if dir.is_empty() { collection.to_owned() } else { format!("{dir} in {collection}") }
    }

    /// Move to Archive on a folder, once asked.
    pub(in crate::workspace) fn archive_folder_of_decks(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.archive_folder_key(path, window, cx);
        self.say_error(result, cx);
    }

    fn archive_folder_key(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let key = self.folder_key_of(path).context("Only a folder of decks goes to the archive.")?;
        self.save_decks_in(&key, cx);
        let entry = self.folders_library()?.archive_folder(&key)?;
        let gone: std::collections::HashSet<PathBuf> =
            self.all_items().map(|item| item.path(cx).to_path_buf()).filter(|item| item.starts_with(path)).collect();
        gone.iter().for_each(|path| self.close_path(path, window, cx));
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.views.retain(|deck, _| !is_in(deck, &key));
        }
        self.expanded.retain(|folder| !folder.starts_with(path));
        self.save_session(cx);
        let name = split_key(&key).map_or(key.as_str(), |(_, dir)| dir);
        self.notice = Some(match entry {
            Some(_) => format!("Moved {name}/ to the archive (Decks ▸ Archive…)").into(),
            None => format!("Removed the empty folder {name}/").into(),
        });
        self.library_edited(cx);
        Ok(())
    }

    /// Saves what the open decks in the folder `key` wait to write.
    fn save_decks_in(&mut self, key: &str, cx: &mut Context<Self>) {
        for (deck, _) in self.open_deck_views() {
            if is_in(&deck, key) {
                self.save_deck(&deck, cx);
            }
        }
    }

    /// A folder was renamed or moved: its decks' previews and tabs, and the
    /// tree's open folders in it, follow.
    fn folder_moved(&mut self, moved: &Moved, cx: &mut Context<Self>) {
        for (key, _) in self.open_deck_views() {
            if is_in(&key, &moved.from) {
                self.deck_moved(&key, &rekey(&key, &moved.from, &moved.to), cx);
            }
        }
        let root = self.root(cx);
        self.tabs_moved(&root.join(folder_rel(&moved.from)), &root.join(folder_rel(&moved.to)), cx);
        self.library_edited(cx);
    }
}
