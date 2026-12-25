//! Art styles in the workspace (`docs/art-styles.md`): the Create New Art
//! Style page ([`crate::art_style_creator`], Set ▸ Create New Art Style…),
//! Set ▸ Copy Default Art Styles into Set, "Draw all art in this style…"
//! and "Apply to the N cards in the filter" a style file's Preview asks
//! for, and the style menus' list
//! ([`crate::card_tab::ArtStyleChoices`], on the window's
//! [`Project`](crate::project::Project)), read again when `art styles/`
//! or `set.toml` changes.

use std::path::Path;

use gpui_kit::*;

use super::*;
use crate::art_style_creator::{ArtStyleCreator, ArtStyleCreatorEvent};
use crate::art_styles_view::ArtStylesEvent;
use crate::card_tab::ArtStyleChoices;

actions!(workspace, [OpenArtStyles, CopyDefaultArtStyles, WriteArtStyleFromLore]);

impl Workspace {
    /// Shows the Create New Art Style page, opening it if it isn't open.
    pub(super) fn open_art_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.all_items().any(|tab| matches!(tab, TabItem::ArtStyles(_))) {
            self.show_existing(|tab, _| matches!(tab, TabItem::ArtStyles(_)), window, cx);
            return;
        }
        let item = self.new_art_styles(window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_art_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|_| ArtStyleCreator::new(&root));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &ArtStyleCreatorEvent, window, cx| {
                this.run_art_style_creator_event(event, window, cx);
            },
        ));
        TabItem::ArtStyles(view)
    }

    /// Does what the Create New Art Style page asks: a new style file is
    /// committed and opened on its TOML, the cursor in the field to fill.
    pub(super) fn run_art_style_creator_event(
        &mut self,
        event: &ArtStyleCreatorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ArtStyleCreatorEvent::Created { path, history, field } => {
                self.commit_history(Some(history.clone()), cx);
                self.refresh_entries_from(cx);
                self.open_path(path.clone(), window, cx);
                if let Some(tab) = self.active_card_tab().filter(|tab| tab.read(cx).path() == path).cloned() {
                    tab.update(cx, |tab, cx| {
                        tab.set_view(crate::card_tab::CardView::Toml, window, cx);
                        tab.cursor_in_value(field, window, cx);
                    });
                }
                cx.notify();
            }
            ArtStyleCreatorEvent::Open(path) => self.open_path(path.clone(), window, cx),
            ArtStyleCreatorEvent::WriteFromLore => self.write_art_style_from_lore(window, cx),
        }
    }

    /// Renames the style file at `path` to `name` (as a style id: lowercase,
    /// dashes) in its folder; its id changes with it, so the cards and
    /// `set.toml` that use the style follow ([`Self::relocate`]).
    pub(super) fn rename_art_style_file(
        &mut self,
        path: &Path,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = name.trim();
        let id = card::art_styles::slug(name.strip_suffix(".toml").unwrap_or(name));
        let to = path.with_file_name(format!("{id}.toml"));
        if to == path {
            return;
        }
        let in_top = path.parent() == Some(card::folders::art_styles_dir(&self.root(cx)).as_path());
        if to.exists() {
            self.notice = Some(format!("Couldn't rename: {id}.toml already exists").into());
        } else if in_top && card::art_styles::is_builtin(&id) {
            // A file with a built-in's id replaces that style on every card using it.
            self.notice = Some(format!("Couldn't rename: {id} is a built-in style's id").into());
        } else {
            self.relocate(path.to_path_buf(), to, "Rename", window, cx);
            return;
        }
        cx.notify();
    }

    /// Duplicate on a style file in the tree: a copy beside it,
    /// `<id>-2.toml` named "<Name> copy" ([`card::art_styles::duplicate`]),
    /// opened as card Duplicate opens its copy; one history commit.
    pub(super) fn duplicate_art_style_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        match card::art_styles::duplicate(&root, &card::art_styles::id_of(&path)) {
            Ok(copy) => {
                let (from, to) = (card::paths::rel(&root, &path), card::paths::rel(&root, &copy));
                self.commit_history(Some(format!("Duplicate {from} as {to}")), cx);
                self.refresh_entries_from(cx);
                self.open_path(copy, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't duplicate: {err:#}").into()),
        }
        cx.notify();
    }

    /// Does what a style file's Preview asks.
    pub(super) fn run_art_styles_event(&mut self, event: &ArtStylesEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ArtStylesEvent::Open(path) => self.open_path(path.clone(), window, cx),
            ArtStylesEvent::DrawAll(style) => self.open_style_batch(Some(style.clone()), cx),
            ArtStylesEvent::Progress(action) => self.progress_action(*action, window, cx),
            ArtStylesEvent::ApplyToFiltered(style) => self.apply_style_to_filtered(style, window, cx),
        }
    }

    /// The cards the Preview's "Apply to the N cards in the filter" sets
    /// the style on: the card filter's, every card while it is empty; and
    /// whether a filter is on.
    pub fn style_apply_cards(&self, cx: &App) -> (Vec<PathBuf>, bool) {
        let filter = self.filters.read(cx).filter();
        (self.search.shown_cards(filter), !filter.active_groups().is_empty())
    }

    /// Sets `style` as the `art_style` of every card the filter shows as
    /// it is pressed (the card's own, which its faces follow unless they
    /// set theirs), leaving out those that have it; nothing is drawn. One
    /// history step, undone in one.
    pub(super) fn apply_style_to_filtered(&mut self, style: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (cards, _) = self.style_apply_cards(cx);
        let root = self.root(cx);
        let name = card::art_styles::find(&root, style).map_or_else(|| style.to_string(), |e| e.label().to_string());
        let (mut changed, mut failed) = (0, None);
        for path in &cards {
            let tab = self.card_tab_for(path, cx);
            // Never a style alone over a card that couldn't be read.
            let text = match self.text_to_change(path, cx) {
                Ok(Some(text)) => text,
                Ok(None) => continue,
                Err(err) => {
                    failed = Some(format!("Couldn't set the style: {err:#}"));
                    continue;
                }
            };
            let has = card::Card::from_toml(&text).is_ok_and(|card| card.art_style.as_deref() == Some(style));
            if has {
                continue;
            }
            let written = card::art_styles::set_card_style(&text, 0, Some(style)).and_then(|new| match &tab {
                Some(tab) => {
                    tab.update(cx, |tab, cx| {
                        tab.set_text(&new, window, cx);
                        tab.write_now(cx);
                    });
                    Ok(())
                }
                None => files::atomic_write(path, &new).map_err(anyhow::Error::from),
            });
            match written {
                Ok(()) => changed += 1,
                Err(err) => {
                    let rel = card::paths::rel(&root, path);
                    failed = Some(format!("Couldn't set the style of {rel}: {err:#}"));
                }
            }
        }
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        if changed == 0 {
            self.notice = Some(
                match (failed, cards.len()) {
                    (Some(failed), _) => failed,
                    (None, 0) => "No cards in the filter".to_string(),
                    (None, n) => format!("All {n} card{} already use {name}", plural(n)),
                }
                .into(),
            );
        } else {
            let skipped = cards.len() - changed;
            self.commit_history(Some(format!("Apply art style {name} to {changed} card{}", plural(changed))), cx);
            self.refresh_entries_from(cx);
            self.notice = Some(
                match skipped {
                    _ if failed.is_some() => failed.unwrap_or_default(),
                    0 => format!("{name} is the art style of {changed} card{} now", plural(changed)),
                    n => {
                        format!("{name} is the art style of {changed} card{} now ({n} had it already)", plural(changed))
                    }
                }
                .into(),
            );
        }
        cx.notify();
    }

    /// Asks the agent for a new style from the set's lore and cards (a
    /// `create_art_style` action, through the review list).
    pub(super) fn write_art_style_from_lore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // AI prompt: lore-actions
        self.ask_lore(crate::agent::art_style::FROM_LORE_PROMPT, window, cx);
    }

    /// Copies the built-in styles into `art styles/`, never over a file.
    pub(super) fn copy_default_art_styles(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        self.notice = Some(match card::art_styles::copy_default(&root) {
            Ok(written) if written.is_empty() => "art styles/ already has every built-in style".into(),
            Ok(written) => format!("Copied {} files of the built-in art styles into art styles/", written.len()).into(),
            Err(err) => format!("Couldn't copy the art styles: {err}").into(),
        });
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// Reads the style menus' list again.
    pub(super) fn refresh_art_style_choices(&self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let choices = ArtStyleChoices::read(&root);
        self.project.update(cx, |project, _| project.art_styles = choices);
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                tab.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// Whether `paths` touch the styles: `art styles/` or `set.toml`.
    pub(super) fn styles_changed(&self, paths: &HashSet<PathBuf>, cx: &App) -> bool {
        let root = self.root(cx);
        let dir = card::folders::art_styles_dir(&root);
        paths.iter().any(|path| path.starts_with(&dir) || *path == root.join(files::SET_FILE))
    }
}
