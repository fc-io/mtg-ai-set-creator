//! A collection's `format.toml`, as a page: the sets its decks may use, real
//! Magic ones too, with how far a download is, and Edit Sets… to pick others
//! ([`crate::magic_set::dialog`]): the Preview of the file's tab (`card_tab/play.rs`), whose TOML
//! is beside it. The collection's name is on `collection.toml`'s
//! ([`super::CollectionPage`]).
//!
//! What it shows of its files is kept, not read at each frame: read as it
//! opens, then taken from the workspace each time that reads the library
//! ([`FormatPage::take`]). What it shows of the downloads is kept too, and
//! drawn again only when that changes, not at each tick of their progress.
use std::collections::{HashMap, HashSet};

use card::play::{Collection, FORMAT_FILE, KnownSet, Library, Sets};
use gpui_kit::*;

use crate::magic_set::jobs::{Jobs, State, jobs};
use crate::theme;
use crate::zoom::pt;

pub(crate) enum FormatPageEvent {
    /// Edit Sets…: the picker of the format's sets.
    EditSets,
    /// Magic sets it lists that aren't here: each its codes at Scryfall and
    /// here, and its name.
    Download(Vec<(String, String, String)>),
}

/// One of the format's sets, as the page shows it.
#[derive(Clone, Debug, PartialEq)]
struct Chip {
    code: String,
    label: String,
    /// Its folder is on this computer.
    here: bool,
    /// Its code at Scryfall, for a Magic set.
    scryfall: Option<String>,
    /// What the format calls it.
    name: String,
}

/// What the downloads say of the format's Magic sets, by their codes at
/// Scryfall: those on their way ("waiting", "downloading"), and those
/// begun that stopped (Resume).
#[derive(Clone, Debug, Default, PartialEq)]
struct Downloads {
    way: HashMap<String, &'static str>,
    begun: HashSet<String>,
}

impl Downloads {
    /// As [`crate::magic_set::jobs::on_its_way`] and
    /// [`crate::magic_set::jobs::download_word`] say, for the sets `wanted`.
    fn of(jobs: &Jobs, wanted: &HashSet<&str>) -> Downloads {
        let mut downloads = Downloads::default();
        for job in jobs.list.iter().filter(|job| wanted.contains(job.info.code.as_str())) {
            let code = job.info.code.clone();
            match job.state {
                State::Waiting => {
                    downloads.way.insert(code, "waiting");
                }
                State::Running => {
                    downloads.way.entry(code).or_insert("downloading");
                }
                State::Stopped | State::Failed(_) | State::AwaitingData(_) => {
                    downloads.begun.insert(code);
                }
                State::Done(_) => {}
            }
        }
        downloads
    }
}

pub struct FormatPage {
    library: Library,
    folder: String,
    collection: Option<Collection>,
    chips: Vec<Chip>,
    downloads: Downloads,
    /// The downloads, whose state it shows.
    _jobs: Subscription,
    /// Tests only: how many times it read its files itself.
    #[cfg(test)]
    pub(crate) reads: usize,
}

impl EventEmitter<FormatPageEvent> for FormatPage {}

