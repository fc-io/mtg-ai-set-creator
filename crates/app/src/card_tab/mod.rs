//! A tab on one TOML file: a card in `card/`, or `set.toml`. A card shows
//! as a printed card (the preview) or as its TOML in an editor; `set.toml`
//! only as TOML. Edits write the file by themselves, [`AUTOSAVE_DELAY`]
//! after the last keystroke, as forska's buffers do; the preview follows
//! the text, keeping the last card that parsed while the TOML is invalid,
//! and draws it [`PREVIEW_DELAY`] after the last keystroke (`card_image`
//! keeps the last image until the new one is ready).

use std::path::{Path, PathBuf};
use std::time::Duration;

use card::{Card, project};
use gpui_kit::component::input::{EditorState, InputEvent as EditorInputEvent, TabSize};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::project::Project;
use crate::theme;
use crate::workspace::resize;
use editor::render_code_editor;

mod art_versions;
mod card_parts;
mod editor;
mod history_view;
mod lints;
pub mod overlay;
mod pick_header;
mod pick_menu;
mod pick_order;
mod pick_preview;
pub mod rotation;
pub mod sidebar;
pub mod zoom;

pub use art_versions::{ArtBackendName, PendingArt};
pub use history_view::ago;
pub use sidebar::CardCommand;

/// How long after the last edit the file is written: forska's and Zed's
/// `autosave.after_delay` default.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);
/// How long after the last keystroke the preview draws the card again.
pub const PREVIEW_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardView {
    /// A card's preview; the Pick Order tab's List.
    Preview,
    /// The Pick Order tab's print preview.
    Sheet,
    Toml,
    /// The file's versions and their diffs ([`history_view`]).
    History,
}

/// Whether the tab's file is on disk as the editor has it.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveState {
    Saved,
    Pending,
    Failed(String),
}

pub struct CardTab {
    path: PathBuf,
    project: Entity<Project>,
    editor: Entity<EditorState>,
    /// The last text that parsed, as a card; `None` until one does.
    card: Option<Card>,
    /// The card the preview draws: [`Self::card`], [`PREVIEW_DELAY`]
    /// behind while typing.
    preview_card: Option<Card>,
    /// The side the preview shows: 0 the front, 1 a double-faced card's
    /// back ([`CardTab::flip`]).
    side: usize,
    /// How far the preview is turned, in quarter turns clockwise
    /// ([`rotation`]); the tab's own, not saved.
    turns: u8,
    /// The face the sidebar's art versions and card parts are for, on a
    /// card whose faces aren't sides (a split card's halves); a
    /// double-faced card's follows [`Self::side`] ([`CardTab::sidebar_face`]).
    art_face: usize,
    preview_task: Option<Task<()>>,
    /// Why the editor's text doesn't parse.
    parse_error: Option<String>,
    view: CardView,
    /// The versions of the card's art on disk, for the sidebar.
    art_versions: Vec<card::art_versions::ArtVersion>,
    /// Lints about the card's art, read from disk with its versions.
    art_lints: Vec<card::lint::Lint>,
    /// Art being generated for the card, shown after its versions.
    pending_art: Vec<PendingArt>,
    /// The card's template part overrides, for the sidebar.
    parts: card_parts::PartsState,
    /// The art or part version (a path in the project) whose delete
    /// button was clicked, awaiting "Move to Archive", and its label.
    confirm_delete: Option<(String, SharedString)>,
    /// `pickorder.toml`'s list, as last parsed ([`pick_order`]).
    pick: Option<pick_order::PickState>,
    /// The limited default awaiting "Replace list" in the Pick Order tab.
    limited_confirm: Option<card::pickorder::limited::LimitedSummary>,
    /// Play Booster packs awaiting "Print as packs", and how many.
    packs_confirm: Option<u32>,
    /// The print preview's hover and drag ([`pick_preview`]).
    sheet: pick_preview::SheetState,
    /// The print preview's zoom, 1.0 at 100%.
    sheet_zoom: f32,
    /// The file's versions in the set's history ([`history_view`]).
    history: history_view::HistoryState,
    /// The file's text as last read or written.
    disk_text: String,
    /// The file was deleted outside the app: the tab keeps its text but
    /// doesn't write it (which would bring the file back) until the file
    /// comes back or [`Self::restore`] is clicked.
    deleted: bool,
    save: SaveState,
    /// Whether the tab has written its file, so "Saved" means a write,
    /// not merely an open.
    wrote: bool,
    save_task: Option<Task<()>>,
    /// The tab menu's "Make Tab Read-Only": the TOML view takes no edits.
    read_only: bool,
    _subscriptions: Vec<Subscription>,
}

