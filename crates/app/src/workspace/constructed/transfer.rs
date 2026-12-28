//! Moving and copying decks and their folders, within a collection and to
//! another: drags in the sidebar, Move to ▸ and Copy to ▸, `⌘C` and `⌘V` on
//! its rows, the question before a shared collection loses a deck, and
//! what the status bar offers after: Undo, and adding the sets the decks
//! need to the format they came to. The files are
//! [`card::play::Library::transfer`]'s; the tabs follow them here.

use anyhow::{Context as _, Result, ensure};
use card::play::{How, Moved, Transferred, folder_of, folder_rel, is_in};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use serde::{Deserialize, Serialize};

use super::*;
use crate::theme;

/// The last move or copy, for Undo.
pub(super) struct LastTransfer {
    pub(super) done: Transferred,
    /// As it was done, whatever the collections are called since.
    pub(super) first: Transferred,
    /// What was said of it: the status bar offers its buttons beside that.
    notice: SharedString,
    /// The sets its decks name that the format they came to doesn't have.
    missing: Vec<String>,
    /// That format's sets before it got those.
    pub(super) sets_before: Option<Vec<String>>,
}

impl LastTransfer {
    /// The collection `old`'s folder is `new` now.
    pub(super) fn collection_moved(&mut self, old: &str, new: &str) {
        for key in [&mut self.done.from, &mut self.done.to] {
            if let Some((folder, rest)) = split_key(key)
                && folder == old
            {
                *key = deck_key(new, rest);
            }
        }
    }
}

/// A move out of a shared collection, waiting for its answer.
pub(super) struct Leaving {
    pub(super) key: String,
    pub(super) is_dir: bool,
    pub(super) into: String,
    pub(super) decks: usize,
    pub(super) focus: FocusHandle,
    /// The agent's answer has the move ([`super::agent_run`]).
    pub(super) for_agent: bool,
}

/// A row copied with `⌘C`, on the clipboard beside its name.
#[derive(Debug, Serialize, Deserialize)]
struct CopiedRow {
    library: PathBuf,
    key: String,
    is_dir: bool,
}

/// A place Move to ▸ and Copy to ▸ list: a folder's key, and what it is called.
type Place = (String, String);

/// Whether a drag copies rather than moves: Option on a Mac, Ctrl elsewhere,
/// as their file managers have it.
pub(in crate::workspace) fn copy_held(window: &Window) -> bool {
    let held = window.modifiers();
    if cfg!(target_os = "macos") { held.alt } else { held.control }
}

impl Workspace {
    /// The deck or folder of decks at `path`: its key, and whether it is a folder.
    fn deck_or_folder(&self, path: &Path) -> Result<(String, bool)> {
        // A deck first: any path in `decks/` makes a folder's key.
        match (self.deck_key_of(path), self.folder_key_of(path)) {
            (Some(key), _) => Ok((key, false)),
            (None, Some(key)) if !key.ends_with('/') => Ok((key, true)),
            _ => anyhow::bail!("Only decks and their folders can be moved and copied."),
        }
    }

    /// The folder something put on the row at `path` goes into: that folder,
    /// a deck's own, or a collection's `decks/`.
    fn folder_for(&self, path: &Path) -> Result<String> {
        match (self.deck_key_of(path), self.folder_key_of(path)) {
            (Some(deck), _) => Ok(folder_of(&deck)),
            (None, Some(folder)) => Ok(folder),
            _ => Ok(deck_key(&self.collection_of(path).context("Decks go into a collection's decks.")?, "")),
        }
    }

    /// The deck or folder at `from` dropped on the row of `into`.
    pub(in crate::workspace) fn drop_library_row(
        &mut self,
        from: &Path,
        into: &Path,
        how: How,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = (|| {
            let (key, is_dir) = self.deck_or_folder(from)?;
            Ok((key, is_dir, self.folder_for(into)?))
        })();
        match result {
            Ok((key, is_dir, into)) => self.transfer(&key, is_dir, &into, how, window, cx),
            Err(err) => self.say_error(Err(err), cx),
        }
    }

