//! A collection's `format.toml`, as a page: the sets its decks may use, real
//! Magic ones too, with how far a download is, and Edit Sets… to pick others
//! ([`crate::magic_set::dialog`]): the Preview of the file's tab (`card_tab/play.rs`), whose TOML
//! is beside it. The collection's name is on `collection.toml`'s
//! ([`super::CollectionPage`]).
use card::play::{Collection, FORMAT_FILE, Library};
use gpui_kit::*;

use crate::magic_set::jobs::{jobs, on_its_way};
use crate::theme;
use crate::zoom::pt;

pub(crate) enum FormatPageEvent {
    /// Edit Sets…: the picker of the format's sets.
    EditSets,
    /// Magic sets it lists that aren't here: each its codes at Scryfall and
    /// here, and its name.
    Download(Vec<(String, String, String)>),
}

pub struct FormatPage {
    library: Library,
    folder: String,
    /// The downloads, whose state it shows.
    _jobs: Subscription,
}

impl EventEmitter<FormatPageEvent> for FormatPage {}

impl FormatPage {
    pub(crate) fn new(library: Library, folder: &str, cx: &mut Context<Self>) -> Self {
        let jobs = jobs(cx);
        let _jobs = cx.observe(&jobs, |_, _, cx| cx.notify());
        Self { library, folder: folder.to_owned(), _jobs }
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

/// A set of the format's: its name and code, and what is to be said of one
/// that isn't here.
fn chip(code: &str, label: String, state: Option<&'static str>, cx: &App) -> Div {
    let c = theme::colors(cx);
    let selector = format!("format-chip {code}");
    let chip = div().debug_selector(move || selector).flex().flex_row().gap_1().px_3().py_1().rounded(px(4.));
    let state = state.map(|state| div().text_color(c.text_muted).child(format!("· {state}")));
    chip.border_1().border_color(c.border).bg(c.element_background).child(label).children(state)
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
        let mut edit_label = "Edit Sets…";
        if let Some(applied) = &format.official {
            if let Some(preset) = applied.preset() {
                let date = preset.wizards.as_deref().unwrap_or("not listed");
                let app = &preset.updated;
                let title = format!(
                    "{} · Sets applied: {} · App data: {app} · Wizards B&R: {date}",
                    preset.name, applied.updated
                );
                page = page.child(div().text_color(c.text_accent).child(title));
                if applied.update_available() {
                    edit_label = "Update Format…";
                    page = page.child(crate::ui::note("New format data is available. Review its sets before saving. Card checks already use the latest data.",cx));
                }
            } else {
                page = page.child(crate::ui::note(
                    format!("Unknown format: {}. Update the app to check these cards.", applied.id),
                    cx,
                ));
            }
        }
        let mut chips = div().flex().flex_row().flex_wrap().gap_2();
        for code in &format.sets {
            let here = sets.get(code).filter(|set| !set.is_missing());
            let label = here.map_or_else(|| format.set_label(code), card::play::KnownSet::label);
            let state = match (here, format.magic_set(code)) {
                (Some(_), _) => None,
                (None, Some(scryfall)) => Some(on_its_way(scryfall, cx).unwrap_or("not downloaded")),
                (None, None) => Some("not on this computer"),
            };
            chips = chips.child(chip(code, label, state, cx));
        }
        if format.sets.is_empty() {
            chips = chips.child(div().text_color(c.text_placeholder).child("No sets yet."));
        }
        let edit = crate::ui::small_button("format-edit-sets", edit_label, cx)
            .debug_selector(|| "format-edit-sets".into())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FormatPageEvent::EditSets)));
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
        let gone: Vec<_> = gone.into_iter().filter(|set| !on_its_way(&set.0, cx).is_some()).collect();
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
            .child(div().flex().flex_row().child(edit))
            .child(div().text_color(c.text_muted).child("The format's sets: the cards the collection's decks may use"))
            .child(chips)
            .child(missing);
        div().id("format-page").size_full().overflow_y_scroll().bg(c.editor_background).child(page)
    }
}
