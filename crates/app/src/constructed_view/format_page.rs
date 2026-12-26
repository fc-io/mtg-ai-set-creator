//! A format's `format.toml`, as a page (as the editor's `set.toml` has
//! one): its name (Enter renames it, and its folder), its sets (each a
//! toggle), where its file is and the file as it reads. And the New
//! Format / Edit Sets dialog over the view: pick the sets; a new format is
//! named after them ("SWE + NOR"), renamable from then on.
use super::*;
use crate::theme;
use crate::zoom::pt;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

pub(crate) enum FormatPageEvent {
    Rename(String),
    SetSets(Vec<String>),
}

pub struct FormatPage {
    library: Library,
    folder: String,
    name: Option<Entity<InputState>>,
    /// Put the format's name in the box next frame.
    fill: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FormatPageEvent> for FormatPage {}

impl FormatPage {
    pub(crate) fn new(library: Library, folder: &str, _: &mut Context<Self>) -> Self {
        Self { library, folder: folder.to_owned(), name: None, fill: true, _subscriptions: Vec::new() }
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    fn format(&self) -> Option<Format> {
        self.library.format(&self.folder).ok()
    }

    pub(crate) fn format_name(&self) -> String {
        self.format().map_or_else(|| self.folder.clone(), |format| format.name)
    }

    /// The format's folder is `new` now, if it was `old`.
    pub(crate) fn refolder(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if self.folder == old {
            self.folder = new.to_owned();
        }
        self.fill = true;
        cx.notify();
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.name.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Format name"));
            self._subscriptions.push(cx.subscribe(&input, |_, input, event: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let name = input.read(cx).value().trim().to_owned();
                    if !name.is_empty() {
                        cx.emit(FormatPageEvent::Rename(name));
                    }
                }
            }));
            self.name = Some(input);
        }
        if std::mem::take(&mut self.fill)
            && let Some(input) = self.name.clone()
        {
            let name = self.format_name();
            input.update(cx, |input, cx| input.set_value(name, window, cx));
        }
    }
}

/// A set's toggle: ✓ when picked; a missing set can't be picked.
fn set_toggle(id: impl Into<ElementId>, set: &card::play::KnownSet, on: bool, cx: &App) -> Stateful<Div> {
    let c = theme::colors(cx);
    let missing = set.is_missing();
    let label = format!("{} {}{}", if on { "✓" } else { "+" }, set.label(), if missing { " (missing)" } else { "" });
    let el = crate::ui::small_button(id, label, cx).py_1().px_3();
    match (on, missing) {
        (true, _) => el.text_color(c.text_accent).border_color(c.border_focused).bg(c.ghost_element_selected),
        (false, true) => el.text_color(c.text_placeholder),
        _ => el,
    }
}

impl Render for FormatPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_input(window, cx);
        let c = theme::colors(cx);
        let format = self.format();
        let (sets, _) = self.library.sets();
        let picked = format.as_ref().map(|f| f.sets.clone()).unwrap_or_default();
        let rel = card::play::Library::format_rel(&self.folder);
        let mut page = div().flex().flex_col().gap_3().p_6().max_w(pt(760.));
        page = page
            .child(
                div()
                    .text_size(pt(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} · format.toml", self.format_name())),
            )
            .child(
                div()
                    .text_color(c.text_muted)
                    .child(format!("{rel} in the Play library · its decks are in {}/decks/", self.folder)),
            );
        if let Some(error) = format.as_ref().and_then(|f| f.error.clone()) {
            page = page.child(div().text_color(c.error).child(error));
        }
        if let Some(input) = &self.name {
            page = page
                .child(div().text_color(c.text_muted).child("Name (Enter renames the format and its folder)"))
                .child(div().max_w(pt(420.)).child(Input::new(input).small()));
        }
        let mut toggles = div().flex().flex_row().flex_wrap().gap_2();
        for (i, set) in sets.list().iter().enumerate() {
            let on = picked.contains(&set.code);
            let (code, picked) = (set.code.clone(), picked.clone());
            toggles =
                toggles.child(set_toggle(("format-set", i), set, on, cx).on_click(cx.listener(move |_, _, _, cx| {
                    let mut codes = picked.clone();
                    if on {
                        codes.retain(|c| *c != code);
                    } else {
                        codes.push(code.clone());
                    }
                    cx.emit(FormatPageEvent::SetSets(codes));
                })));
        }
        page =
            page.child(div().text_color(c.text_muted).child("Sets: the cards its decks are built from")).child(toggles);
        let text = std::fs::read_to_string(self.library.root().join(&rel)).unwrap_or_default();
        page = page.child(
            div()
                .mt_2()
                .p_3()
                .rounded(pt(6.))
                .border_1()
                .border_color(c.border)
                .bg(c.panel_background)
                .font_family(theme::BUFFER_FONT_FAMILY)
                .child(crate::selectable::text("format-toml-text", text)),
        );
        div().id("format-page").size_full().overflow_y_scroll().bg(c.editor_background).child(page)
    }
}

