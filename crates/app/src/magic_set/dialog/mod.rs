//! Add Magic Set…, in the set editor and in Constructed: Magic's sets from
//! Scryfall, searched by name, code or year, or by a card they have; and
//! Find Sets With This Card…, the same list of only the sets that have the
//! cards a deck lacks, the best first ([`cover::ranked`]) with the fewest
//! that have them all ticked. The downloads ([`super::jobs`]) go on when
//! it is closed.
//!
//! New Deck Collection… and Edit Format's Sets… are the same dialog too ([`Choose`]):
//! the sets picked among the person's own ([`Part::Yours`]) and Magic's
//! ([`Part::Magic`]), in any mix, shown as chips; a new collection is asked
//! its name there too ([`naming`]).
//!
//! Opening it is what asks Scryfall, or in the picker opening Magic Sets:
//! nothing is fetched before. The list of sets is kept, shown at once the
//! next time, and asked for anew when it is a day old.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use card::deck_list::matching::normal;
use card::magic_set::cover::{self, Wanted};
use card::magic_set::scryfall::{Group, ScryCard, SetInfo};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::jobs::{Jobs, State, jobs};
use super::{Own, code_problem, download, here};

mod catalog;
mod formats;
mod naming;
mod render;

fn installed_catalog(cx: &App) -> bool {
    super::jobs::library(cx).is_some_and(|lib| lib.details.is_some())
}

/// The most sets listed at once; the search finds the others.
const MAX_LISTED: usize = 120;
/// How old the kept list of sets may be before it is asked for anew.
const LIST_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The hint on sharing, wherever such a set is added.
pub const HINT: &str = "A Magic set stays on your computer: real Magic cards can't be republished, so it can't be \
                        shared on GitHub. Others can add the same set from Scryfall themselves.";

/// What the picker chose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// The collection whose format's sets they are; `None` for a new one.
    pub editing: Option<String>,
    /// The name of a new one, as it is in the field.
    pub name: Option<String>,
    /// Sets the library knows, by their codes there.
    pub sets: Vec<String>,
    /// Magic sets: each its code at Scryfall, the one it is to have here,
    /// and its name.
    pub magic: Vec<(String, String, String)>,
    pub official: Option<card::play::official::Applied>,
    pub download_later: bool,
}

/// A set of the person's, in the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yours {
    pub code: String,
    pub name: String,
    pub cards: usize,
    /// Its code at Scryfall, for a Magic set.
    pub scryfall: Option<String>,
    /// Whether it is on this computer.
    pub there: bool,
}

/// The picker's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Yours,
    Magic,
    Formats,
}

/// The dialog as the picker of a format's sets.
pub(super) struct Choose {
    title: String,
    editing: Option<String>,
    yours: Vec<Yours>,
    /// The codes chosen of them, in the order chosen.
    chosen: Vec<String>,
    part: Part,
}

pub enum MagicSetEvent {
    /// The picker's Create or Save.
    Chosen(Chosen),
    /// Download a set the format lists that isn't here, by its codes at
    /// Scryfall and here, and its name.
    Download(Vec<(String, String, String)>),
    /// These sets were asked for, by their codes at Scryfall: those to
    /// download are being downloaded, those here already are here.
    Wanted(Vec<String>),
    /// What the lookup found of cards, each with its name.
    Learned(Vec<(String, String)>),
    /// Open the set in this folder.
    Open(PathBuf),
    Dismiss,
}

impl EventEmitter<MagicSetEvent> for MagicSets {}

/// What was asked of Scryfall and came.
#[derive(Default)]
struct Cards {
    wanted: Vec<Wanted>,
    /// The sets each is printed in.
    printings: Vec<BTreeSet<String>>,
    /// Every set with any of them, the best first, with their places.
    ranked: Vec<(String, Vec<usize>)>,
}

