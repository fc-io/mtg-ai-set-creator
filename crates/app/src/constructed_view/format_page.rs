//! A format's `format.toml`, as a page (as the editor's `set.toml` has
//! one): its name (Enter renames it, and its folder), its sets (each a
//! toggle) and where its file is: the Preview of the file's tab
//! (`card_tab/play.rs`), whose TOML is beside it.
use card::play::{Format, Library};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;

pub(crate) enum FormatPageEvent {
    Rename(String),
    SetSets(Vec<String>),
    /// Magic sets it lists that aren't here: each its codes at Scryfall and
    /// here, and its name.
    Download(Vec<(String, String, String)>),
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
        // Magic sets it lists that aren't here: shared by someone else, or
        // their download was cut short.
        let gone: Vec<(String, String, String)> = format
            .iter()
            .flat_map(|format| format.sets.iter().map(move |code| (format, code)))
            .filter(|(_, code)| sets.get(code).is_none_or(card::play::KnownSet::is_missing))
            .filter_map(|(format, code)| {
                let name = format.set_name(code).unwrap_or(code).to_owned();
                Some((format.magic_set(code)?.to_owned(), code.clone(), name))
            })
            .collect();
        // Those asked for already are on their way.
        let gone: Vec<_> = gone.into_iter().filter(|set| !crate::magic_set::jobs::coming(&set.0, cx)).collect();
        let mut missing = div().flex().flex_col().gap_1();
        for (ix, set) in gone.iter().enumerate() {
            let row = div().flex().flex_row().items_center().gap_2();
            let get =
                crate::ui::small_button(("format-download", ix), crate::magic_set::jobs::download_word(&set.0, cx), cx);
            let one = vec![set.clone()];
            missing =
                missing.child(row.child(format!("{} ({}): not downloaded", set.2, set.1)).child(
                    get.on_click(cx.listener(move |_, _, _, cx| cx.emit(FormatPageEvent::Download(one.clone())))),
                ));
        }
        if gone.len() > 1 {
            let all = crate::ui::small_button("format-download-all", "Download All", cx);
            let all = all.on_click(cx.listener(move |_, _, _, cx| cx.emit(FormatPageEvent::Download(gone.clone()))));
            missing = missing.child(div().flex().flex_row().child(all));
        }
        page = page
            .child(div().text_color(c.text_muted).child("Sets: the cards its decks are built from"))
            .child(toggles)
            .child(missing);
        div().id("format-page").size_full().overflow_y_scroll().bg(c.editor_background).child(page)
    }
}
