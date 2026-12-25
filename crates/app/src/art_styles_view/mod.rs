//! An art style file's Preview (`docs/art-styles.md`): the one style its
//! tab gives ([`ArtStylesView::for_file`]), following the editor's text:
//! its parts, reference images if it lists any, the cards drawn in it by
//! default (read by the tab, [`ArtStylesView::set_cards`]), the set's
//! default picked here
//! (`set.toml`'s `art_style`), a copy made, an edited built-in reset;
//! "Draw all art in this style…" and "Apply to the N cards in the filter"
//! (the style set on the cards, nothing drawn), which the workspace runs
//! ([`ArtStylesEvent`]). New styles are
//! made on the Create New Art Style page ([`crate::art_style_creator`]).
//!
//! It follows the workspace's art batch ([`ArtStylesView::watch`]): while
//! one draws in the style shown, "Draw all art in this style…" is a
//! spinner and Cancel, and a strip under the style's name shows the batch
//! ([`crate::art_progress`], as the set page does); a batch in another
//! style, or the cards without art, shows there too, labeled.

mod render;

use std::path::{Path, PathBuf};

use card::art_styles::{self, StyleEntry};
use card::project::{self as files, SET_FILE};
use gpui_kit::*;

/// What the workspace does for the tab.
#[derive(Clone, Debug, PartialEq)]
pub enum ArtStylesEvent {
    /// Opens a file (a style's TOML) in a tab.
    Open(PathBuf),
    /// Asks to draw every card's art in this style, as new versions.
    DrawAll(String),
    /// Sets this style as the `art_style` of every card the filter shows.
    ApplyToFiltered(String),
    /// Cancel, Retry failed, Details or ✕ on the art batch's strip.
    Progress(crate::set_overview::ProgressAction),
}

impl EventEmitter<ArtStylesEvent> for ArtStylesView {}

pub struct ArtStylesView {
    root: PathBuf,
    styles: Vec<StyleEntry>,
    /// `set.toml`'s `art_style`, as written.
    set_style: String,
    /// The style shown.
    selected: String,
    /// Whether the art backend shows models reference images.
    takes_references: bool,
    /// The cards drawn in the style by default; `None` until read.
    cards: Option<Vec<crate::card_list::ListedCard>>,
    /// The last thing done or gone wrong, under the buttons.
    message: Option<SharedString>,
    scroll: ScrollHandle,
    /// The workspace, whose art batch the view shows.
    workspace: Option<WeakEntity<crate::workspace::Workspace>>,
    _watch: Option<Subscription>,
}

/// Writes `art_style = id` into the set's `set.toml` (made when there is
/// none), never over one that is there but can't be read.
fn set_default_style(root: &std::path::Path, id: &str) -> anyhow::Result<()> {
    let path = root.join(SET_FILE);
    let text = card::platform::read_text_to_change(&path)
        .map_err(|err| anyhow::anyhow!("set.toml can't be read ({err}), so it isn't changed"))?
        .unwrap_or_default();
    files::atomic_write(&path, &files::set_string_field(&text, "art_style", id))?;
    Ok(())
}

impl ArtStylesView {
    /// The view a style file's tab shows as its Preview: `entry` only.
    pub fn for_file(root: &Path, entry: StyleEntry, set_style: String) -> Self {
        Self {
            root: root.to_path_buf(),
            selected: entry.id.clone(),
            styles: vec![entry],
            set_style,
            takes_references: true,
            cards: None,
            message: None,
            scroll: ScrollHandle::new(),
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

    /// The Apply button's label: "Apply to the 37 cards in the filter",
    /// "Apply to all 120 cards" with no filter.
    pub fn apply_label(&self, cx: &App) -> Option<String> {
        let (cards, filtered) = self.workspace.as_ref()?.upgrade()?.read(cx).style_apply_cards(cx);
        let n = cards.len();
        let plural = if n == 1 { "" } else { "s" };
        Some(match filtered {
            true => format!("Apply to the {n} card{plural} in the filter"),
            false => format!("Apply to all {n} card{plural}"),
        })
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

    /// Shows `cards` as the cards drawn in the style by default.
    pub fn set_cards(&mut self, cards: Option<Vec<crate::card_list::ListedCard>>, cx: &mut Context<Self>) {
        if self.cards != cards {
            self.cards = cards;
            cx.notify();
        }
    }

    fn reload(&mut self) {
        self.set_style = card::project::load_set(&self.root).map(|set| set.art_style).unwrap_or_default();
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

    /// Makes `id` the set's default (`art_style` in `set.toml`). A set
    /// whose `art_style` was text keeps it in the message, to copy.
    fn make_default(&mut self, id: &str, cx: &mut Context<Self>) {
        let old = self.set_style.trim().to_string();
        self.message = Some(match set_default_style(&self.root, id) {
            Ok(()) if !old.is_empty() && self.default_id().is_none() => {
                format!("Default: {id}. set.toml's old art_style text was: {old}").into()
            }
            Ok(()) => format!("The set's art is now drawn in {id} by default").into(),
            Err(err) => format!("Couldn't write set.toml: {err:#}").into(),
        });
        self.reload();
        cx.notify();
    }

    /// A copy of style `id` beside its file ([`art_styles::duplicate`]),
    /// opened to edit.
    fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        match art_styles::duplicate(&self.root, id) {
            Ok(path) => cx.emit(ArtStylesEvent::Open(path)),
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

#[cfg(test)]
mod default_style_tests {
    /// Making a style the set's default writes `art_style` into set.toml,
    /// never over a set.toml that is there but can't be read (here saved
    /// as Latin-1): it was written as that line alone.
    #[test]
    fn the_default_style_is_never_written_over_a_set_toml_that_cant_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("set.toml");
        let latin1 = b"name = \"Bj\xe4ra\"\ncode = \"BJA\"\n".to_vec();
        std::fs::write(&path, &latin1).unwrap();
        let err = super::set_default_style(dir.path(), "oil").unwrap_err();
        assert!(format!("{err:#}").contains("can't be read"), "{err:#}");
        assert_eq!(std::fs::read(&path).unwrap(), latin1);
        std::fs::remove_file(&path).unwrap();
        super::set_default_style(dir.path(), "oil").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "art_style = \"oil\"\n", "made when there is none");
    }
}