impl ConstructedView {
    /// The New Format (or Edit Sets) dialog, over the view.
    pub(super) fn render_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let Some(dialog) = &self.dialog else { return div() };
        let title = match &dialog.editing {
            Some(folder) => {
                format!("Edit Sets of {}", self.format(folder).map_or(folder.as_str(), |f| f.name.as_str()))
            }
            None => "New Format".to_owned(),
        };
        let mut toggles = div().flex().flex_row().flex_wrap().gap_2();
        for (i, set) in self.sets.list().iter().enumerate() {
            let on = dialog.codes.contains(&set.code);
            let code = set.code.clone();
            let missing = set.is_missing();
            toggles =
                toggles.child(set_toggle(("dialog-set", i), set, on, cx).on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(dialog) = v.dialog.as_mut() {
                        if on {
                            dialog.codes.retain(|c| *c != code);
                        } else if !missing {
                            dialog.codes.push(code.clone());
                        }
                    }
                    cx.notify();
                })));
        }
        if self.sets.list().is_empty() {
            toggles =
                toggles.child(div().text_color(c.text_placeholder).child("No sets yet: open one in an editor window."));
        }
        let name = card::play::auto_name(&dialog.codes);
        let editing = dialog.editing.clone();
        let say = match &editing {
            Some(_) => "A format still named after its sets is named after its new ones.".to_owned(),
            None => format!("It is called {name}; rename it from its right-click menu or its format.toml."),
        };
        let ok = crate::ui::small_button("dialog-ok", if editing.is_some() { "Save" } else { "Create Format" }, cx)
            .py_1()
            .px_3()
            .on_click(cx.listener(move |v, _, _, cx| {
                let codes = v.dialog.as_ref().map(|d| d.codes.clone()).unwrap_or_default();
                let result = match &editing {
                    Some(folder) => v.set_format_sets(folder, &codes, cx),
                    None => v.new_format(&codes, None, cx).map(drop),
                };
                if let Err(err) = result {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }));
        let cancel = crate::ui::small_button("dialog-cancel", "Cancel", cx).py_1().px_3().on_click(cx.listener(
            |v, _, _, cx| {
                v.dialog = None;
                cx.notify();
            },
        ));
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_start()
            .justify_center()
            .pt(pt(80.))
            .bg(hsla(0., 0., 0., 0.35))
            .child(
                div()
                    .id("sets-dialog")
                    .debug_selector(|| "sets-dialog".to_owned())
                    .w(pt(560.))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded(pt(8.))
                    .border_1()
                    .border_color(c.border)
                    .bg(c.panel_background)
                    .shadow_lg()
                    .child(div().text_size(pt(17.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_color(c.text_muted).child("Pick the sets whose cards its decks are built from."))
                    .child(toggles)
                    .child(div().text_color(c.text_muted).child(say))
                    .child(div().flex().flex_row().gap_2().justify_end().child(cancel).when(true, |el| el.child(ok))),
            )
    }
}
