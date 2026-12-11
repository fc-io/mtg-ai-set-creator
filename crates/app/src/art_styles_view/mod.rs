//! The Art Styles tab (Set ▸ Art Styles…, `docs/art-styles.md`): every
//! style the set can use ([`card::art_styles::list`]), the built-ins and
//! the set's own, edited ones marked; the set's default picked here
//! (`set.toml`'s `art_style`); a style's parts shown, its TOML opened to
//! edit, a new style made (blank or a copy), an edited built-in reset; a
//! test image for the open card and "Draw all art in this style…", which
//! the workspace runs ([`ArtStylesEvent`]). It reads the folder again
//! when files change ([`ArtStylesView::files_changed`]).
//!
//! A style file's tab shows its Preview with the same view on that one
//! style ([`ArtStylesView::for_file`]): just the detail, following the
//! editor's text rather than the folder.
//!
//! Both follow the workspace's art batch ([`ArtStylesView::watch`]): while
//! one draws in the style shown, "Draw all art in this style…" is a
//! spinner and Cancel, and a strip under the style's name shows the batch
//! ([`crate::art_progress`], as the set page does); a batch in another
//! style, or the cards without art, shows there too, labelled.

mod render;

use std::path::{Path, PathBuf};

use card::art_styles::{self, ArtStyle, StyleEntry};
use card::project::{self as files, SET_FILE};
use gpui_kit::*;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/art-styles";

/// What the workspace does for the tab.
#[derive(Clone, Debug, PartialEq)]
pub enum ArtStylesEvent {
    /// Opens a file (a style's TOML) in a tab.
    Open(PathBuf),
    /// Draws one version of the open card's art in this style, not shown.
    DrawTest(String),
    /// Asks to draw every card's art in this style, as new versions.
    DrawAll(String),
    /// Cancel, Retry failed, Details or ✕ on the art batch's strip.
    Progress(crate::set_overview::ProgressAction),
    /// Copies the built-in styles into the set (never over a file).
    CopyDefaults,
    /// Asks the agent for a new style from the lore.
    WriteFromLore,
}

impl EventEmitter<ArtStylesEvent> for ArtStylesView {}

pub struct ArtStylesView {
    root: PathBuf,
    path: PathBuf,
    styles: Vec<StyleEntry>,
    /// `set.toml`'s `art_style`, as written.
    set_style: String,
    /// The style shown on the right.
    selected: String,
    /// The card a test image is for: the card tab active before this one.
    card: Option<PathBuf>,
    /// Whether the art backend shows models reference images.
    takes_references: bool,
    /// The last thing done or gone wrong, under the buttons.
    message: Option<SharedString>,
    scroll: ScrollHandle,
    /// A style file's Preview: the one style its tab gives
    /// ([`Self::set_entry`]), no list.
    single: bool,
    /// The workspace, whose art batch the view shows.
    workspace: Option<WeakEntity<crate::workspace::Workspace>>,
    _watch: Option<Subscription>,
}

impl ArtStylesView {
    pub fn new(root: &Path, card: Option<PathBuf>, takes_references: bool) -> Self {
        let mut view = Self {
            root: root.to_path_buf(),
            path: root.join(TAB_FILE),
            styles: Vec::new(),
            set_style: String::new(),
            selected: String::new(),
            card,
            takes_references,
            message: None,
            scroll: ScrollHandle::new(),
            single: false,
            workspace: None,
            _watch: None,
        };
        view.reload();
        view.selected = view.default_id().unwrap_or(art_styles::DEFAULT_ID).to_string();
        view
    }

    /// The view a style file's tab shows as its Preview: `entry` only.
    pub fn for_file(root: &Path, entry: StyleEntry, set_style: String) -> Self {
        Self {
            root: root.to_path_buf(),
            path: entry.path.clone().unwrap_or_default(),
            selected: entry.id.clone(),
            styles: vec![entry],
            set_style,
            card: None,
            takes_references: true,
            message: None,
            scroll: ScrollHandle::new(),
            single: true,
            workspace: None,
            _watch: None,
        }
    }

    /// Follows `workspace`'s art batch: redraws as it moves on.
    pub fn watch(&mut self, workspace: &Entity<crate::workspace::Workspace>, cx: &mut Context<Self>) {
        self.workspace = Some(workspace.downgrade());
        self._watch = Some(cx.observe(workspace, |_, _, cx| cx.notify()));
    }

    /// The strip's title over the style shown, and whether its "Draw all
    /// art in this style…" is a spinner.
    #[cfg(test)]
    pub fn shown_progress(&self, cx: &App) -> Option<(String, bool)> {
        let art = self.art_progress(cx)?;
        Some((art.title(Some(&self.selected)), art.draws_in(&self.selected)))
    }

    /// The workspace's art batch, running or finished and not dismissed.
    fn art_progress(&self, cx: &App) -> Option<crate::art_progress::ArtProgress> {
        self.workspace.as_ref()?.upgrade()?.read(cx).art_progress()
    }

