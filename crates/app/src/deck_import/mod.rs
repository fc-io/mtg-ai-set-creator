//! Paste Deck List… and Import Deck…: another program's deck list (a
//! Cockatrice `.cod`, or text) made into a new deck of a collection. Pasted, it
//! has a text box; from a file, the file's name. Beside it is what it will
//! become: the deck's name, its counts, and the lines that need the person
//! (a card several of the format's sets have, a name none of them has).
//! Nothing is written until Create Deck, which makes one new deck, one step
//! in its collection's history ([`Library::new_deck_from_in`]), and gives the
//! collection the sets added here for the cards it lacked.
//!
//! Reading and matching are `card::deck_list`'s; the format's cards are the
//! collection's shared pool's (`crate::shared_pool`), made into a catalog
//! in the background when the dialog opens; the library's other sets,
//! which say where a card the format lacks is, only once a line needs them.

use std::collections::BTreeMap;
use std::path::Path;

#[cfg(test)]
mod perf_tests;
mod shared;

use anyhow::{Context as _, Result, ensure};
use card::SetMeta;
use card::deck_list::{self, Catalog, Choices, Draft, Found, Pick, Row, matching};
use card::decks::{DeckFile, Part, split_key};
use card::magic_set::cover::Wanted;
use std::sync::Arc;

use card::play::{Collection, Library, Pool};
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::shared_pool::{self, SharedPool};
use crate::theme;
use crate::ui::{note, small_button};
use shared::Github;
#[cfg(test)]
pub use shared::{Shared, SharedSet, set_shared};

/// The most lines needing the person that are drawn; the rest are counted.
const MAX_SHOWN: usize = 60;

pub enum ImportEvent {
    /// Create Deck: the deck to make, and what was capped or left out.
    Create(Box<Made>),
    /// Find Sets With This Card…, or for all that are missing.
    FindSets(Vec<Wanted>),
    Dismiss,
}

/// A deck to make, in the folder `dir` of a collection's decks.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub collection: String,
    pub dir: String,
    pub name: String,
    pub deck: DeckFile,
    /// The sets the collection gets with it, by code.
    pub sets: Vec<String>,
    pub notes: Vec<String>,
}

impl EventEmitter<ImportEvent> for DeckImport {}

/// The format's cards, read.
#[derive(Default)]
struct Known {
    pool: Arc<Pool>,
    sets: BTreeMap<String, SetMeta>,
    catalog: Catalog,
    /// The sets' basic lands, for those a list names no set of.
    lands: card::decks::BasicLands,
}

/// The cards of the library's other sets, by name, and those sets' names by
/// code: where a card the format lacks is.
#[derive(Default)]
struct Others {
    catalog: Catalog,
    sets: BTreeMap<String, String>,
}

impl Known {
    /// The cards of `codes`: `base`'s (the collection's shared pool), and
    /// those of the other sets of `codes`, read now.
    fn read(library: &Library, base: Arc<Pool>, codes: &[String]) -> Known {
        let (sets, _) = library.sets();
        let extra: Vec<String> = codes.iter().filter(|code| !base.codes().contains(code)).cloned().collect();
        let pool = match extra.is_empty() {
            true => base,
            false => Arc::new(base.with(&Pool::load_unstamped(&sets, &extra))),
        };
        let metas = sets.roots_of(codes).into_iter();
        let metas: BTreeMap<String, SetMeta> =
            metas.filter_map(|(code, root)| Some((code, card::project::load_set(&root).ok()?))).collect();
        let catalog = Catalog::new(&pool.cards, &metas);
        let lands = card::decks::BasicLands::new(&pool.cards, &metas, codes);
        Known { pool, sets: metas, catalog, lands }
    }
}

impl Others {
    /// The library's sets but `codes`, read now.
    fn read(library: &Library, codes: &[String]) -> Others {
        let (sets, _) = library.sets();
        let rest = sets.list().iter().filter(|set| !set.is_missing() && !codes.contains(&set.code));
        let rest: Vec<String> = rest.map(|set| set.code.clone()).collect();
        let metas_of_rest: BTreeMap<String, SetMeta> = sets
            .roots_of(&rest)
            .into_iter()
            .filter_map(|(code, root)| Some((code, card::project::load_set(&root).ok()?)))
            .collect();
        let catalog = Catalog::new(&Pool::load_unstamped(&sets, &rest).cards, &metas_of_rest);
        let sets = metas_of_rest.into_iter().map(|(code, meta)| (code, meta.name)).collect();
        Others { catalog, sets }
    }
}

