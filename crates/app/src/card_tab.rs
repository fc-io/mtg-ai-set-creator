//! A tab on one TOML file: a card in `cards/`, or `set.toml`. A card shows
//! as a printed card (the preview) or as its TOML in an editor; `set.toml`
//! only as TOML. Edits write the file by themselves, [`AUTOSAVE_DELAY`]
//! after the last keystroke, as forska's buffers do; the preview follows
//! the text, keeping the last card that parsed while the TOML is invalid.

use std::path::{Path, PathBuf};
use std::time::Duration;

use card::{Card, project};
use gpui_kit::base::input::{DiagnosticColors, InputEditorStyle};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{
    Editor as CodeEditor, EditorState, InputEvent as EditorInputEvent, TabSize,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::card_preview::{self, ASPECT};
use crate::card_style;
use crate::project::Project;
use crate::theme;

/// How long after the last edit the file is written: forska's and Zed's
/// `autosave.after_delay` default.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardView {
    Preview,
    Toml,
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
    /// Why the editor's text doesn't parse.
    parse_error: Option<String>,
    view: CardView,
    /// Whether the preview shows the card as a foil.
    foil: bool,
    /// The file's text as last read or written.
    disk_text: String,
    save: SaveState,
    save_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl CardTab {
    /// A tab on `path`, read from disk; card files open on the preview.
    pub fn open(
        path: PathBuf,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("toml")
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
                .soft_wrap(true)
                .line_number(true)
                .default_value(text.clone())
        });
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::handle_editor_event),
            cx.observe(&project, |_, _, cx| cx.notify()),
        ];
        let is_card = project::is_card_file(&path);
        let mut tab = Self {
            path,
            project,
            editor,
            card: None,
            parse_error: None,
            view: if is_card {
                CardView::Preview
            } else {
                CardView::Toml
            },
            foil: false,
            disk_text: text.clone(),
            save: SaveState::Saved,
            save_task: None,
            _subscriptions: subscriptions,
        };
        tab.parse(&text);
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

    pub fn parse_error(&self) -> Option<&str> {
        self.parse_error.as_deref()
    }

    pub fn save_state(&self) -> &SaveState {
        &self.save
    }

    pub fn view(&self) -> CardView {
        self.view
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    /// The tab's title: the card's name, or the file's name.
    pub fn title(&self) -> SharedString {
        match &self.card {
            Some(card) if !card.name.is_empty() => card.name.clone().into(),
            _ => self
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
                .into(),
        }
    }

    /// Switches between the preview and the TOML; `set.toml` has no
    /// preview.
    pub fn toggle_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match self.view {
            CardView::Preview => CardView::Toml,
            CardView::Toml if self.is_card() => CardView::Preview,
            CardView::Toml => CardView::Toml,
        };
        self.set_view(view, window, cx);
    }

    pub fn set_view(&mut self, view: CardView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        if view == CardView::Toml {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    fn parse(&mut self, text: &str) {
        if !self.is_card() {
            self.parse_error = card::SetMeta::from_toml(text)
                .err()
                .map(|err| err.message().to_string());
            return;
        }
        match Card::from_toml(text) {
            Ok(card) => {
                self.card = Some(card);
                self.parse_error = None;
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
            self.parse(&text);
            self.schedule_save(cx);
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
        if text == self.disk_text && self.save == SaveState::Saved {
            return;
        }
        match project::atomic_write(&self.path, &text) {
            Ok(()) => {
                self.disk_text = text;
                self.save = SaveState::Saved;
            }
            Err(err) => self.save = SaveState::Failed(err.to_string()),
        }
        cx.notify();
    }

    /// Takes in the file's text after it changed on disk (another editor,
    /// the agent), unless it is what the tab wrote or the tab has edits
    /// not yet written, which win.
    pub fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return;
        };
        if text == self.disk_text || self.save == SaveState::Pending {
            return;
        }
        self.disk_text = text.clone();
        if self.text(cx) != text {
            self.editor
                .update(cx, |editor, cx| editor.set_value(text.clone(), window, cx));
            self.parse(&text);
        }
        cx.notify();
    }

    /// Replaces the text, as the agent's edits do, and writes it soon.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
        self.parse(text);
        self.schedule_save(cx);
        cx.notify();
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
                .when(enabled && !selected, |el| {
                    el.hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                })
                .when(enabled, |el| {
                    el.on_click(cx.listener(move |this, _, window, cx| {
                        this.set_view(view, window, cx)
                    }))
                })
                .child(label)
        };
        let root = self.project.read(cx).root.clone();
        let relative = self
            .path
            .strip_prefix(&root)
            .unwrap_or(&self.path)
            .to_string_lossy()
            .into_owned();
        let status = match (&self.parse_error, &self.save) {
            (Some(err), _) => div()
                .text_color(colors.error)
                .child(format!("TOML error: {err}")),
            (None, SaveState::Failed(err)) => div()
                .text_color(colors.error)
                .child(format!("Couldn't save: {err}")),
            (None, SaveState::Pending) => div().text_color(colors.text_muted).child("Saving…"),
            (None, SaveState::Saved) => div().text_color(colors.text_placeholder).child("Saved"),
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
                    .child(segment("view-preview", "Preview", CardView::Preview, self.is_card()))
                    .child(segment("view-toml", "TOML", CardView::Toml, true)),
            )
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child(relative),
            )
            .child(div().flex_1())
            .when(self.view == CardView::Preview && self.is_card(), |el| {
                let foil = self.foil;
                el.child(
                    div()
                        .id("toggle-foil")
                        .px_2()
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if foil { colors.text } else { colors.text_muted })
                        .when(foil, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.foil = !this.foil;
                            cx.notify();
                        }))
                        .child("✦ Foil"),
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
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child("⌘E"),
            )
    }

    fn render_preview(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let project = self.project.read(cx);
        // The centre's size as last painted, the same for every tab; before
        // the first paint, a guess from the window's.
        let mut available = project.preview_size.get();
        if available.width <= px(0.) {
            let viewport = window.viewport_size();
            available = size(viewport.width - px(600.), viewport.height - px(120.));
        }
        let pad = px(32.);
        let width = (available.width - pad * 2.)
            .min((available.height - pad * 2.) * ASPECT)
            .max(px(180.));
        let measured = project.preview_size.clone();
        let measure = canvas(
            move |bounds, window, _| {
                if measured.get() != bounds.size {
                    measured.set(bounds.size);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let body = match &self.card {
            Some(card) => {
                card_preview::render_card(card, &project.set, &project.root, width, cx)
                    .when(self.foil, |el| el.child(card_style::foil_overlay(width)))
                    .into_any_element()
            }
            None => div()
                .text_color(colors.text_muted)
                .child("This card's TOML doesn't parse yet; switch to TOML (⌘E) to fix it.")
                .into_any_element(),
        };
        div()
            .id("card-preview")
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.editor_background)
            .child(measure)
            .child(body)
            .into_any_element()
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
            CardView::Preview => self.render_preview(window, cx),
            CardView::Toml => render_code_editor(&self.editor, cx).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .child(div().flex_1().min_h_0().child(content))
    }
}

/// `state` in gpui-component's code editor, in the buffer font and One
/// Dark's editor colours, as forska's editor tabs draw it.
fn render_code_editor(state: &Entity<EditorState>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let style_state = state.clone();
    div()
        .id("toml-editor")
        .relative()
        .size_full()
        .bg(colors.editor_background)
        // gpui-component sets its style as it lays the editor out; this
        // replaces it before the editor prepaints, when it reads it.
        .child(
            canvas(
                move |_, _, cx| {
                    let style = one_dark_editor_style(cx);
                    style_state.update(cx, |state, _| state.set_editor_style(style));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0(),
        )
        .child(
            CodeEditor::new(state)
                .appearance(false)
                .bordered(false)
                .size_full()
                .font_family(theme::BUFFER_FONT_FAMILY)
                .text_size(theme::BUFFER_FONT_SIZE)
                .line_height(relative(theme::BUFFER_LINE_HEIGHT)),
        )
}

fn one_dark_editor_style(cx: &App) -> InputEditorStyle {
    let theme = cx.theme();
    let status = &theme.highlight_theme.style.status;
    InputEditorStyle {
        foreground: rgb(0xacb2be).into(),
        muted_foreground: rgb(0x4e5a5f).into(),
        background: theme::colors(cx).editor_background,
        border: theme.border,
        selection: theme.selection,
        caret: theme.caret,
        diagnostics: DiagnosticColors {
            error: status.error(cx),
            warning: status.warning(cx),
            info: status.info(cx),
            hint: status.hint(cx),
        },
        highlight_styles: theme.highlight_theme.clone(),
        editor_invisible: theme.highlight_theme.style.editor_invisible,
        editor_active_line: theme.highlight_theme.style.editor_active_line,
        editor_gutter_background: theme.highlight_theme.style.editor_gutter_background,
        fold_icon_renderer: None,
    }
}