    /// Shows `entry` (the style file's text as last parsed) and the set's
    /// `art_style`, in a style file's Preview.
    pub fn set_entry(&mut self, entry: &StyleEntry, set_style: &str, cx: &mut Context<Self>) {
        if self.styles.first() == Some(entry) && self.set_style == set_style {
            return;
        }
        self.selected = entry.id.clone();
        self.styles = vec![entry.clone()];
        self.set_style = set_style.to_string();
        cx.notify();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn reload(&mut self) {
        self.set_style = card::project::load_set(&self.root).map(|set| set.art_style).unwrap_or_default();
        if self.single {
            return;
        }
        self.styles = art_styles::list(&self.root);
        if !self.styles.iter().any(|entry| entry.id == self.selected) {
            self.selected = self.default_id().unwrap_or(art_styles::DEFAULT_ID).to_string();
        }
    }

    /// Reads the styles again when a file in `art styles/` or `set.toml`
    /// changed.
    pub fn files_changed(&mut self, paths: &std::collections::HashSet<PathBuf>, cx: &mut Context<Self>) {
        let dir = card::folders::art_styles_dir(&self.root);
        if paths.iter().any(|path| path.starts_with(&dir) || *path == self.root.join(SET_FILE)) {
            self.reload();
            cx.notify();
        }
    }

    /// The card a test image is drawn for.
    pub fn set_card(&mut self, card: Option<PathBuf>, cx: &mut Context<Self>) {
        if card.is_some() && card != self.card {
            self.card = card;
            cx.notify();
        }
    }

    pub fn card(&self) -> Option<PathBuf> {
        self.card.clone()
    }

    pub fn set_takes_references(&mut self, takes: bool) {
        self.takes_references = takes;
    }

    /// The set's default style id: `art_style` if it names a style, the
    /// built-in default if it is empty, `None` for text.
    fn default_id(&self) -> Option<&str> {
        let style = self.set_style.trim();
        if style.is_empty() {
            return Some(art_styles::DEFAULT_ID);
        }
        self.styles.iter().find(|entry| entry.id == style).map(|entry| entry.id.as_str())
    }

    fn selected_entry(&self) -> Option<&StyleEntry> {
        self.styles.iter().find(|entry| entry.id == self.selected)
    }

    fn select(&mut self, id: &str, cx: &mut Context<Self>) {
        self.selected = id.to_string();
        self.message = None;
        cx.notify();
    }

    /// Makes `id` the set's default (`art_style` in `set.toml`). A set
    /// whose `art_style` was text keeps it in the message, to copy.
    fn make_default(&mut self, id: &str, cx: &mut Context<Self>) {
        let path = self.root.join(SET_FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let old = self.set_style.trim().to_string();
        let result = files::atomic_write(&path, &files::set_string_field(&text, "art_style", id));
        self.message = Some(match result {
            Ok(()) if !old.is_empty() && self.default_id().is_none() => {
                format!("Default: {id}. set.toml's old art_style text was: {old}").into()
            }
            Ok(()) => format!("The set's art is now drawn in {id} by default").into(),
            Err(err) => format!("Couldn't write set.toml: {err}").into(),
        });
        self.reload();
        cx.notify();
    }

    /// Opens style `id`'s file, first writing the built-in into the set
    /// when it has no file of its own.
    fn edit(&mut self, id: &str, cx: &mut Context<Self>) {
        let path = card::folders::art_styles_dir(&self.root).join(format!("{id}.toml"));
        if !path.exists() {
            let Some(text) = art_styles::builtin_text(id) else { return };
            if let Err(err) = files::atomic_write(&path, text) {
                self.message = Some(format!("Couldn't write {}: {err}", path.display()).into());
                cx.notify();
                return;
            }
        }
        cx.emit(ArtStylesEvent::Open(path));
    }

    /// A new style file: a copy of `from` beside it
    /// ([`art_styles::duplicate`]), or a blank one; opened to edit.
    fn new_style(&mut self, from: Option<&str>, cx: &mut Context<Self>) {
        let written = match from {
            Some(id) => art_styles::duplicate(&self.root, id),
            None => {
                let style = ArtStyle {
                    name: "New style".into(),
                    description: "One line about the look.".into(),
                    prompt: "The medium and technique, the light, the palette, the era and the mood.".into(),
                    avoid: "What the picture must not have.".into(),
                    ..Default::default()
                };
                let id = art_styles::free_id(&self.root, &style.name);
                let path = card::folders::art_styles_dir(&self.root).join(format!("{id}.toml"));
                files::atomic_write(&path, &style.to_toml()).map(|()| path).map_err(Into::into)
            }
        };
        match written {
            Ok(path) => {
                self.reload();
                if !self.single {
                    self.selected = art_styles::id_of(&path);
                }
                cx.emit(ArtStylesEvent::Open(path));
            }
            Err(err) => self.message = Some(format!("Couldn't write the style: {err:#}").into()),
        }
        cx.notify();
    }

    fn reset(&mut self, id: &str, cx: &mut Context<Self>) {
        self.message = Some(match art_styles::reset_to_builtin(&self.root, id) {
            Ok(_) => format!("{id} is the built-in again").into(),
            Err(err) => format!("Couldn't reset {id}: {err:#}").into(),
        });
        self.reload();
        cx.notify();
    }
}