pub struct MagicSets {
    catalog_open: bool,
    pending: Vec<(String, String, String)>,
    /// The format sets join, for the title.
    into: Option<String>,
    own: Vec<Own>,
    query: Entity<InputState>,
    /// Every set, newest first; `None` while they are fetched.
    sets: Option<Vec<SetInfo>>,
    /// Only the sets that have these cards.
    cards: Option<Cards>,
    /// The cards asked for last, to ask again.
    asked: Vec<Wanted>,
    busy: Option<&'static str>,
    error: Option<String>,
    /// Ticked, by code.
    picked: BTreeSet<String>,
    /// Whether the odd kinds of set are shown too.
    all_kinds: bool,
    /// The part of the list shown; `None` for all of it.
    group: Option<Group>,
    /// The picker, when it is one.
    choose: Option<Choose>,
    official: Option<card::play::official::Applied>,
    download_later: bool,
    details: Option<String>,
    /// A new collection's name.
    name: Option<naming::Naming>,
    /// When the list of sets came, and why it couldn't be asked for anew.
    listed_at: Option<SystemTime>,
    stale: Option<String>,
    /// The room left on the disk, in bytes, where it is known.
    room: Option<u64>,
    /// Other codes for sets whose own a set here has, by Scryfall's code.
    codes: BTreeMap<String, Entity<InputState>>,
    /// The codes a format calls sets by, which they must have here.
    named: BTreeMap<String, String>,
    /// How high the list is: less in a low window.
    list_height: Pixels,
    focus: FocusHandle,
    _loading: Option<Task<()>>,
    _refreshing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl MagicSets {
    /// The dialog: every set, or with `wanted` those that have the cards.
    /// `into`: the format they join. `own`: the sets on this computer.
    pub fn new(
        into: Option<String>,
        wanted: Vec<Wanted>,
        own: Vec<Own>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::blank(into, own, window, cx);
        this.load(wanted, window, cx);
        this
    }

    fn blank(into: Option<String>, own: Vec<Own>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Set name, code or year, or a card's name"));
        let on_query = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } if this.choose.is_none() && this.listed(cx).is_empty() => {
                this.find_typed(window, cx)
            }
            _ => {}
        });
        query.update(cx, |query, cx| query.focus(window, cx));
        let jobs = jobs(cx);
        let mut installed = jobs.read(cx).catalog.details.as_ref().map(|d| d.manifest.clone());
        let on_jobs = cx.observe_in(&jobs, window, move |this, jobs, window, cx| {
            let latest = jobs.read(cx).catalog.details.as_ref().map(|d| d.manifest.clone());
            if installed != latest {
                installed = latest;
                this.sets = None;
                this.stale = None;
                this.load(this.asked.clone(), window, cx);
            }
            cx.notify();
        });
        if installed_catalog(cx) {
            jobs.update(cx, |jobs, cx| jobs.check_catalog(false, cx));
        }
        let room = cx.background_spawn(async move { super::free_space(&crate::project::sets_dir()) });
        cx.spawn(async move |this, cx| {
            let room = room.await;
            this.update(cx, |this, cx| {
                this.room = room;
                cx.notify();
            })
            .ok();
        })
        .detach();
        MagicSets {
            catalog_open: false,
            pending: Vec::new(),
            into,
            own,
            query,
            sets: None,
            cards: None,
            asked: Vec::new(),
            busy: None,
            error: None,
            picked: BTreeSet::new(),
            all_kinds: false,
            group: Some(Group::Regular),
            choose: None,
            official: None,
            download_later: false,
            details: None,
            name: None,
            listed_at: None,
            stale: None,
            room: None,
            codes: BTreeMap::new(),
            named: BTreeMap::new(),
            list_height: px(330.),
            focus: cx.focus_handle(),
            _loading: None,
            _refreshing: None,
            _subscriptions: vec![on_query, on_jobs],
        }
    }

    /// The picker of a format's sets: of the format `editing`, which has
    /// `chosen`, or a new one.
    pub fn choose(
        title: String,
        editing: Option<String>,
        yours: Vec<Yours>,
        chosen: Vec<String>,
        own: Vec<Own>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::blank(None, own, window, cx);
        this.query.update(cx, |query, cx| query.set_placeholder("Search by name, code or year", window, cx));
        this.choose = Some(Choose { title, editing, yours, chosen, part: Part::Yours });
        this
    }

    /// Shows a part of the picker; Magic's sets are read when first shown.
    pub fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choose) = &mut self.choose {
            if matches!(part, Part::Formats) != matches!(choose.part, Part::Formats) {
                self.query.update(cx, |query, cx| {
                    query.set_value("", window, cx);
                    query.set_placeholder(
                        if part == Part::Formats { "Find a format" } else { "Search by name, code or year" },
                        window,
                        cx,
                    );
                });
            }
            choose.part = part;
        }
        if part == Part::Magic && self.sets.is_none() && self.busy.is_none() {
            self.load(Vec::new(), window, cx);
        }
        cx.notify();
    }

    /// Chooses, or no longer, the person's set `code`.
    pub fn toggle_yours(&mut self, code: &str, cx: &mut Context<Self>) {
        if let Some(choose) = &mut self.choose {
            match choose.chosen.iter().position(|have| have == code) {
                Some(at) => drop(choose.chosen.remove(at)),
                None => choose.chosen.push(code.to_owned()),
            }
        }
        cx.notify();
    }

    /// The person's set that is Scryfall's `code`, in the picker.
    fn yours_of(&self, code: &str) -> Option<&Yours> {
        self.choose.as_ref()?.yours.iter().find(|set| set.scryfall.as_deref() == Some(code))
    }

    /// The picker's Create or Save.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        if self.waits_for(cx).is_some() {
            return;
        }
        let Some(choose) = &self.choose else { return };
        let magic = self
            .picked
            .iter()
            .filter_map(|code| Some((code.clone(), self.local_code(code, cx), self.info(code)?.name.clone())));
        cx.emit(MagicSetEvent::Chosen(Chosen {
            editing: choose.editing.clone(),
            name: self.typed_name(cx),
            sets: choose.chosen.clone(),
            magic: magic.collect(),
            official: self.official.clone(),
            download_later: self.download_later,
        }));
    }

    /// What is wrong with the choice, from who was to use it.
    pub fn failed(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why);
        cx.notify();
    }

    /// As if this many bytes were free on the disk.
    #[cfg(test)]
    pub fn set_room(&mut self, bytes: u64) {
        self.room = Some(bytes);
    }

    /// How old the list of sets is: "As of 2026-12-27".
    pub fn age(&self) -> Option<String> {
        let day = super::day(self.listed_at?);
        Some(match &self.stale {
            Some(why) => format!("As of {day}. {why}"),
            None => format!("As of {day}"),
        })
    }

    /// Asks Scryfall for the list of sets anew.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if installed_catalog(cx) {
            jobs(cx).update(cx, |jobs, cx| jobs.check_catalog(true, cx));
            self.open_catalog(Vec::new(), window, cx);
            return;
        }
        let source = jobs(cx).read(cx).source();
        self.busy = Some("Asking Scryfall for Magic's sets…");
        let task = cx.background_spawn(async move { download::fresh_sets(&*source) });
        self._refreshing = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(sets) => {
                        this.sets = Some(sets);
                        (this.listed_at, this.stale) = (Some(SystemTime::now()), None);
                    }
                    // The kept list stays, with its date.
                    Err(err) if this.sets.is_some() => this.stale = Some(format!("{err:#}")),
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Fetches the sets, and which have the cards `wanted`, if any.
    fn load(&mut self, wanted: Vec<Wanted>, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.asked = wanted.clone();
        self.busy = Some(if wanted.is_empty() { "Reading Magic's sets…" } else { "Looking up cards…" });
        let source = jobs(cx).read(cx).source();
        let known = self.sets.clone();
        let task = cx.background_spawn(async move {
            let sets = match known {
                Some(sets) => (sets, None),
                None => match download::kept_sets(&*source) {
                    Some((sets, at)) => (sets, Some(at)),
                    None => (download::fresh_sets(&*source)?, Some(SystemTime::now())),
                },
            };
            let (sets, at) = sets;
            let names: Vec<String> = wanted.iter().map(|card| card.name.clone()).collect();
            let prints: Vec<ScryCard> = download::find_printings(&*source, &names)?;
            let playable: Vec<SetInfo> = sets.iter().filter(|set| set.is_playable()).cloned().collect();
            let printings = cover::printings(&wanted, &prints, &playable);
            anyhow::Ok((sets, at, wanted, printings))
        });
        self._loading = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok((sets, at, wanted, printings)) => {
                        this.listed_at = at.or(this.listed_at);
                        let old = this.listed_at.is_some_and(|at| at.elapsed().is_ok_and(|age| age > LIST_FOR));
                        if !wanted.is_empty() {
                            let ranked = cover::ranked(&printings, &sets);
                            this.picked =
                                cover::proposed(&wanted, &printings, &sets).into_iter().map(|(code, _)| code).collect();
                            this.cards = Some(Cards { wanted, printings, ranked });
                        }
                        this.sets = Some(sets);
                        let learned = this.learned();
                        if !learned.is_empty() {
                            cx.emit(MagicSetEvent::Learned(learned));
                        }
                        for code in this.picked.clone() {
                            this.ask_code(&code, window, cx);
                        }
                        if old && !installed_catalog(cx) {
                            this.refresh(window, cx);
                        }
                    }
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Ticks the set `scryfall`, to be called by `code` here, once the
    /// sets are read.
    pub fn preselect(&mut self, scryfall: &str, code: &str, cx: &mut Context<Self>) {
        self.picked.insert(scryfall.to_owned());
        self.named.insert(scryfall.to_owned(), code.to_owned());
        cx.notify();
    }

    /// Looks for the card named in the search box.
    fn find_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.query.read(cx).value().trim().to_owned();
        if name.is_empty() || self.busy.is_some() {
            return;
        }
        self.query.update(cx, |query, cx| query.set_value("", window, cx));
        self.load(vec![Wanted { name, set: None }], window, cx);
    }

    /// Back to every set.
    fn show_all(&mut self, cx: &mut Context<Self>) {
        self.cards = None;
        self.picked.clear();
        cx.notify();
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn info(&self, code: &str) -> Option<&SetInfo> {
        self.sets
            .iter()
            .flatten()
            .find(|set| set.code == code)
            .or_else(|| card::play::official::catalog().sets.get(code))
    }

    /// The sets the list has now, best first, with how many of the cards
    /// looked for each has.
    fn listed(&self, cx: &App) -> Vec<(&SetInfo, usize)> {
        let query = normal(&self.query.read(cx).value());
        let words: Vec<&str> = query.split_whitespace().collect();
        let fits = |set: &SetInfo| {
            let text = format!("{} {} {}", normal(&set.name), set.code, set.year());
            words.iter().all(|word| text.contains(word))
        };
        let sets: Vec<(&SetInfo, usize)> = match &self.cards {
            Some(cards) => cards.ranked.iter().filter_map(|(code, has)| Some((self.info(code)?, has.len()))).collect(),
            None => self.sets.iter().flatten().map(|set| (set, 0)).collect(),
        };
        // A part of the list, unless a search asks for one of another.
        let typed = !words.is_empty();
        let in_group = |set: &SetInfo| match (self.cards.is_some(), self.group) {
            (true, _) | (_, None) => true,
            (_, Some(Group::Regular)) if !typed => matches!(set.group(), Group::Regular | Group::Masters),
            (_, Some(Group::Regular)) => set.group() != Group::Other,
            (_, Some(group)) => set.group() == group,
        };
        sets.into_iter().filter(|(set, _)| in_group(set) && fits(set)).collect()
    }

    /// Whether `set` waits under "Show more": an odd kind, not ticked, with
    /// nothing typed that asks for it.
    fn is_tucked_away(&self, set: &SetInfo, cx: &App) -> bool {
        self.cards.is_some()
            && !self.all_kinds
            && !set.is_regular()
            && !self.picked.contains(&set.code)
            && self.query.read(cx).value().trim().is_empty()
    }

    pub fn toggle(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        // In the picker one that the person has is that one.
        if let Some(yours) = self.yours_of(code).map(|set| set.code.clone()) {
            return self.toggle_yours(&yours, cx);
        }
        if !self.picked.remove(code) {
            self.picked.insert(code.to_owned());
            self.ask_code(code, window, cx);
        }
        cx.notify();
    }

    /// A box for another code, when a set here has `code` as its own.
    fn ask_code(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        let upper = code.to_uppercase();
        if here(&self.own, code).is_some() || code_problem(&self.own, &upper).is_none() || self.codes.contains_key(code)
        {
            return;
        }
        let base: String = upper.chars().take(6).collect();
        let free = (2..100).map(|n| format!("{base}{n}")).find(|code| code_problem(&self.own, code).is_none());
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(free.unwrap_or_default(), window, cx);
            input
        });
        self._subscriptions.push(cx.observe(&input, |_, _, cx| cx.notify()));
        self.codes.insert(code.to_owned(), input);
    }

    /// The code a set is to have here.
    fn local_code(&self, code: &str, cx: &App) -> String {
        if let Some(code) = self.named.get(code) {
            return code.clone();
        }
        match self.codes.get(code) {
            Some(input) => input.read(cx).value().trim().to_uppercase(),
            None => code.to_uppercase(),
        }
    }

    /// The format whose sets are edited.
    pub fn editing(&self) -> Option<&str> {
        self.choose.as_ref()?.editing.as_deref()
    }

    /// Why Add can't be pressed.
    fn waits_for(&self, cx: &App) -> Option<String> {
        if !self.download_later
            && let Some(library) = super::jobs::library(cx)
        {
            let count = self.picked.iter().filter(|code| here(&self.own, code).is_none()).count();
            if count > 0 && library.busy() {
                return Some("Wait for the catalog download to finish.".into());
            }
            if library.needs_setup(count) {
                return Some("Set up offline cards for multiple sets, or download later.".into());
            }
        }
        match &self.choose {
            Some(choose) if choose.chosen.is_empty() && self.picked.is_empty() => {
                return Some("Pick one or more sets.".to_owned());
            }
            None if self.picked.is_empty() => return Some("Tick the sets to add.".to_owned()),
            _ => {}
        }
        let mut codes: BTreeSet<String> = self.choose.iter().flat_map(|choose| choose.chosen.iter().cloned()).collect();
        for code in self.picked.iter().filter(|code| here(&self.own, code).is_none()) {
            let local = self.local_code(code, cx);
            if let Some(problem) = code_problem(&self.own, &local) {
                return Some(problem);
            }
            if !codes.insert(local.clone()) {
                return Some(format!("Two of the sets would have the code {local}."));
            }
        }
        if codes.len() > card::play::Format::MAX_SETS {
            return Some(format!("Choose at most {} sets.", card::play::Format::MAX_SETS));
        }
        None
    }

    /// Add: starts the downloads. A set that is here is only named.
    pub fn add(&mut self, cx: &mut Context<Self>) {
        if self.waits_for(cx).is_some() {
            return;
        }
        let picked: Vec<String> = std::mem::take(&mut self.picked).into_iter().collect();
        cx.emit(MagicSetEvent::Wanted(picked.clone()));
        let jobs = jobs(cx);
        for code in picked.iter().filter(|code| here(&self.own, code).is_none()) {
            if let Some(info) = self.info(code).cloned() {
                let local = self.local_code(code, cx);
                jobs.update(cx, |jobs, cx| jobs.add(info, local, cx));
            }
        }
        cx.notify();
    }

    /// Another set is on this computer.
    pub fn set_own(&mut self, own: Vec<Own>, yours: Vec<Yours>, cx: &mut Context<Self>) {
        self.own = own;
        if let Some(choose) = &mut self.choose {
            // One ticked under Magic Sets that is here now is among theirs.
            for set in &yours {
                if set.there && set.scryfall.as_ref().is_some_and(|code| self.picked.remove(code)) {
                    choose.chosen.push(set.code.clone());
                }
            }
            choose.yours = yours;
        }
        cx.notify();
    }

    /// What the lookup found that needs saying, with the card's name: no
    /// set has it, or not the one its line names.
    fn learned(&self) -> Vec<(String, String)> {
        let Some(cards) = &self.cards else { return Vec::new() };
        let mut out = Vec::new();
        for (card, sets) in cards.wanted.iter().zip(&cards.printings) {
            let named = card.set.as_deref().map(str::to_lowercase).and_then(|code| self.info(&code));
            if sets.is_empty() {
                out.push((card.name.clone(), format!("Scryfall knows no card called {} on paper.", card.name)));
            } else if let Some(set) = named.filter(|set| !sets.contains(&set.code)) {
                out.push((card.name.clone(), format!("{} has no {}; other sets do.", set.name, card.name)));
            }
        }
        out
    }

    pub fn said_of_cards(&self) -> Vec<String> {
        self.learned().into_iter().map(|(_, said)| said).collect()
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.catalog_open {
            if event.keystroke.key == "escape" {
                self.back_from_catalog(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(MagicSetEvent::Dismiss),
            "enter" if self.choose.is_some() && event.keystroke.modifiers.secondary() => self.finish(cx),
            "enter" if event.keystroke.modifiers.secondary() => self.add(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}