impl Known {
    /// A card's name, and its set's when `with_set`.
    fn label(&self, key: &str, with_set: bool) -> String {
        let name = self.pool.get(key).map_or_else(|| key.to_owned(), |card| card.full_name());
        let code = split_key(key).map_or("", |(code, _)| code);
        let set = self.sets.get(code).map(|set| set.name.trim()).filter(|name| !name.is_empty()).unwrap_or(code);
        if with_set { format!("{name} ({set})") } else { set.to_owned() }
    }
}

/// Where the list comes from.
enum Source {
    /// The text box.
    Paste(Entity<TextareaState>),
    /// A file: its name and text.
    File(String, deck_list::DeckList),
}

pub struct DeckImport {
    library: Library,
    collection: Collection,
    /// Sets to add to the collection with this deck, by code: it gets them when
    /// the deck is made, and not before.
    extra: Vec<String>,
    /// The folder of the collection's decks the deck goes in (`""`: `decks/`).
    dir: String,
    source: Source,
    name: Entity<InputState>,
    /// The name the list gave last: the box follows it until typed in.
    given: String,
    known: Option<Known>,
    /// The collection's shared pool, which `known` is made of once read.
    shared: Entity<SharedPool>,
    /// The library's other sets, once a line needs them, and their read.
    others: Option<Others>,
    reading_others: Option<Task<()>>,
    choices: Choices,
    /// The list as it stands, matched once the cards are read.
    draft: Option<Draft>,
    /// What looking cards up found, by name.
    learned: BTreeMap<String, String>,
    /// The account's sets on GitHub, once asked for.
    github: Option<Github>,
    /// Why the text is no list, or the deck wasn't made.
    error: Option<String>,
    focus: FocusHandle,
    _reading: Task<()>,
    _inputs: Vec<Subscription>,
    _shared: Subscription,
}

/// A deck list's file read: its deck's name, without one the file's.
pub fn read_file(path: &Path) -> Result<deck_list::DeckList> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let meta = std::fs::metadata(path).with_context(|| format!("Can't read {name}"))?;
    ensure!(meta.is_file(), "{name} isn't a file.");
    ensure!(meta.len() <= deck_list::MAX_BYTES as u64, "{name} is too large for a deck list.");
    let bytes = std::fs::read(path).with_context(|| format!("Can't read {name}"))?;
    let mut list = deck_list::read(&bytes).with_context(|| format!("Can't import {name}"))?;
    if list.name.is_empty() {
        list.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    }
    Ok(list)
}