    /// Moves or copies the deck or folder `key` into the folder `into`; asks
    /// first when others would lose it.
    pub(crate) fn transfer(
        &mut self,
        key: &str,
        is_dir: bool,
        into: &str,
        how: How,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let home = split_key(key).map_or(key, |(folder, _)| folder).to_owned();
        let leaves = how == How::Move && split_key(into).is_some_and(|(folder, _)| folder != home);
        let decks = self.library().map_or(0, |library| library.decks_in(key, is_dir).len());
        if !leaves || decks == 0 || !self.library().is_some_and(|library| library.is_shared(&home)) {
            let result = self.transfer_now(key, is_dir, into, how, cx);
            return self.say_error(result, cx);
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let leaving = Leaving { key: key.to_owned(), is_dir, into: into.to_owned(), decks, focus, for_agent: false };
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.leaving = Some(leaving);
        }
        cx.notify();
    }

    /// The question before a shared collection loses decks: its title, and
    /// what happens to the others.
    pub(super) fn leaving_words(&self) -> Option<[String; 3]> {
        let Leaving { key, is_dir, into, decks, .. } = self.constructed.as_ref()?.leaving.as_ref()?;
        let home = self.folder_name(&deck_key(split_key(key)?.0, ""));
        let (name, there) = (self.row_name(key, *is_dir), self.folder_name(into));
        let (title, them, versions) = match decks {
            1 => ("Others will lose this deck".to_owned(), "the deck", "Its"),
            n => (format!("Others will lose these {n} decks"), "the decks", "Their"),
        };
        Some([
            title,
            format!(
                "{home} is shared. If you move {name} to {there}, everyone in {home} loses {them} at the next sync. \
                 {versions} versions until now stay in {home}'s history."
            ),
            format!("If you copy instead, {home} keeps {them} too."),
        ])
    }

    /// The question answered: moved, copied, or neither.
    fn answer_leaving(&mut self, how: Option<How>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.constructed.as_mut().and_then(|c| c.leaving.take()) else { return };
        if asked.for_agent {
            // Back to the chat it came from.
            self.agent.update(cx, |agent, cx| agent.focus(window, cx));
            return self.answered_for_agent(how, window, cx);
        }
        self.tree_focus.focus(window, cx);
        let result = match how {
            Some(how) => self.transfer_now(&asked.key, asked.is_dir, &asked.into, how, cx),
            None => Ok(()),
        };
        self.say_error(result, cx);
        self.ask_for_agent(window, cx);
    }