impl CardTab {
    /// A tab on `path`, read from disk; card files open on the preview.
    pub fn open(path: PathBuf, project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let is_toml = path.extension().is_some_and(|ext| ext == "toml");
        let editor = cx.new(|cx| {
            let editor = EditorState::new(window, cx);
            let editor = if is_toml { editor.language("toml") } else { editor };
            editor
                .tab_size(TabSize { tab_size: 2, hard_tabs: false })
                .soft_wrap(true)
                .line_number(true)
                .default_value(text.clone())
        });
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::handle_editor_event),
            cx.observe(&project, |_, _, cx| cx.notify()),
        ];
        // Cards and the pick order open on their own view, other TOML as TOML.
        let is_card =
            project::is_card_file(&path) || path.file_name().is_some_and(|name| name == card::pickorder::FILE);
        let mut tab = Self {
            path,
            project,
            editor,
            card: None,
            preview_card: None,
            side: 0,
            turns: 0,
            art_face: 0,
            preview_task: None,
            parse_error: None,
            view: if is_card { CardView::Preview } else { CardView::Toml },
            art_versions: Vec::new(),
            art_lints: Vec::new(),
            pending_art: Vec::new(),
            parts: Default::default(),
            confirm_delete: None,
            pick: None,
            limited_confirm: None,
            packs_confirm: None,
            sheet: Default::default(),
            sheet_zoom: 1.,
            history: Default::default(),
            disk_text: text.clone(),
            deleted: false,
            save: SaveState::Saved,
            wrote: false,
            save_task: None,
            read_only: false,
            _subscriptions: subscriptions,
        };
        tab.parse(&text);
        tab.preview_card = tab.card.clone();
        tab.refresh_art_versions(cx);
        tab
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Points the tab at its file's new name after a rename.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path;
    }

    pub fn is_card(&self) -> bool {
        project::is_card_file(&self.path)
    }

    /// The card as its text last parsed.
    pub fn card(&self) -> Option<&Card> {
        self.card.as_ref()
    }

    pub fn parse_error(&self) -> Option<&str> {
        self.parse_error.as_deref()
    }

    pub fn save_state(&self) -> &SaveState {
        &self.save
    }

    /// Whether the tab has written its file since it opened.
    pub fn has_written(&self) -> bool {
        self.wrote
    }

    /// Whether the tab's file was deleted outside the app.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    pub fn view(&self) -> CardView {
        self.view
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    /// The tab's title: the card's name, or the file's name.
    pub fn title(&self) -> SharedString {
        if self.is_pick_order() {
            return "Pick Order".into();
        }
        match &self.card {
            Some(card) if !card.name.is_empty() => card.name.clone().into(),
            _ => self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default().into(),
        }
    }

    /// Switches between the preview and the TOML (`set.toml` has no
    /// preview); the Pick Order tab goes round List, Print preview, TOML.
    pub fn toggle_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match self.view {
            CardView::Preview if self.is_pick_order() => CardView::Sheet,
            CardView::Preview | CardView::Sheet => CardView::Toml,
            CardView::Toml | CardView::History if self.is_card() || self.is_pick_order() => CardView::Preview,
            CardView::Toml | CardView::History => CardView::Toml,
        };
        self.set_view(view, window, cx);
    }

    pub fn set_view(&mut self, view: CardView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        if view == CardView::History && self.history.selected.is_none() {
            self.select_default_version(cx);
        }
        if view == CardView::Toml {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    fn parse(&mut self, text: &str) {
        if self.is_pick_order() {
            self.parse_pick_order(text);
            return;
        }
        if !self.is_card() {
            let name = self.path.file_name().unwrap_or_default();
            self.parse_error = if name == project::SET_FILE {
                card::SetMeta::from_toml(text).err().map(|err| err.message().to_string())
            } else if self.path.extension().is_some_and(|ext| ext == "toml") {
                toml::from_str::<toml::Table>(text).err().map(|err| describe_error(text, &err))
            } else {
                None
            };
            return;
        }
        match Card::from_toml(text) {
            Ok(card) => {
                self.card = Some(card.clone());
                self.parse_error = None;
                if self.preview_task.is_none() {
                    self.preview_card = Some(card);
                }
            }
            Err(err) => self.parse_error = Some(describe_error(text, &err)),
        }
    }

    fn handle_editor_event(
        &mut self,
        editor: &Entity<EditorState>,
        event: &EditorInputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let EditorInputEvent::Change = event {
            let text = editor.read(cx).text().to_string();
            if crate::card_image::logging() {
                crate::card_image::log(format_args!("edit in {}", self.path.display()));
            }
            // Typing: the preview follows once the keys stop for a moment.
            self.preview_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PREVIEW_DELAY).await;
                this.update(cx, |this, cx| {
                    this.preview_task = None;
                    this.preview_card = this.card.clone();
                    cx.notify();
                })
                .ok();
            }));
            self.parse(&text);
            self.refresh_art_versions(cx);
            self.schedule_save(cx);
            cx.emit(CardCommand::Edited);
            cx.notify();
        }
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save = SaveState::Pending;
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            this.update(cx, |this, cx| this.write_now(cx)).ok();
        }));
    }

    /// Writes the editor's text to the file if it differs from what is
    /// there; the tab's close and the app's quit call this too.
    pub fn write_now(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        let text = self.text(cx);
        if self.deleted || (text == self.disk_text && self.save == SaveState::Saved) {
            return;
        }
        match project::atomic_write(&self.path, &text) {
            Ok(()) => {
                self.disk_text = text;
                self.save = SaveState::Saved;
                self.wrote = true;
            }
            Err(err) => self.save = SaveState::Failed(err.to_string()),
        }
        cx.notify();
    }

    /// Takes in the file's text after it changed on disk (another editor,
    /// the agent), unless it is what the tab wrote or the tab has edits
    /// not yet written, which win. A file gone shows as deleted; when it
    /// comes back, the tab follows it again.
    pub fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_pick_order() {
            // The cards it lists may have changed.
            let text = self.text(cx);
            self.parse_pick_order(&text);
            cx.notify();
        }
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if !self.deleted {
                    self.deleted = true;
                    self.save_task = None;
                    cx.notify();
                }
                return;
            }
            Err(_) => return,
        };
        if std::mem::take(&mut self.deleted) {
            cx.notify();
            if self.save == SaveState::Pending {
                // Edits made while it was gone win, as any unwritten edits do.
                self.schedule_save(cx);
                return;
            }
            self.disk_text.clear();
        }
        if text == self.disk_text || self.save == SaveState::Pending {
            return;
        }
        self.disk_text = text.clone();
        if self.text(cx) != text {
            self.editor.update(cx, |editor, cx| editor.set_value(text.clone(), window, cx));
            self.parse(&text);
            self.refresh_art_versions(cx);
        }
        cx.notify();
    }

    /// Writes the tab's text back to its deleted file.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        self.deleted = false;
        self.save = SaveState::Pending;
        self.write_now(cx);
    }

    /// Replaces the text, as the agent's edits do, and writes it soon.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
        self.parse(text);
        self.refresh_art_versions(cx);
        self.schedule_save(cx);
        cx.emit(CardCommand::Edited);
        cx.notify();
    }

    /// Shows the text another tab on the same file has (after a split),
    /// without writing it: that tab does.
    pub fn mirror_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
        self.parse(text);
        self.refresh_art_versions(cx);
        cx.notify();
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Makes the TOML view take edits or not; the preview is the same.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        cx.notify();
    }

    /// How many ways the preview shows the card ([`Card::views`]): 2 for
    /// a double-faced card, and for a flip card (the second upside down).
    fn sides(&self) -> usize {
        self.preview_card.as_ref().map_or(1, Card::views)
    }

    /// Shows the other side of a double-faced card in the preview
    /// (switching to the preview if the TOML is showing).
    pub fn flip(&mut self, cx: &mut Context<Self>) {
        if !self.is_card() || self.sides() < 2 {
            return;
        }
        self.side = (self.side + 1) % self.sides();
        self.view = CardView::Preview;
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// Whether the card has a back side to show: a double-faced card (not
    /// a flip card, whose other half is the card upside down).
    pub fn has_back(&self) -> bool {
        self.is_card() && self.preview_card.as_ref().is_some_and(|card| card.sides() > 1)
    }

    /// Whether the preview shows the back side.
    pub fn shows_back(&self) -> bool {
        self.has_back() && self.side % self.sides() == 1
    }

    /// Whether the card is a flip card (Kamigawa's two halves).
    pub fn is_flip_layout(&self) -> bool {
        self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip)
    }

    /// Turns the preview a quarter, clockwise or not (switching to the
    /// preview if the TOML is showing).
    pub fn rotate(&mut self, clockwise: bool, cx: &mut Context<Self>) {
        if !self.is_card() {
            return;
        }
        self.turns = if clockwise { rotation::clockwise(self.turns) } else { rotation::counterclockwise(self.turns) };
        self.view = CardView::Preview;
        cx.notify();
    }

    /// The faces the sidebar switches between: those with art of their own
    /// ([`Card::face_wants_art`]); just the front for most cards.
    pub fn art_faces(&self) -> Vec<usize> {
        let Some(card) = &self.card else { return vec![0] };
        (0..card.face_count()).filter(|&ix| card.face_wants_art(ix)).collect()
    }

    /// The face the sidebar's art versions, "Generate art" and card parts
    /// work on: the side the preview shows of a double-faced card, else
    /// the face picked in the sidebar.
    pub fn sidebar_face(&self) -> usize {
        let faces = self.art_faces();
        let face = match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side % card.sides().max(1),
            _ => self.art_face,
        };
        if faces.contains(&face) { face } else { 0 }
    }

    /// Picks the face the sidebar works on; a double-faced card's preview
    /// turns to it.
    pub fn set_sidebar_face(&mut self, face: usize, cx: &mut Context<Self>) {
        match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side = face,
            _ => self.art_face = face,
        }
        self.confirm_delete = None;
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// The sidebar's face as a card of its own ([`Card::face`]).
    pub fn sidebar_card(&self) -> Option<Card> {
        self.card.as_ref()?.face(self.sidebar_face())
    }

    /// Whether the view zooms: a card's preview or the print preview.
    pub fn zooms(&self) -> bool {
        match self.view {
            CardView::Preview => self.is_card(),
            CardView::Sheet => true,
            CardView::Toml | CardView::History => false,
        }
    }

    /// The zoom of what the tab shows: the print preview's, or the card
    /// preview's (shared by every card tab).
    pub fn zoom(&self, cx: &App) -> f32 {
        if self.view == CardView::Sheet { self.sheet_zoom } else { zoom::get(cx) }
    }

    /// Changes the zoom of what the tab shows to `factor`.
    pub fn set_zoom(&mut self, factor: f32, cx: &mut Context<Self>) {
        if self.view == CardView::Sheet {
            self.sheet_zoom = zoom::clamp(factor);
        } else {
            zoom::set(factor, cx);
        }
        cx.notify();
    }

    /// The toolbar's zoom: −, the percentage (a click resets it), +.
    fn render_zoom_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let factor = self.zoom(cx);
        let button = |id: &'static str, label: String, tooltip: &'static str| {
            div()
                .id(id)
                .px_1p5()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                .child(label)
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .child(
                button("zoom-out", "−".into(), "Zoom out (⌘−)")
                    .on_click(cx.listener(move |this, _, _, cx| this.set_zoom(zoom::zoomed_out(factor), cx))),
            )
            .child(
                button("zoom-reset", zoom::label(factor), "Reset zoom (⌘0)")
                    .min_w(px(44.))
                    .flex()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| this.set_zoom(1., cx))),
            )
            .child(
                button("zoom-in", "+".into(), "Zoom in (⌘+)")
                    .on_click(cx.listener(move |this, _, _, cx| this.set_zoom(zoom::zoomed_in(factor), cx))),
            )
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let segment = |id: &'static str, label: &'static str, view: CardView, enabled: bool| {
            let selected = self.view == view;
            div()
                .id(id)
                .px_2()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if selected {
                    colors.text
                } else if enabled {
                    colors.text_muted
                } else {
                    colors.text_placeholder
                })
                .when(selected, |el| el.bg(colors.ghost_element_selected))
                .when(enabled && !selected, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .when(enabled, |el| {
                    el.on_click(cx.listener(move |this, _, window, cx| this.set_view(view, window, cx)))
                })
                .child(label)
        };
        // Only problems show: the file saves itself, and the tab's title
        // says which file it is.
        let status = match (&self.parse_error, &self.save) {
            _ if self.deleted => div().text_color(colors.error).child("Deleted outside the app — not saved"),
            (Some(err), _) => div().text_color(colors.error).child(format!("TOML error: {err}")),
            (None, SaveState::Failed(err)) => div().text_color(colors.error).child(format!("Couldn't save: {err}")),
            (None, SaveState::Pending | SaveState::Saved) => div(),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(32.))
            .px_2()
            .border_b_1()
            .border_color(colors.border_variant)
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.))
                    .p(px(2.))
                    .rounded(px(6.))
                    .bg(colors.element_background)
                    .border_1()
                    .border_color(colors.border_variant)
                    .child(segment(
                        "view-preview",
                        if self.is_pick_order() { "List" } else { "Preview" },
                        CardView::Preview,
                        self.is_card() || self.is_pick_order(),
                    ))
                    .when(self.is_pick_order(), |el| {
                        el.child(segment("view-sheet", "Print preview", CardView::Sheet, true))
                    })
                    .child(segment(
                        "view-toml",
                        if self.path.extension().is_some_and(|ext| ext == "toml") { "TOML" } else { "Text" },
                        CardView::Toml,
                        true,
                    ))
                    .child(segment("view-history", "History", CardView::History, true)),
            )
            .child(div().flex_1())
            .when(self.view == CardView::Sheet, |el| el.child(self.render_zoom_controls(cx)))
            .when(self.view == CardView::Preview && self.is_card() && self.sides() > 1, |el| {
                let back = self.side % self.sides() == 1;
                let flips = self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip);
                el.child(
                    div()
                        .id("flip-card")
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if back { colors.text } else { colors.text_muted })
                        .when(back, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            let label = match (back, flips) {
                                (false, true) => "Turn the card upside down (⌘⇧F)",
                                (true, true) => "Turn the card back up (⌘⇧F)",
                                (true, false) => "Show the front (⌘⇧F)",
                                (false, false) => "Show the back (⌘⇧F)",
                            };
                            Tooltip::new(label).build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.flip(cx)))
                        .child(if back { "⇋ Back" } else { "⇋ Flip" }),
                )
            })
            .when(self.view == CardView::Preview && self.is_card(), |el| {
                let open = sidebar::is_open(cx);
                el.child(self.render_zoom_controls(cx)).child(
                    div()
                        .id("toggle-sidebar")
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if open { colors.text } else { colors.text_muted })
                        .when(open, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .tooltip(|window, cx| Tooltip::new("Toggle the sidebar (⌘⇧K)").build(window, cx))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::ToggleSidebar)))
                        .child("◨ Commands"),
                )
            })
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .max_w(px(420.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(status),
            )
    }

    fn render_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = zoom::BASE_WIDTH * zoom::get(cx);
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let body = match &self.preview_card {
            Some(card) => {
                let slot = format!("preview:{}", self.path.display());
                let side = self.side % card.views();
                let slot = format!("{slot}:{side}");
                if self.turns == 0 {
                    let image = crate::card_image::view_side(card, &set, &root, width, side, slot, window, cx);
                    overlay::wrap(image, card, side, &self.path, &root, width, window, cx)
                } else {
                    // The layout overlay is drawn upright only.
                    let turns = self.turns;
                    crate::card_image::view_side_turned(card, &set, &root, width, side, turns, slot, window, cx)
                }
            }
            None => div()
                .text_color(colors.text_muted)
                .child("This card's TOML doesn't parse yet; switch to TOML (⌘E) to fix it.")
                .into_any_element(),
        };
        // The card at its size, centred in a box that is the pane's size or,
        // when the card is larger, the card's, so it scrolls rather than
        // being pushed off the top and left.
        div()
            .id("card-preview")
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .overflow_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex_none()
                    .min_w_full()
                    .min_h_full()
                    .p_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().flex_none().child(body)),
            )
            .into_any_element()
    }
}