impl FormatPage {
    pub(crate) fn new(library: Library, folder: &str, cx: &mut Context<Self>) -> Self {
        let jobs = jobs(cx);
        let _jobs = cx.observe(&jobs, |this, jobs, cx| {
            let downloads = Downloads::of(jobs.read(cx), &this.magic_sets());
            if downloads != this.downloads {
                this.downloads = downloads;
                cx.notify();
            }
        });
        let (collection, sets) = (library.collection(folder).ok(), library.sets().0);
        let mut page = Self {
            library,
            folder: folder.to_owned(),
            collection: None,
            chips: Vec::new(),
            downloads: Downloads::default(),
            _jobs,
            #[cfg(test)]
            reads: 1,
        };
        page.take(collection, &sets, cx);
        page
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    pub(crate) fn collection_name(&self) -> String {
        self.collection.as_ref().map_or_else(|| self.folder.clone(), |collection| collection.name.clone())
    }

    /// The collection's folder is `new` now, if it was `old`: read again.
    pub(crate) fn refolder(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if self.folder == old {
            self.folder = new.to_owned();
            let (collection, sets) = (self.library.collection(new).ok(), self.library.sets().0);
            #[cfg(test)]
            {
                self.reads += 1;
            }
            self.take(collection, &sets, cx);
        }
        cx.notify();
    }

    /// The collection and the sets as the library has them now (the
    /// workspace read it): shown from now on.
    pub(crate) fn take(&mut self, collection: Option<Collection>, sets: &Sets, cx: &mut Context<Self>) {
        let chips = match &collection {
            Some(collection) => chips(collection, sets),
            None => Vec::new(),
        };
        if collection == self.collection && chips == self.chips {
            return;
        }
        (self.collection, self.chips) = (collection, chips);
        let jobs = jobs(cx);
        self.downloads = Downloads::of(jobs.read(cx), &self.magic_sets());
        cx.notify();
    }

    /// The codes at Scryfall of its Magic sets that aren't here.
    fn magic_sets(&self) -> HashSet<&str> {
        self.chips.iter().filter(|chip| !chip.here).filter_map(|chip| chip.scryfall.as_deref()).collect()
    }

    /// How a Magic set that isn't here is on its way, if it is.
    fn on_its_way(&self, chip: &Chip) -> Option<&'static str> {
        chip.scryfall.as_ref().and_then(|code| self.downloads.way.get(code).copied())
    }

    /// What is said of a set beside its name: nothing for one that is here.
    fn state_of(&self, chip: &Chip) -> Option<&'static str> {
        match (chip.here, &chip.scryfall) {
            (true, _) => None,
            (false, Some(_)) => Some(self.on_its_way(chip).unwrap_or("not downloaded")),
            (false, None) => Some("not on this computer"),
        }
    }

    /// Tests only: each set's code and what is said of it.
    #[cfg(test)]
    pub(crate) fn said(&self) -> Vec<(String, Option<&'static str>)> {
        self.chips.iter().map(|chip| (chip.code.clone(), self.state_of(chip))).collect()
    }
}

/// Each of the format's sets as the page shows it.
fn chips(collection: &Collection, sets: &Sets) -> Vec<Chip> {
    let format = &collection.format;
    let chip = |code: &String| {
        let here = sets.get(code).filter(|set| !set.is_missing());
        Chip {
            code: code.clone(),
            label: here.map_or_else(|| format.set_label(code), KnownSet::label),
            here: here.is_some(),
            scryfall: format.magic_set(code).map(str::to_owned),
            name: format.set_name(code).unwrap_or(code).to_owned(),
        }
    };
    format.sets.iter().map(chip).collect()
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
        let unread = card::play::Format::default();
        let format = self.collection.as_ref().map_or(&unread, |collection| &collection.format);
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
        for set in &self.chips {
            chips = chips.child(chip(&set.code, set.label.clone(), self.state_of(set), cx));
        }
        if self.chips.is_empty() {
            chips = chips.child(div().text_color(c.text_placeholder).child("No sets yet."));
        }
        let edit = crate::ui::small_button("format-edit-sets", edit_label, cx)
            .debug_selector(|| "format-edit-sets".into())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FormatPageEvent::EditSets)));
        // Magic sets it lists that aren't here: shared by someone else, or
        // their download was cut short. Those asked for already are on
        // their way.
        let gone: Vec<(String, String, String)> = self
            .chips
            .iter()
            .filter(|set| !set.here && self.on_its_way(set).is_none())
            .filter_map(|set| Some((set.scryfall.clone()?, set.code.clone(), set.name.clone())))
            .collect();
        let mut missing = div().flex().flex_col().gap_1();
        for (ix, set) in gone.iter().enumerate() {
            let row = div().flex().flex_row().items_center().gap_2();
            let word = if self.downloads.begun.contains(&set.0) { "Resume" } else { "Download" };
            let get = crate::ui::small_button(("format-download", ix), word, cx);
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