    pub(in crate::workspace) fn render_leaving(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let [title, what, instead] = self.leaving_words()?;
        let leaving = self.constructed.as_ref()?.leaving.as_ref()?;
        let (focus, for_agent) = (leaving.focus.clone(), leaving.for_agent);
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str, how: Option<How>, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.answer_leaving(how, window, cx)))
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().child(what))
            .child(div().text_color(colors.text_muted).child(instead))
            .children(for_agent.then(|| {
                let asks = "The agent asked for this move. It can't answer for you, and waits.";
                div().text_color(colors.text_muted).child(asks)
            }));
        let buttons = div()
            .flex()
            .justify_end()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(colors.border_variant)
            .child(button("leaving-cancel", "Cancel", None, false))
            .child(button("leaving-move", "Move", Some(How::Move), false))
            .child(button("leaving-copy", "Copy", Some(How::Copy), true));
        let dialog = div()
            .track_focus(&focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let how = match event.keystroke.key.as_str() {
                    // The agent's comes unasked: an Enter may be meant for
                    // something else.
                    "enter" if !for_agent => Some(How::Copy),
                    "escape" => None,
                    _ => return,
                };
                cx.stop_propagation();
                this.answer_leaving(how, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(480.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .child(body)
            .child(buttons);
        let backdrop = div()
            .id("leaving-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(80.))
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .when(!for_agent, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.answer_leaving(None, window, cx)),
                )
            })
            .child(dialog);
        // Over the strips that resize the side panels, which are deferred too:
        // one lay over its buttons with the agent panel open.
        Some(deferred(backdrop).with_priority(2).into_any_element())
    }

    pub(super) fn row_name(&self, key: &str, is_dir: bool) -> String {
        if is_dir { format!("{}/", card::decks::base_of(key)) } else { self.deck_name(key) }
    }

    /// What a folder is called: "Aggro/Red in Modern", "Modern".
    pub(super) fn folder_name(&self, key: &str) -> String {
        let (collection, dir) = split_key(key).unwrap_or((key, ""));
        let collection = self.collection(collection).map_or(collection, |collection| &collection.name);
        if dir.is_empty() { collection.to_owned() } else { format!("{dir} in {collection}") }
    }

    fn transfer_now(&mut self, key: &str, is_dir: bool, into: &str, how: How, cx: &mut Context<Self>) -> Result<()> {
        let library = self.library().cloned().context("There is no Play library.")?;
        self.transfer_with(&library, key, is_dir, into, how, cx).map(drop)
    }

    /// Moves or copies the deck or folder `key` into the folder `into`,
    /// recorded as `library` does; the tabs, the tree and the status bar's
    /// offers follow. What it did and what to say of it; `None` when it is
    /// there already.
    pub(super) fn transfer_with(
        &mut self,
        library: &Library,
        key: &str,
        is_dir: bool,
        into: &str,
        how: How,
        cx: &mut Context<Self>,
    ) -> Result<Option<(Transferred, String)>> {
        self.save_rows(key, is_dir, cx);
        let name = self.row_name(key, is_dir);
        let done = match library.transfer(key, is_dir, into, how) {
            Ok(Some(done)) => done,
            Ok(None) => return Ok(None),
            Err(err) => {
                // It may be in both by now.
                self.library_edited(cx);
                return Err(err);
            }
        };
        self.transferred(&done, cx);
        let there = split_key(&done.to).map_or("", |(folder, _)| folder);
        let across = done.is_across();
        let missing = match across {
            true => library.sets_missing_for(&done.to, is_dir, there),
            false => Vec::new(),
        };
        let verb = if how == How::Move { "Moved" } else { "Copied" };
        let mut notice = format!("{verb} {name} to {}", self.folder_name(&folder_of(&done.to)));
        let now = self.row_name(&done.to, is_dir);
        if now != name {
            notice.push_str(&format!(" as {now}"));
        }
        if across && library.is_shared(there) {
            let shared = self.folder_name(&deck_key(there, ""));
            notice.push_str(&format!(". Everyone in {shared} will see it after the next sync"));
            if done.comments > 0 {
                let comments = crate::ui::count(done.comments, "review comment", "review comments");
                notice.push_str(&format!(", with its {comments}"));
            }
        }
        let mut said = format!("{}.", notice.trim_end_matches('.'));
        if !missing.is_empty() {
            let (place, sets) = (self.folder_name(&deck_key(there, "")), missing.join(", "));
            said.push_str(&format!(
                " The format of {place} lacks sets its cards are from ({sets}): the status bar offers to add them."
            ));
        }
        let first = done.clone();
        self.say_transfer(
            notice,
            LastTransfer { done, first: first.clone(), notice: "".into(), missing, sets_before: None },
            cx,
        );
        Ok(Some((first, said)))
    }

    fn say_transfer(&mut self, notice: String, last: LastTransfer, cx: &mut Context<Self>) {
        let notice = SharedString::from(notice);
        self.notice = Some(notice.clone());
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.transferred = Some(LastTransfer { notice, ..last });
        }
        cx.notify();
    }

    /// Saves what the open decks of the deck or folder `key` wait to write.
    fn save_rows(&mut self, key: &str, is_dir: bool, cx: &mut Context<Self>) {
        match is_dir {
            true => self.save_decks_in(key, cx),
            false => self.save_deck(key, cx),
        }
    }

    /// The tabs and the tree follow what was `done`; its row is selected.
    pub(super) fn transferred(&mut self, done: &Transferred, cx: &mut Context<Self>) {
        self.open_folders_of(&done.to);
        match (done.how, done.is_dir) {
            (How::Move, true) => self.folder_moved(&Moved { from: done.from.clone(), to: done.to.clone() }, cx),
            (How::Move, false) => {
                self.deck_moved(&done.from, &done.to, cx);
                self.library_edited(cx);
            }
            (How::Copy, _) => self.library_edited(cx),
        }
        self.tree_selected = Some(self.root(cx).join(match done.is_dir {
            true => folder_rel(&done.to),
            false => card::play::deck_rel(&done.to),
        }));
        // Its History has the move.
        self.sync_history(cx);
    }

    // ---- Undo, and the sets it needs ----

    /// Whether Undo Move or Copy has something to take back.
    pub(in crate::workspace) fn can_undo_transfer(&self) -> bool {
        let last = self.constructed.as_ref().and_then(|c| c.transferred.as_ref());
        last.is_some_and(|last| match last.done.is_dir {
            true => self.library().is_some_and(|library| library.root().join(folder_rel(&last.done.to)).is_dir()),
            false => self.deck_summary(&last.done.to).is_some(),
        })
    }

    /// Undo Move or Copy: what moved goes back, a copy to the archive.
    pub(super) fn undo_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let there = self.can_undo_transfer();
        let last = self.constructed.as_mut().and_then(|c| c.transferred.take()).filter(|_| there);
        let result = match last {
            Some(last) => self.take_transfer_back(last, window, cx),
            None => Err(anyhow::anyhow!("There is no move or copy to undo.")),
        };
        self.say_error(result, cx);
    }

    fn take_transfer_back(&mut self, last: LastTransfer, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let library = self.library().cloned().context("There is no Play library.")?;
        let LastTransfer { done, sets_before, .. } = &last;
        self.save_rows(&done.to, done.is_dir, cx);
        let there = split_key(&done.to).map_or("", |(folder, _)| folder).to_owned();
        match done.how {
            How::Copy if done.is_dir => {
                let path = self.root(cx).join(folder_rel(&done.to));
                self.archive_folder_key(&path, window, cx)?;
            }
            How::Copy => self.delete_deck(&done.to, window, cx)?,
            How::Move => match library.undo_transfer(done) {
                Ok(back) => {
                    if let Some(back) = back {
                        self.transferred(&back, cx);
                        let name = self.row_name(&back.to, back.is_dir);
                        let home = self.folder_name(&folder_of(&back.to));
                        self.notice = Some(format!("Moved {name} back to {home}").into());
                    }
                }
                Err(err) => {
                    self.library_edited(cx);
                    // To try again.
                    if let Some(constructed) = self.constructed.as_mut() {
                        constructed.transferred = Some(last);
                    }
                    return Err(err);
                }
            },
        }
        match sets_before {
            Some(before) => self.drop_unused_sets(&there, before, window, cx),
            None => Ok(()),
        }
    }

    /// The format the decks came to gets the sets they need.
    pub(super) fn add_transferred_sets(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let last =
            self.constructed.as_ref().and_then(|c| c.transferred.as_ref()).context("There is nothing to add.")?;
        let (missing, to) = (last.missing.clone(), last.done.to.clone());
        let mut folder = split_key(&to).map(|(folder, _)| folder.to_owned()).context("It is in no collection.")?;
        let before = self.collection(&folder).context("The collection is gone.")?.format.sets.clone();
        for code in &missing {
            // A collection named after its sets gets a new name with each.
            folder = self.join_collection(&folder, code, window, cx)?;
        }
        let Some(mut last) = self.constructed.as_mut().and_then(|c| c.transferred.take()) else { return Ok(()) };
        last.missing.clear();
        last.sets_before = Some(before);
        let name = self.folder_name(&deck_key(&folder, ""));
        self.say_transfer(format!("Added {} to the sets of {name}", missing.join(", ")), last, cx);
        Ok(())
    }

    /// Beside the notice of a move or copy: Undo, and the sets to add.
    pub(in crate::workspace) fn render_transfer_offers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let last = self.constructed.as_ref().and_then(|c| c.transferred.as_ref());
        let Some(last) = last.filter(|last| self.notice.as_ref() == Some(&last.notice) && self.can_undo_transfer())
        else {
            return Vec::new();
        };
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: String| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_none()
                .px_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .text_color(colors.text_accent)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child(label)
        };
        let mut out = Vec::new();
        if !last.missing.is_empty() {
            let there = split_key(&last.done.to).map_or("", |(folder, _)| folder);
            let sets = match last.missing.as_slice() {
                [one] => one.clone(),
                [one, two] => format!("{one} and {two}"),
                more => format!("{} Sets", more.len()),
            };
            let label = format!("Add {sets} to {}", self.folder_name(&deck_key(there, "")));
            out.push(
                button("transfer-add-sets", label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let result = this.add_transferred_sets(window, cx);
                        this.say_error(result, cx);
                    }))
                    .into_any_element(),
            );
        }
        out.push(
            button("transfer-undo", "Undo".into())
                .on_click(cx.listener(|this, _, window, cx| this.undo_transfer(window, cx)))
                .into_any_element(),
        );
        out
    }

    // ---- Copy and paste ----

    /// `⌘C` on the selected row: the deck or folder, to paste.
    pub(in crate::workspace) fn copy_selected_row(&mut self, cx: &mut Context<Self>) {
        let result = (|| {
            let path = self.tree_selected.clone().context("Select a deck or a folder of decks first.")?;
            let (key, is_dir) = self.deck_or_folder(&path)?;
            let (name, library) = (self.row_name(&key, is_dir), self.root(cx));
            let row = CopiedRow { library, key, is_dir };
            cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(name.clone(), row));
            let paste = crate::keys::label("secondary-v");
            self.notice = Some(format!("Copied {name}: {paste} on a folder or collection pastes it there").into());
            Ok(())
        })();
        self.say_error(result, cx);
    }

    /// `⌘V`: a copy of the row copied, in the selected row's folder.
    pub(in crate::workspace) fn paste_into_selected_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let copied = cx.read_from_clipboard().and_then(|item| match item.entries() {
            [ClipboardEntry::String(text)] => text.metadata_json::<CopiedRow>(),
            _ => None,
        });
        let result = (|| {
            let row = copied.context("Copy a deck or a folder of decks in the sidebar first.")?;
            ensure!(row.library == self.root(cx), "That was copied in another Play library.");
            let into = match (&self.tree_selected, self.active_collection(cx)) {
                (Some(path), _) => self.folder_for(path)?,
                (None, Some(folder)) => deck_key(&folder, ""),
                _ => anyhow::bail!("Select a folder or a collection to paste into."),
            };
            Ok((row, into))
        })();
        match result {
            Ok((row, into)) => self.transfer(&row.key, row.is_dir, &into, How::Copy, window, cx),
            Err(err) => self.say_error(Err(err), cx),
        }
    }

    // ---- Move to ▸ and Copy to ▸ ----

    /// Every collection's `decks/`, each with the folders in it.
    fn transfer_places(&self) -> Vec<(Place, Vec<Place>)> {
        let folders = self.library().map(Library::deck_folders).unwrap_or_default();
        let dirs = |collection: &str| -> Vec<Place> {
            let own = folders.iter().filter_map(|key| Some((key, split_key(key)?)));
            own.filter(|(_, (folder, _))| *folder == collection)
                .map(|(key, (_, dir))| (key.clone(), dir.to_owned()))
                .collect()
        };
        let place = |c: &Collection| ((deck_key(&c.folder, ""), c.name.clone()), dirs(&c.folder));
        self.collections().iter().map(place).collect()
    }
}