impl DeckImport {
    /// The dialog for a list into the folder `dir` of `collection`'s decks:
    /// pasted, or `file`'s (its name and list, [`read_file`]).
    pub fn new(
        library: Library,
        collection: Collection,
        dir: String,
        file: Option<(String, deck_list::DeckList)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Imported Deck"));
        let mut inputs = Vec::new();
        let source = match file {
            Some((file, list)) => Source::File(file, list),
            None => {
                let hint = "4 Shock\n2 Owl (SWE) 12\n\nSideboard\n1 Troll";
                let text = cx.new(|cx| TextareaState::new(window, cx).placeholder(hint).rows(18));
                inputs.push(cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(window, cx);
                    }
                }));
                text.update(cx, |text, cx| text.focus(window, cx));
                Source::Paste(text)
            }
        };
        let shared = shared_pool::of(&library, &collection.folder, cx);
        let observed = Self::observe(&shared, window, cx);
        let mut this = DeckImport {
            shared,
            others: None,
            reading_others: None,
            _shared: observed,
            library,
            collection,
            extra: Vec::new(),
            learned: BTreeMap::new(),
            github: None,
            dir,
            source,
            name,
            given: String::new(),
            known: None,
            choices: Choices::new(),
            draft: None,
            error: None,
            focus: cx.focus_handle(),
            _reading: Task::ready(()),
            _inputs: inputs,
        };
        if let Source::File(..) = this.source {
            this.focus.focus(window, cx);
        }
        this.refresh(window, cx);
        this.read_cards(window, cx);
        this
    }

    /// Reads the cards once the collection's are.
    fn observe(shared: &Entity<SharedPool>, window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        cx.observe_in(shared, window, |this: &mut Self, shared, window, cx| {
            if this.known.is_none() && shared.read(cx).complete().is_some() {
                this.read_cards(window, cx);
            }
        })
    }

    /// The cards it matches the list against, once read.
    #[cfg(test)]
    pub fn known_pool(&self) -> Option<Arc<Pool>> {
        self.known.as_ref().map(|known| known.pool.clone())
    }

    /// The folder of the collection the deck is for.
    pub fn collection_folder(&self) -> &str {
        &self.collection.folder
    }

    /// Reads the cards of the format's sets and of those it is to get, once
    /// the collection's shared pool is read.
    fn read_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base) = self.shared.read(cx).complete().cloned() else { return };
        let library = self.library.clone();
        let codes: Vec<String> = self.collection.format.sets.iter().chain(&self.extra).cloned().collect();
        let read = cx.background_spawn(async move { Known::read(&library, base, &codes) });
        self._reading = cx.spawn_in(window, async move |this, cx| {
            let known = read.await;
            this.update_in(cx, |this, window, cx| {
                this.known = Some(known);
                this.refresh(window, cx);
            })
            .ok();
        });
    }

    /// Gives the collection the set `code` with this deck.
    pub fn add_set(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.collection.format.sets.iter().chain(&self.extra).any(|have| have == code) {
            return;
        }
        self.extra.push(code.to_owned());
        self.read_cards(window, cx);
        cx.notify();
    }

    /// The collection has changed under the dialog: its folder and sets now.
    pub fn set_collection(&mut self, collection: Collection, window: &mut Window, cx: &mut Context<Self>) {
        self.extra.retain(|code| !collection.format.sets.contains(code));
        if collection.folder != self.collection.folder {
            self.shared = shared_pool::of(&self.library, &collection.folder, cx);
            self._shared = Self::observe(&self.shared, window, cx);
        }
        self.collection = collection;
        self.read_cards(window, cx);
    }

    /// Keeps what a lookup found of cards, to say on their rows.
    pub fn learned(&mut self, said: &[(String, String)], cx: &mut Context<Self>) {
        self.learned.extend(said.iter().map(|(name, said)| (matching::normal(name), said.clone())));
        cx.notify();
    }

    /// Says why the deck wasn't made.
    pub fn failed(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why);
        cx.notify();
    }

    /// Find Sets for all that are missing.
    pub fn find_all(&self, cx: &mut Context<Self>) {
        cx.emit(ImportEvent::FindSets(self.wanted()));
    }

    /// The cards no set of the format has, to look for.
    fn wanted(&self) -> Vec<Wanted> {
        let missing = self.draft.iter().flat_map(|draft| draft.missing());
        missing.map(|row| Wanted { name: row.entry.name.clone(), set: row.entry.set.clone() }).collect()
    }

    /// Reads the list again and looks its cards up.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let list = match &self.source {
            Source::File(_, list) => Some(Ok(list.clone())),
            Source::Paste(text) => {
                let text = text.read(cx).value();
                (!text.trim().is_empty()).then(|| deck_list::parse(&text))
            }
        };
        self.draft = match (list, &self.known) {
            (None, _) => None,
            (Some(Err(err)), _) => {
                self.error = Some(format!("{err:#}"));
                None
            }
            (Some(Ok(list)), known) => {
                let name = list.name.clone();
                if name != self.given {
                    // The name typed in the box stays.
                    if self.name.read(cx).value().as_ref() == self.given {
                        self.name.update(cx, |input, cx| input.set_value(name.clone(), window, cx));
                    }
                    self.given = name;
                }
                known.as_ref().map(|known| Draft::new(list, &known.catalog, &self.choices))
            }
        };
        self.read_others(cx);
        cx.notify();
    }

    /// Reads the library's other sets in the background, once a line needs
    /// them: a card the format lacks.
    fn read_others(&mut self, cx: &mut Context<Self>) {
        let missing = self.draft.as_ref().is_some_and(|draft| !draft.missing().is_empty());
        if !missing || self.others.is_some() || self.reading_others.is_some() {
            return;
        }
        let library = self.library.clone();
        let codes = self.collection.format.sets.clone();
        let read = cx.background_spawn(async move { Others::read(&library, &codes) });
        self.reading_others = Some(cx.spawn(async move |this, cx| {
            let others = read.await;
            this.update(cx, |this, cx| {
                (this.others, this.reading_others) = (Some(others), None);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Puts `text` in the box, as pasting does.
    #[cfg(any(test, feature = "screenshot"))]
    pub fn paste(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Source::Paste(input) = &self.source {
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        }
        self.refresh(window, cx);
    }

    /// What the rows say a lookup found.
    #[cfg(test)]
    pub fn rows_say(&self) -> Vec<String> {
        let rows = self.draft.iter().flat_map(|draft| draft.missing());
        rows.filter_map(|row| self.said_of(row).map(str::to_owned)).collect()
    }

    /// What the dialog says under and over its preview.
    #[cfg(test)]
    pub fn says(&self) -> (Option<String>, Option<String>) {
        (self.waits_for(), self.error.clone())
    }

    /// Takes `pick` for every line called `name`.
    fn choose(&mut self, name: &str, pick: Option<Pick>, window: &mut Window, cx: &mut Context<Self>) {
        let name = matching::normal(name);
        match pick {
            Some(pick) => self.choices.insert(name, pick),
            None => self.choices.remove(&name),
        };
        self.refresh(window, cx);
    }

    /// Why Create Deck can't be pressed; `None` when it can.
    fn waits_for(&self) -> Option<String> {
        let Some(draft) = &self.draft else {
            return Some(match (&self.error, &self.source) {
                (Some(_), _) => "There is no deck in this list yet.".into(),
                (None, _) if self.known.is_none() => "Reading the format's cards…".into(),
                _ => "Paste a deck list first.".into(),
            });
        };
        match draft.unchosen()[..] {
            [] => None,
            [one] => Some(format!("Choose which {one} it is.")),
            [one, ..] => Some(format!("Choose which {one} it is, and {} more.", draft.unchosen().len() - 1)),
        }
    }

    /// Create Deck: one new deck, never over another.
    pub fn create(&mut self, cx: &mut Context<Self>) {
        if self.waits_for().is_some() {
            return;
        }
        let Some(draft) = &self.draft else { return };
        let (mut deck, capped) = draft.deck();
        if let Some(known) = &self.known {
            deck.presets_to(&known.lands.picks(&deck, &known.pool.cards));
        }
        let typed = self.name.read(cx).value().trim().to_owned();
        let name = if typed.is_empty() { deck.name.clone() } else { typed };
        let read = draft.list.problems.iter().map(|problem| problem.message.clone());
        cx.emit(ImportEvent::Create(Box::new(Made {
            collection: self.collection.folder.clone(),
            dir: self.dir.clone(),
            name,
            deck,
            sets: self.extra.clone(),
            notes: read.chain(capped).collect(),
        })));
    }

    /// The buttons to choose with for a line, and what it becomes without.
    fn render_row(&self, ix: usize, row: &Row, known: &Known, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let (keys, ask, with_set) = match &row.found {
            Found::Choose(keys) => (keys.as_slice(), "In several sets. Which one?".to_owned(), false),
            Found::Missing(close) if close.is_empty() => {
                (&[][..], "Not in the format's sets: will be added as a card with only a name.".to_owned(), true)
            }
            Found::Missing(close) => (close.as_slice(), "Not in the format's sets. Did you mean…".to_owned(), true),
            _ => return div(),
        };
        let alternate_art = {
            let mut sets: Vec<String> = keys.iter().map(|key| known.label(key, false)).collect();
            sets.dedup();
            sets.len() < keys.len()
        };
        let button = |id: usize, label: String, on: bool| {
            small_button(("import-pick", ix * 100 + id), label.clone(), cx)
                .debug_selector(move || format!("import-pick {label}"))
                .when(on, |el| {
                    el.text_color(colors.text_accent)
                        .border_color(colors.border_focused)
                        .bg(colors.ghost_element_selected)
                })
        };
        let mut buttons = div().flex().flex_row().flex_wrap().gap_1();
        for (n, key) in keys.iter().enumerate() {
            let mut label = known.label(key, with_set);
            // Two cards of one name in one set: by their files.
            if !with_set && alternate_art {
                label = format!("{label}: {}", split_key(key).map_or(key.as_str(), |(_, id)| id));
            }
            let pick = Pick::Card(key.clone());
            let on = row.pick.as_ref() == Some(&pick);
            let name = row.entry.name.clone();
            buttons = buttons.child(button(n, label, on).on_click(cx.listener(move |this, _, window, cx| {
                this.choose(&name, Some(pick.clone()), window, cx);
            })));
        }
        if matches!(&row.found, Found::Missing(close) if !close.is_empty()) {
            let name = row.entry.name.clone();
            buttons = buttons.child(
                button(keys.len(), "Only the name".into(), row.is_missing())
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(&name, None, window, cx))),
            );
        }
        let line = row.entry.line.map(|line| format!("line {line}")).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .py_1()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1().child(format!("{} {}", row.entry.count, row.entry.name)))
                    .child(note(line, cx)),
            )
            .child(note(ask, cx))
            .children(self.said_of(row).map(|said| div().text_color(colors.text_accent).child(said.to_owned())))
            .when(!keys.is_empty(), |el| el.child(buttons))
            .children(row.is_missing().then(|| self.render_offers(ix, row, cx)))
    }

    /// What a lookup found of a card that is still missing.
    pub fn said_of(&self, row: &Row) -> Option<&str> {
        let said = self.learned.get(&matching::normal(&row.entry.name));
        said.filter(|_| row.is_missing()).map(String::as_str)
    }

    /// Where a card the collection hasn't may come from: another set on this
    /// computer, one of the account's on GitHub, a Magic set.
    fn render_offers(&self, ix: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        let mut offers = div().flex().flex_row().flex_wrap().gap_1();
        let others = self.others.as_ref();
        let keys = match others.map(|others| others.catalog.find(&row.entry)) {
            Some(Found::Card(key)) => vec![key],
            Some(Found::Choose(keys)) => keys,
            _ => Vec::new(),
        };
        let mut codes: Vec<&str> = keys.iter().filter_map(|key| Some(split_key(key)?.0)).collect();
        // A set given to the collection here is in the format's cards now.
        codes.retain(|code| !self.extra.iter().any(|extra| extra == code));
        codes.dedup();
        for (n, code) in codes.into_iter().take(4).enumerate() {
            let name = others.and_then(|others| others.sets.get(code)).filter(|name| !name.trim().is_empty());
            let (label, code) = (format!("Add {} to the Collection", name.map_or(code, |name| name)), code.to_owned());
            let selector = format!("import-add-set {code}");
            offers = offers.child(
                small_button(("import-add-set", ix * 10 + n), label, cx)
                    .debug_selector(move || selector.clone())
                    .on_click(cx.listener(move |this, _, window, cx| this.add_set(&code, window, cx))),
            );
        }
        if let Some(shared) = self.on_github(row) {
            let label = format!("Download {} from {}/{}", shared.set_name, shared.owner, shared.name);
            offers = offers.child(
                small_button(("import-github", ix), label, cx)
                    .debug_selector(|| "import-github".into())
                    .on_click(cx.listener(move |this, _, window, cx| this.download(shared.clone(), window, cx))),
            );
        }
        let wanted = Wanted { name: row.entry.name.clone(), set: row.entry.set.clone() };
        let selector = format!("import-find {}", row.entry.name);
        offers.child(
            small_button(("import-find", ix), "Find Sets With This Card…", cx)
                .debug_selector(move || selector.clone())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(ImportEvent::FindSets(vec![wanted.clone()])))),
        )
    }

    fn render_preview(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let mut out = div().flex().flex_col().flex_1().min_w_0().gap_2();
        out = out.child(note("Name", cx)).child(Input::new(&self.name));
        let into = if self.dir.is_empty() { String::new() } else { format!(" ▸ {}", self.dir.replace('/', " ▸ ")) };
        out = out.child(note(format!("In {}{into}", self.collection.name), cx));
        if let Some(error) = &self.error {
            out = out.child(div().text_color(colors.error).child(error.clone()));
        }
        let (Some(draft), Some(known)) = (&self.draft, &self.known) else { return out };
        let counts = Part::ALL.into_iter().filter(|&part| part == Part::Main || draft.count(part) > 0);
        let counts: Vec<String> = counts.map(|part| format!("{}: {}", part.title(), draft.count(part))).collect();
        out = out.child(div().debug_selector(|| "import-counts".into()).child(counts.join(" · ")));
        let attention = draft.attention();
        let mut rows = div().id("import-rows").flex().flex_col().flex_1().min_h_0().overflow_y_scroll();
        for problem in &draft.list.problems {
            let line = problem.line.map(|line| format!("Line {line}: ")).unwrap_or_default();
            rows = rows.child(div().py_1().text_color(colors.text_accent).child(format!("{line}{}", problem.message)));
        }
        for (ix, row) in attention.iter().take(MAX_SHOWN).enumerate() {
            rows = rows.child(self.render_row(ix, row, known, cx));
        }
        if attention.len() > MAX_SHOWN {
            rows = rows.child(note(format!("And {} more", attention.len() - MAX_SHOWN), cx));
        }
        let say = match (attention.len(), draft.list.problems.is_empty()) {
            (0, true) => "Every card is in the format's sets.".to_owned(),
            (0, false) => "Every card is in the format's sets. Not read as written:".to_owned(),
            (n, _) => format!("{} to look at:", crate::ui::count(n, "card", "cards")),
        };
        let wanted = self.wanted();
        let mut find = div().flex().flex_row().flex_wrap().items_center().gap_2();
        if !wanted.is_empty() {
            let coded = wanted.iter().any(|card| card.set.is_some());
            if wanted.len() > 1 {
                find = find.child(
                    small_button("import-find-all", format!("Find Sets for {} Missing Cards…", wanted.len()), cx)
                        .debug_selector(|| "import-find-all".into())
                        .on_click(cx.listener(|this, _, _, cx| this.find_all(cx))),
                );
            }
            if coded && self.github.is_none() && shared::signed_in(cx) {
                find = find.child(
                    small_button("import-look-github", "Look in My GitHub Sets", cx)
                        .debug_selector(|| "import-look-github".into())
                        .on_click(cx.listener(|this, _, _, cx| this.look_on_github(cx))),
                );
            }
            find = find.child(note("Find Sets looks the names up at Scryfall.", cx));
        }
        if !self.extra.is_empty() {
            let names = self.extra.iter().map(|code| known.sets.get(code).map_or(code.as_str(), |set| &set.name));
            let names = names.collect::<Vec<_>>().join(", ");
            out = out.child(note(format!("{names} will join {} with this deck.", self.collection.name), cx));
        }
        if let Some(Github::Busy(what)) = &self.github {
            out = out.child(note(what.clone(), cx));
        }
        out.child(note(say, cx)).child(rows).child(find)
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "escape" => cx.emit(ImportEvent::Dismiss),
            "enter" if keys.modifiers.secondary() => self.create(cx),
            "enter" if matches!(self.source, Source::File(..)) => self.create(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for DeckImport {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let waits = self.waits_for();
        let title = match &self.source {
            Source::Paste(_) => "Paste Deck List".to_owned(),
            Source::File(name, _) => format!("Import {name}"),
        };
        let pasted = match &self.source {
            Source::Paste(text) => Some(
                div()
                    .debug_selector(|| "import-text".into())
                    .w(px(330.))
                    .flex_none()
                    .child(crate::textarea_keys::textarea(text)),
            ),
            Source::File(..) => None,
        };
        let wide = pasted.is_some();
        let body = div().flex().flex_row().gap_4().h(px(430.)).children(pasted).child(self.render_preview(cx));
        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(note(waits.clone().unwrap_or_default(), cx)))
            .child(
                small_button("import-cancel", "Cancel", cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Dismiss))),
            )
            .child(
                small_button("import-create", "Create Deck", cx)
                    .debug_selector(|| "import-create".into())
                    .when(waits.is_some(), |el| el.opacity(0.5))
                    .when(waits.is_none(), |el| {
                        el.border_color(colors.border_focused).bg(colors.ghost_element_selected)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            );
        div()
            .id("deck-import-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(60.))
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .child(
                div()
                    .debug_selector(|| "deck-import".into())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(if wide { 780. } else { 480. }))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .bg(colors.panel_background)
                    .border_1()
                    .border_color(colors.border)
                    .rounded(px(8.))
                    .shadow_lg()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(body)
                    .child(buttons),
            )
    }
}
