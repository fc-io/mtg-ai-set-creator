//! Art styles in the workspace (`docs/art-styles.md`): the Art Styles tab
//! ([`crate::art_styles_view`], Set ▸ Art Styles…), Set ▸ Copy Default
//! Art Styles into Set, the test image and "Draw All Art in a Style…"
//! the tab asks for, and the style menus' list
//! ([`crate::card_tab::ArtStyleChoices`]), read again when `art styles/`
//! or `set.toml` changes.

use std::path::Path;

use gpui_kit::*;

use super::*;
use crate::art_styles_view::{ArtStylesEvent, ArtStylesView};
use crate::card_tab::{ArtStyleChoices, TabKind};

actions!(workspace, [OpenArtStyles, CopyDefaultArtStyles, WriteArtStyleFromLore]);

impl Workspace {
    /// Shows the Art Styles tab, opening it if it isn't open.
    pub(super) fn open_art_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.style_card(cx);
        let open = self.all_items().find_map(|tab| match tab {
            TabItem::ArtStyles(view) => Some(view.clone()),
            _ => None,
        });
        if let Some(view) = open {
            view.update(cx, |view, cx| view.set_card(card, cx));
            self.show_existing(|tab, _| matches!(tab, TabItem::ArtStyles(_)), window, cx);
            return;
        }
        let item = self.new_art_styles(window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_art_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let card = self.style_card(cx);
        let takes = self.art_backend.takes_references();
        let view = cx.new(|_| ArtStylesView::new(&root, card, takes));
        let workspace = cx.entity();
        view.update(cx, |view, cx| view.watch(&workspace, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, view, event: &ArtStylesEvent, window, cx| {
            let card = this.style_card(cx).or_else(|| view.read(cx).card());
            this.run_art_styles_event(event, card, window, cx);
        }));
        TabItem::ArtStyles(view)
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

    /// Does what the Art Styles tab, or a style file's Preview, asks;
    /// `card` is the card a test image is for.
    pub(super) fn run_art_styles_event(
        &mut self,
        event: &ArtStylesEvent,
        card: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ArtStylesEvent::Open(path) => self.open_path(path.clone(), window, cx),
            ArtStylesEvent::CopyDefaults => self.copy_default_art_styles(cx),
            ArtStylesEvent::DrawAll(style) => self.open_style_batch(Some(style.clone()), cx),
            ArtStylesEvent::Progress(action) => self.progress_action(*action, window, cx),
            ArtStylesEvent::WriteFromLore => self.write_art_style_from_lore(window, cx),
            ArtStylesEvent::DrawTest(style) => self.draw_style_test(card, style, window, cx),
        }
    }

    /// Gives a style file's tab, when it is shown, the card its test
    /// image is for: `previous`, the card tab shown before it, else the
    /// first card tab.
    pub(super) fn give_style_card(&self, previous: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(tab) = self.active_card_tab().filter(|tab| tab.read(cx).kind() == TabKind::ArtStyle).cloned() else {
            return;
        };
        let card = previous.or_else(|| self.style_card(cx));
        tab.update(cx, |tab, cx| tab.set_style_card(card, cx));
    }

    /// The card a test image is for: the active card tab's, else the
    /// first card tab's.
    pub(super) fn style_card(&self, cx: &App) -> Option<PathBuf> {
        let is_card = |path: &std::path::Path| card::project::is_card_file(path);
        let active = self.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf()).filter(|p| is_card(p));
        active.or_else(|| {
            self.all_items().find_map(|tab| match tab {
                TabItem::Card(tab) => Some(tab.read(cx).path().to_path_buf()).filter(|p| is_card(p)),
                _ => None,
            })
        })
    }

    /// One version of `card`'s art in `style`, kept as a version only.
    fn draw_style_test(&mut self, card: Option<PathBuf>, style: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = card else {
            self.notice = Some("Open a card to draw a test image".into());
            cx.notify();
            return;
        };
        let options =
            super::art_jobs::ArtOptions { style: Some(style.to_string()), adopt: crate::art::batch::Adopt::Never };
        self.notice = Some(match self.generate_face_art_with(&card, 0, 1, options, window, cx) {
            Ok(_) => format!(
                "Drawing {} in {style}: it arrives as a new art version, not shown",
                card.file_stem().unwrap_or_default().to_string_lossy()
            )
            .into(),
            Err(err) => format!("{err:#}").into(),
        });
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
        cx.set_global(ArtStyleChoices::read(&root));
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