/// Move to ▸ and Copy to ▸ for the deck or folder `key`.
pub(super) fn transfer_menus(
    menu: PopupMenu,
    this: &WeakEntity<Workspace>,
    key: &str,
    is_dir: bool,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let places = this.upgrade().map(|this| this.read(cx).transfer_places()).unwrap_or_default();
    [("Move to", How::Move), ("Copy to", How::Copy)].into_iter().fold(menu, |menu, (label, how)| {
        let (this, key, places) = (this.clone(), key.to_owned(), places.clone());
        menu.submenu(label, window, cx, move |menu, window, cx| {
            let to = |(into, label): &Place| {
                let here = how == How::Move && folder_of(&key) == *into;
                let inside = is_dir && (*into == key || is_in(into, &key));
                let (this, key, into) = (this.clone(), key.clone(), into.clone());
                PopupMenuItem::new(label.clone()).disabled(here || inside).on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.transfer(&key, is_dir, &into, how, window, cx)).ok();
                })
            };
            places.iter().fold(menu, |menu, (collection, folders)| {
                if folders.is_empty() {
                    return menu.item(to(collection));
                }
                let top = to(&(collection.0.clone(), card::decks::DIR.to_owned()));
                let items = std::iter::once(top).chain(folders.iter().map(&to));
                let items = std::cell::RefCell::new(items.collect::<Vec<_>>());
                menu.submenu(collection.1.clone(), window, cx, move |menu, _, _| {
                    items.take().into_iter().fold(menu, PopupMenu::item)
                })
            })
        })
    })
}
