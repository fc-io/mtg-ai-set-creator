//! A collection's `format.toml`, as a page: the sets its decks may use, each
//! a toggle: the Preview of the file's tab (`card_tab/play.rs`), whose TOML
//! is beside it. The collection's name is on `collection.toml`'s
//! ([`super::CollectionPage`]).
use card::play::{Collection, FORMAT_FILE, Library};
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

pub(crate) enum FormatPageEvent {
    /// Other sets picked.
    SetSets(Vec<String>),
    /// Magic sets it lists that aren't here: each its codes at Scryfall and
    /// here, and its name.
    Download(Vec<(String, String, String)>),
}

pub struct FormatPage {
    library: Library,
    folder: String,
}

impl EventEmitter<FormatPageEvent> for FormatPage {}

impl FormatPage {
    pub(crate) fn new(library: Library, folder: &str) -> Self {
        Self { library, folder: folder.to_owned() }
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    fn collection(&self) -> Option<Collection> {
        self.library.collection(&self.folder).ok()
    }

    pub(crate) fn collection_name(&self) -> String {
        self.collection().map_or_else(|| self.folder.clone(), |collection| collection.name)
    }

    /// The collection's folder is `new` now, if it was `old`.
    pub(crate) fn refolder(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if self.folder == old {
            self.folder = new.to_owned();
        }
        cx.notify();
    }
}

/// The top of the page of `file` of the collection called `name`.
pub(super) fn heading(name: &str, file: &str, place: &str, cx: &App) -> Div {
    let title = div().text_size(pt(20.)).font_weight(FontWeight::SEMIBOLD).child(format!("{name} · {file}"));
    let place = div().text_color(theme::colors(cx).text_muted).child(place.to_owned());
    div().flex().flex_col().gap_3().p_6().max_w(pt(760.)).child(title).child(place)
}

/// A set's toggle: ✓ when picked; a missing set can't be picked.
fn set_toggle(id: impl Into<ElementId>, set: &card::play::KnownSet, on: bool, cx: &App) -> Stateful<Div> {
    let c = theme::colors(cx);
    let missing = set.is_missing();
    let label = format!("{} {}{}", if on { "✓" } else { "+" }, set.label(), if missing { " (missing)" } else { "" });
    let code = set.code.clone();
    let el = crate::ui::small_button(id, label, cx).debug_selector(move || format!("set-toggle {code}")).py_1().px_3();
    match (on, missing) {
        (true, _) => el.text_color(c.text_accent).border_color(c.border_focused).bg(c.ghost_element_selected),
        (false, true) => el.text_color(c.text_placeholder),
        _ => el,
    }
}

impl Render for FormatPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let format = self.collection().map(|collection| collection.format).unwrap_or_default();
        let (sets, _) = self.library.sets();
        let place = format!("{} in the Play library", Library::format_rel(&self.folder));
        let mut page = heading(&self.collection_name(), FORMAT_FILE, &place, cx);
        if let Some(error) = &format.error {
            page = page.child(div().text_color(c.error).child(error.clone()));
        }
        let mut toggles = div().flex().flex_row().flex_wrap().gap_2();
        for (i, set) in sets.list().iter().enumerate() {
            let on = format.sets.contains(&set.code);
            let (code, picked) = (set.code.clone(), format.sets.clone());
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
            .sets
            .iter()
            .filter(|code| sets.get(code).is_none_or(card::play::KnownSet::is_missing))
            .filter_map(|code| {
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
            .child(div().text_color(c.text_muted).child("The format's sets: the cards the collection's decks may use"))
            .child(toggles)
            .child(missing);
        div().id("format-page").size_full().overflow_y_scroll().bg(c.editor_background).child(page)
    }
}
