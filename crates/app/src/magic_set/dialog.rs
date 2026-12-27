//! Add Magic Set…, in the set editor and in Constructed: Magic's sets from
//! Scryfall, searched by name, code or year, or by a card they have; and
//! Find Sets With This Card…, the same list of only the sets that have the
//! cards a deck lacks, the best first ([`cover::ranked`]) with the fewest
//! that have them all ticked. The downloads ([`super::jobs`]) go on when
//! it is closed.
//!
//! Opening it is what asks Scryfall: nothing is fetched before.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use card::deck_list::matching::normal;
use card::magic_set::cover::{self, Wanted};
use card::magic_set::scryfall::{ScryCard, SetInfo};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::jobs::{Jobs, State, jobs};
use super::{Own, code_problem, download, here};
use crate::theme;
use crate::ui::{note, small_button};

/// The most sets listed at once; the search finds the others.
const MAX_LISTED: usize = 80;

/// The hint on sharing, wherever such a set is added.
pub const HINT: &str = "A Magic set stays on your computer: real Magic cards can't be republished, so it can't be \
                        shared on GitHub. Others can add the same set from Scryfall themselves.";

pub enum MagicSetEvent {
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
    /// Other codes for sets whose own a set here has, by Scryfall's code.
    codes: BTreeMap<String, Entity<InputState>>,
    /// The codes a format calls sets by, which they must have here.
    named: BTreeMap<String, String>,
    focus: FocusHandle,
    _loading: Option<Task<()>>,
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
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Set name, code or year, or a card's name"));
        let on_query = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } if this.listed(cx).is_empty() => this.find_typed(window, cx),
            _ => {}
        });
        query.update(cx, |query, cx| query.focus(window, cx));
        let jobs = jobs(cx);
        let on_jobs = cx.observe(&jobs, |_, _, cx| cx.notify());
        let mut this = MagicSets {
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
            codes: BTreeMap::new(),
            named: BTreeMap::new(),
            focus: cx.focus_handle(),
            _loading: None,
            _subscriptions: vec![on_query, on_jobs],
        };
        this.load(wanted, window, cx);
        this
    }

    /// Fetches the sets, and which have the cards `wanted`, if any.
    fn load(&mut self, wanted: Vec<Wanted>, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.asked = wanted.clone();
        self.busy =
            Some(if wanted.is_empty() { "Reading Magic's sets…" } else { "Looking the cards up at Scryfall…" });
        let source = jobs(cx).read(cx).source();
        let known = self.sets.clone();
        let task = cx.background_spawn(async move {
            let sets = match known {
                Some(sets) => sets,
                None => download::list_sets(&*source)?,
            };
            let names: Vec<String> = wanted.iter().map(|card| card.name.clone()).collect();
            let prints: Vec<ScryCard> = download::find_printings(&*source, &names)?;
            let printings = cover::printings(&wanted, &prints, &sets);
            anyhow::Ok((sets, wanted, printings))
        });
        self._loading = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok((sets, wanted, printings)) => {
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
        self.sets.as_ref()?.iter().find(|set| set.code == code)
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
        sets.into_iter().filter(|(set, _)| fits(set)).collect()
    }

    /// Whether `set` waits under "Show more": an odd kind, not ticked, with
    /// nothing typed that asks for it.
    fn is_tucked_away(&self, set: &SetInfo, cx: &App) -> bool {
        !self.all_kinds
            && !set.is_regular()
            && !self.picked.contains(&set.code)
            && self.query.read(cx).value().trim().is_empty()
    }

    pub fn toggle(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Why Add can't be pressed.
    fn waits_for(&self, cx: &App) -> Option<String> {
        if self.picked.is_empty() {
            return Some("Tick the sets to add.".to_owned());
        }
        let mut codes = BTreeSet::new();
        for code in self.picked.iter().filter(|code| here(&self.own, code).is_none()) {
            let local = self.local_code(code, cx);
            if let Some(problem) = code_problem(&self.own, &local) {
                return Some(problem);
            }
            if !codes.insert(local.clone()) {
                return Some(format!("Two of the sets would have the code {local}."));
            }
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
    pub fn set_own(&mut self, own: Vec<Own>, cx: &mut Context<Self>) {
        self.own = own;
        cx.notify();
    }

    fn row(&self, set: &SetInfo, has: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let picked = self.picked.contains(&set.code);
        let own = here(&self.own, &set.code);
        let code = set.code.clone();
        let mut facts = vec![set.code.to_uppercase(), set.year().to_owned(), set.kind()];
        if let Some(cards) = self.cards.as_ref().filter(|cards| cards.wanted.len() > 1) {
            facts.push(format!("has {has} of {} missing cards", cards.wanted.len()));
        }
        let (cards, download) = set.size();
        facts.push(cards);
        facts.push(match own {
            Some(own) => format!("on this computer as {}", own.name),
            None => download,
        });
        let selector = format!("magic-set {}", set.code);
        let clash = self.codes.get(&set.code).filter(|_| picked && own.is_none());
        let open = own.filter(|_| self.into.is_none()).map(|own| own.path.clone());
        let row = div()
            .id(SharedString::from(format!("magic-set-{}", set.code)))
            .debug_selector(move || selector.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .when(picked, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(div().w(px(16.)).flex_none().text_color(colors.text_accent).child(if picked { "✓" } else { "" }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().child(set.name.clone()))
                    .child(note(facts.join(" · "), cx))
                    .when_some(clash, |el, input| {
                        let why = format!("A set of yours has the code {}. Call this one:", set.code.to_uppercase());
                        el.child(note(why, cx)).child(div().w(px(120.)).child(Input::new(input)))
                    }),
            );
        // Art that was cancelled, or couldn't be had.
        let running = jobs(cx).read(cx).running(&set.code);
        let lacks = own.map(|own| own.path.clone());
        let lacks = lacks.filter(|path| !running && !download::left(path).is_empty());
        let row = row.children(lacks.map(|path| {
            small_button(SharedString::from(format!("art-{}", set.code)), "Get Its Art", cx).on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.stop_propagation();
                    jobs(cx).update(cx, |jobs, cx| jobs.resume(&path, cx));
                },
            ))
        }));
        match open {
            Some(path) => {
                let open = small_button(SharedString::from(format!("open-{}", set.code)), "Open", cx);
                row.child(open.on_click(cx.listener(move |_, _, _, cx| cx.emit(MagicSetEvent::Open(path.clone())))))
            }
            None => row.on_click(cx.listener(move |this, _, window, cx| this.toggle(&code, window, cx))),
        }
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

    fn render_job(&self, ix: usize, code: String, say: String, state: &State, cx: &mut Context<Self>) -> Div {
        let (label, act): (_, fn(&mut Jobs, &str, &mut Context<Jobs>)) = match state {
            State::Running => ("Cancel", Jobs::stop),
            State::Stopped | State::Failed(_) => ("Resume", Jobs::again),
            State::Done(_) => ("×", Jobs::dismiss),
        };
        let selector = format!("magic-job {code}");
        let button = small_button(("magic-job", ix), label, cx)
            .debug_selector(move || selector.clone())
            .on_click(cx.listener(move |_, _, _, cx| jobs(cx).update(cx, |jobs, cx| act(jobs, &code, cx))));
        div().flex().flex_row().items_center().gap_2().child(div().flex_1().min_w_0().child(say)).child(button)
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(MagicSetEvent::Dismiss),
            "enter" if event.keystroke.modifiers.secondary() => self.add(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for MagicSets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let listed: Vec<(SetInfo, usize)> = self.listed(cx).into_iter().map(|(set, has)| (set.clone(), has)).collect();
        let (shown, tucked): (Vec<_>, Vec<_>) = listed.into_iter().partition(|(set, _)| !self.is_tucked_away(set, cx));
        // With nothing regular to show, the odd ones are shown.
        let (shown, tucked) = if shown.is_empty() { (tucked, Vec::new()) } else { (shown, tucked) };
        let mut list = div().id("magic-sets").flex().flex_col().h(px(330.)).overflow_y_scroll();
        for said in self.said_of_cards() {
            list = list.child(div().py_1().text_color(colors.text_accent).child(said));
        }
        // Those ticked from the start first.
        let (named, rest): (Vec<_>, Vec<_>) = shown.iter().partition(|(set, _)| self.named.contains_key(&set.code));
        for (set, has) in named.into_iter().chain(rest).take(MAX_LISTED) {
            list = list.child(self.row(set, *has, cx));
        }
        if shown.len() > MAX_LISTED {
            list = list.child(note(format!("And {} more: search for one", shown.len() - MAX_LISTED), cx));
        }
        let typed = self.query.read(cx).value().trim().to_owned();
        if shown.is_empty() && self.busy.is_none() && self.error.is_none() {
            list = list.child(note("No set of that name.", cx));
            if !typed.is_empty() {
                let label = format!("Find sets with a card called \u{201c}{typed}\u{201d}");
                list = list.child(
                    div().py_1().child(
                        small_button("magic-find-card", label, cx)
                            .debug_selector(|| "magic-find-card".into())
                            .on_click(cx.listener(|this, _, window, cx| this.find_typed(window, cx))),
                    ),
                );
            }
        }
        if !tucked.is_empty() {
            let label = format!("Show {} more: Commander decks, promos and boxes", tucked.len());
            let more = small_button("magic-more", label, cx).debug_selector(|| "magic-more".into()).on_click(
                cx.listener(|this, _, _, cx| {
                    this.all_kinds = true;
                    cx.notify();
                }),
            );
            list = list.child(div().py_1().child(more));
        }
        let title = match (&self.cards, &self.into) {
            (Some(cards), _) => match cards.wanted.as_slice() {
                [one] => format!("Sets With {}", one.name),
                all => format!("Sets With {} Missing Cards", all.len()),
            },
            (None, _) => "Add Magic Set".to_owned(),
        };
        let waits = self.waits_for(cx);
        let lines: Vec<(String, String, State)> =
            jobs(cx).read(cx).list.iter().map(|job| (job.info.code.clone(), job.say(), job.state.clone())).collect();
        let mut running = div().flex().flex_col().gap_1();
        for (ix, (code, say, state)) in lines.into_iter().enumerate() {
            running = running.child(self.render_job(ix, code, say, &state, cx));
        }
        let join = match &self.into {
            Some(format) => format!("The whole set is added to your sets, and joins {format}."),
            None => "The whole set is added to your sets, with its art.".to_owned(),
        };
        let button = if self.picked.len() > 1 { format!("Add {} Sets", self.picked.len()) } else { "Add Set".into() };
        let say = self.error.clone().or_else(|| self.busy.map(str::to_owned));
        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(note(waits.clone().unwrap_or(join), cx)))
            .child(
                small_button("magic-close", "Close", cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MagicSetEvent::Dismiss))),
            )
            .child(
                small_button("magic-add", button, cx)
                    .debug_selector(|| "magic-add".into())
                    .when(waits.is_some(), |el| el.opacity(0.5))
                    .when(waits.is_none(), |el| {
                        el.border_color(colors.border_focused).bg(colors.ghost_element_selected)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.add(cx))),
            );
        let from = "Sets, cards and art come from Scryfall, which has no part in this app. The names typed or missing \
                    are looked up there.";
        div()
            .id("magic-sets-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(50.))
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .child(
                div()
                    .debug_selector(|| "magic-sets".into())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(620.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .bg(colors.panel_background)
                    .border_1()
                    .border_color(colors.border)
                    .rounded(px(8.))
                    .shadow_lg()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(div().flex_1().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .when(self.cards.is_some(), |el| {
                                el.child(
                                    small_button("magic-all", "All Sets", cx)
                                        .on_click(cx.listener(|this, _, _, cx| this.show_all(cx))),
                                )
                            }),
                    )
                    .child(Input::new(&self.query))
                    .when_some(say, |el, say| {
                        let color = if self.error.is_some() { colors.error } else { colors.text_muted };
                        el.child(div().text_color(color).child(say)).when(self.error.is_some(), |el| {
                            let wanted = self.asked.clone();
                            el.child(small_button("magic-retry", "Try Again", cx).on_click(
                                cx.listener(move |this, _, window, cx| this.load(wanted.clone(), window, cx)),
                            ))
                        })
                    })
                    .child(list)
                    .child(running)
                    .child(note(HINT, cx))
                    .child(note(from, cx))
                    .child(buttons),
            )
    }
}