impl CardTab {
    /// Says the file is gone, with a button to write it back.
    fn render_deleted_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let name = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(colors.border_variant)
            .bg(colors.error.opacity(0.15))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .child(format!(
                "{name} was deleted outside the app. This tab keeps its text but won't \
                 write it unless you restore the file; it follows the file again if it comes back."
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("restore-file")
                    .flex_none()
                    .px_2()
                    .py(px(1.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.element_background)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.restore(cx)))
                    .child("Restore file"),
            )
    }
}

/// `err`'s message with its line, as `line 3: expected …`.
fn describe_error(text: &str, err: &toml::de::Error) -> String {
    let message = err.message().trim().to_string();
    match err.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message,
    }
}

impl Focusable for CardTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle(cx)
    }
}

impl Render for CardTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.view {
            CardView::Preview if self.is_pick_order() => self.render_pick_order(window, cx),
            CardView::Preview => self.render_preview(window, cx),
            CardView::Sheet => self.render_pick_preview(window, cx),
            CardView::Toml => render_code_editor(&self.editor, self.read_only, cx).into_any_element(),
            CardView::History => self.render_history_view(cx),
        };
        let sidebar = self.view == CardView::Preview && self.is_card() && sidebar::is_open(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .when(self.deleted, |el| el.child(self.render_deleted_banner(cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .id("card-tab-body")
                    .on_drag_move(cx.listener(|_, event: &DragMoveEvent<resize::Drag>, window, cx| {
                        if *event.drag(cx) != resize::Drag::CardSidebar {
                            return;
                        }
                        let wanted = f32::from(event.bounds.right() - event.event.position.x);
                        let room = f32::from(event.bounds.size.width);
                        resize::set_sidebar_width(resize::clamp_width(wanted, room, 0.), cx);
                        window.refresh();
                    }))
                    .child(div().flex_1().min_w_0().h_full().child(content))
                    .when(sidebar, |el| {
                        el.child(resize::handle(
                            "card-sidebar-handle",
                            Axis::Horizontal,
                            resize::Drag::CardSidebar,
                            |window, cx| {
                                resize::set_sidebar_width(resize::CARD_SIDEBAR_DEFAULT, cx);
                                window.dispatch_action(Box::new(crate::workspace::SaveWidths), cx);
                                window.refresh();
                            },
                            cx,
                        ))
                        .child(self.render_sidebar(cx))
                    }),
            )
    }
}
