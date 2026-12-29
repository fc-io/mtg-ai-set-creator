//! A game table that plays like paper Magic: zones and cards, no rules.
//! Every move, a person's or a bot's, is one entry in the game's log,
//! recorded and saved through [`GameView::commit`]; the table drawn is
//! that log replayed. A tab of Constructed's and Limited's workspaces
//! ([`tabs`]), and the old Limited window's Games page.
use crate::{theme, zoom::pt};
use anyhow::{Context as _, Result, anyhow, ensure};
use card::draft::Source;
use card::game::{self, Action, Control, Entry, Game, Id, Line, Origin, SEATS, State, Zone, rules, setup, store};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::path::PathBuf;

mod tabs;
pub(crate) use tabs::{RenameGame, ResumeGame, TABS};
mod ai_bar;
#[cfg(test)]
pub(crate) use ai_bar::{editor_window, open_set_up_ai};

mod assist;
mod blocked;
#[cfg(feature = "screenshot")]
mod canned;
mod closing;
mod constructed;
mod deleting;
mod input;
pub use input::bind_keys;
mod frozen;
mod jobs;
mod llm;
mod log;
mod menus;
mod object;
mod old_names;
pub(crate) use old_names::shown_names;
#[cfg(test)]
use pages::broken_id;
mod pages;
mod prefs;
mod replay;
#[cfg(feature = "screenshot")]
mod script;
#[cfg(test)]
pub(crate) mod scripted;
mod stats;
mod table;
mod zones;

#[derive(Clone)]
pub enum GameEvent {
    /// A game file changed, set-relative: `games/<id>.json`.
    Changed(String),
    /// A card file to open in the editor.
    Open(PathBuf),
    /// Something to do in an editor window ([`blocked`]).
    Editor(crate::draft_view::EditorTask),
    /// Constructed's decks, to make or change one.
    Decks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Table,
    Replay,
    /// What the folder's games say: [`card::game::insights`].
    Stats,
}

/// Who plays a seat of a new game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    You,
    /// Another person at the same keyboard.
    Person,
    Local,
    Llm,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeckChoice {
    Quick,
    /// The latest saved build of a draft seat.
    Build {
        draft: String,
        seat: usize,
    },
    /// A deck of the Play library, by stem: constructed games only.
    Saved(String),
}

/// A saved build a seat may play.
#[derive(Clone, Debug)]
pub(crate) struct BuildOption {
    pub draft: String,
    pub seat: usize,
    pub label: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Setup {
    pub decks: [DeckChoice; SEATS],
    pub who: [Who; SEATS],
    /// `None`: a coin decides.
    pub first: Option<usize>,
    /// Offer only this draft's decks ("Play this deck").
    pub only: Option<String>,
    /// The players' names; empty: [`Setup::default_name`].
    pub names: [String; SEATS],
    /// The person's first name, when the app knows it ([`first_name`]).
    pub me: Option<String>,
}

/// The first word of the person's name: the signed-in GitHub account's,
/// else git's user.name, as review comments are signed
/// ([`crate::workspace::reviews::author`]).
pub(crate) fn first_name(root: &std::path::Path, cx: &App) -> Option<String> {
    let name = crate::workspace::reviews::author(root, cx).name;
    let name = name.or_else(|| crate::workspace::reviews::git_user_name(root))?;
    let first: String = name.split_whitespace().next()?.chars().take(40).collect();
    (!first.is_empty()).then_some(first)
}

impl Setup {
    /// A seat's name unless one is typed: the person's first name, else
    /// "Player 1" / "Player 2"; a bot's kind. Never "You": the log reads
    /// "Ann draws a card", and "You draws" would read wrong.
    pub(crate) fn default_name(&self, seat: usize) -> String {
        let same = self.who.iter().filter(|&&w| w == self.who[seat]).count() > 1;
        match self.who[seat] {
            Who::You if !same || seat == 0 => self.me.clone().unwrap_or_else(|| format!("Player {}", seat + 1)),
            Who::You | Who::Person => format!("Player {}", seat + 1),
            Who::Local if same => format!("Non-LLM bot {}", seat + 1),
            Who::Local => "Non-LLM bot".into(),
            Who::Llm if same => format!("LLM bot {}", seat + 1),
            Who::Llm => "LLM bot".into(),
        }
    }

    /// The name a seat plays under: what was typed, or the default.
    pub(crate) fn name(&self, seat: usize) -> String {
        let typed: String = self.names[seat].trim().chars().take(80).collect();
        if typed.is_empty() { self.default_name(seat) } else { typed }
    }
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            decks: [DeckChoice::Quick, DeckChoice::Quick],
            who: [Who::You, Who::Local],
            first: None,
            only: None,
            names: Default::default(),
            me: None,
        }
    }
}

/// What the one-line input at the table is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Prompt {
    Life(usize),
    PlayerCounter(usize),
    Counter(Vec<Id>),
    Note(Id),
    Token,
    Look(usize),
    Concede,
}

pub struct GameView {
    root: PathBuf,
    tab: Option<tabs::Tab>,
    keys: FocusHandle,
    set: card::SetMeta,
    /// Where the open game's cards are drawn from ([`frozen`]).
    frozen: frozen::Pinned,
    page: Page,
    /// Saved games, newest first.
    games: Vec<Game>,
    /// The Play library's game files that don't read, shown on its page.
    broken_games: Vec<card::play::BrokenFile>,
    builds: Vec<BuildOption>,
    /// The Play library, for constructed games ([`constructed`]).
    library: Option<card::play::Library>,
    saved_decks: Vec<constructed::SavedDeckOption>,
    /// The names of the library's decks that don't read.
    unread_decks: Vec<String>,
    /// The chosen decks no game starts with, and why.
    unplayable: Vec<(String, String)>,
    /// The model an LLM bot of a new game plays, as picked; else the
    /// connected one ([`Self::llm_model`]).
    bot_model: Option<String>,
    setup: Setup,
    game: Option<Game>,
    /// The open game's seats saved as "You", shown by their default name
    /// and saved as "You" still ([`old_names`]).
    renamed: Vec<usize>,
    /// The open game's table, kept with it.
    state: State,
    /// The open game's log as the viewer may read it.
    lines: Vec<Line>,
    /// The rules hints' turn facts and their hints by log index.
    facts: rules::Facts,
    hint_map: std::collections::HashMap<usize, Vec<rules::Hint>>,
    /// The seat drawn at the bottom; a person acts for it.
    viewer: usize,
    /// The LLM opponent, and the transport of every AI request.
    ai: llm::Ai,
    /// The judge, coach and reviewer's requests.
    assist: assist::Assist,
    /// The open game's remembered toggles and request counts.
    prefs: prefs::GamePrefs,
    selected: Vec<Id>,
    hover: Option<Id>,
    /// The card kept in the inspector.
    focus: Option<Id>,
    /// A creature waiting for the attacker it blocks (K).
    blocker: Option<Id>,
    /// Cards waiting for the permanent to attach them to (Attach To…).
    attaching: Option<Vec<Id>>,
    /// A pile open in the overlay: seat and zone.
    browse: Option<(usize, Zone)>,
    prompt: Option<Prompt>,
    input: Option<Entity<InputState>>,
    chat: Option<Entity<InputState>>,
    /// The New Game page's name boxes, and the defaults they show.
    name_inputs: Vec<Entity<InputState>>,
    name_hints: Vec<String>,
    /// The saved game whose reviews the home page shows.
    expanded: Option<String>,
    /// The open game's reviews over the table.
    review_open: bool,
    /// The Games page's folded group of closed games is open.
    show_closed: bool,
    _inputs: Vec<Subscription>,
    /// The prompt's starting value and placeholder, set at the next frame.
    pending: Option<(String, String)>,
    /// Focus the table (or the prompt) at the next frame.
    wants_focus: bool,
    focus_prompt: bool,
    /// Buttons without a window: submit the prompt or the chat next frame.
    wants_submit: bool,
    wants_say: bool,
    /// The set's token cards, for the new game page.
    tokens: usize,
    /// The set's cards a quick random deck can play ([`setup::quick`]).
    spells: usize,
    hide_hands: bool,
    show_both: bool,
    /// Hot-seat: the table is hidden until the next player is ready.
    covered: bool,
    reasoning: bool,
    paused: bool,
    /// The open game's file was deleted (in another window, by a sync):
    /// paused for good, and its saves never write it again
    /// ([`store::save_existing`]).
    gone: bool,
    /// The Play library's deleted games, newest first ([`deleting`]).
    deleted: Vec<card::archive::Entry>,
    /// The game Delete moved to the archive last, and the notice saying
    /// so: Undo brings it back while that notice shows.
    undo: Option<deleting::Deleted>,
    /// When Delete last deleted a game ([`deleting::GameView::delete_clicked`]).
    last_delete: Option<std::time::Instant>,
    busy: bool,
    /// The log length at which the local bot last stopped without passing.
    stalled: Option<usize>,
    epoch: u64,
    job: Option<Task<()>>,
    error: Option<String>,
    notice: String,
    /// The deck builder's word in `notice` (New Game after Play This
    /// Deck): marked shown when drawn.
    told: Option<crate::deck_view::Told>,
    /// Replay: how many log entries the table shows.
    pos: usize,
    replay_state: State,
    replay_facts: rules::Facts,
    replay_lines: Vec<Line>,
    log_scroll: ScrollHandle,
    scroll_log: bool,
    /// The Statistics page's report, and which games it shows.
    report: Option<std::rc::Rc<card::game::insights::Report>>,
    stats_local: bool,
}

impl EventEmitter<GameEvent> for GameView {}

impl Focusable for GameView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

pub(crate) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub(crate) fn file(id: &str) -> String {
    format!("{}/{id}.json", store::DIR)
}

/// Whether a quick random deck can play `card` for its mana.
fn is_spell(card: &card::Card) -> bool {
    !setup::is_token(card) && !card::stats::is_land(card)
}

/// Whether the set at `root` has a card a quick random deck can play.
pub(crate) fn has_spells(root: &std::path::Path) -> bool {
    setup::set(root).values().any(is_spell)
}

impl GameView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            tab: None,
            keys: cx.focus_handle(),
            set: card::project::load_set(&root).unwrap_or_default(),
            frozen: Default::default(),
            root,
            page: Page::Home,
            games: vec![],
            broken_games: vec![],
            builds: vec![],
            library: None,
            saved_decks: vec![],
            unread_decks: vec![],
            unplayable: vec![],
            bot_model: None,
            setup: Setup::default(),
            game: None,
            renamed: vec![],
            state: State::default(),
            lines: vec![],
            facts: rules::Facts::default(),
            hint_map: Default::default(),
            viewer: 0,
            ai: llm::Ai::new(std::rc::Rc::new(crate::game_llm::Cli)),
            assist: Default::default(),
            prefs: Default::default(),
            selected: vec![],
            hover: None,
            focus: None,
            blocker: None,
            attaching: None,
            browse: None,
            prompt: None,
            input: None,
            chat: None,
            name_inputs: vec![],
            name_hints: vec![],
            expanded: None,
            review_open: false,
            show_closed: false,
            _inputs: vec![],
            pending: None,
            wants_focus: false,
            focus_prompt: false,
            wants_submit: false,
            wants_say: false,
            tokens: 0,
            spells: 0,
            hide_hands: true,
            show_both: false,
            covered: false,
            reasoning: false,
            paused: false,
            gone: false,
            deleted: vec![],
            undo: None,
            last_delete: None,
            busy: false,
            stalled: None,
            epoch: 0,
            job: None,
            error: None,
            notice: String::new(),
            told: None,
            pos: 0,
            replay_state: State::default(),
            replay_facts: rules::Facts::default(),
            replay_lines: vec![],
            log_scroll: ScrollHandle::new(),
            scroll_log: false,
            report: None,
            stats_local: false,
        };
        view.setup.me = first_name(&view.root, cx);
        view.refresh();
        view
    }

    /// Read the saved games and the drafts' builds again.
    pub(crate) fn refresh(&mut self) {
        self.load_games();
        self.count_cards();
        self.builds.clear();
        match card::draft::store::load(&self.root) {
            Ok(drafts) => {
                // A closed draft offers no decks.
                for d in drafts.iter().filter(|d| !d.closed) {
                    for seat in 0..card::draft::SEATS {
                        if let Some(b) = d.latest(seat) {
                            self.builds.push(BuildOption { draft: d.id.clone(), seat, label: build_label(d, b) });
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("mtg-ai-set-creator: the drafts' decks: {e:#}");
                self.error = Some(
                    "One of the set's saved drafts can't be read, so no draft's decks are listed. Quick random decks \
                     still work."
                        .into(),
                );
            }
        }
        let valid = |c: &DeckChoice| match c {
            DeckChoice::Quick => true,
            DeckChoice::Build { draft, seat } => self.builds.iter().any(|b| &b.draft == draft && b.seat == *seat),
            DeckChoice::Saved(_) => self.library.is_some(),
        };
        for deck in &mut self.setup.decks {
            if !valid(deck) {
                *deck = DeckChoice::Quick;
            }
        }
        self.refresh_saved_decks();
    }

    /// The set's tokens and spells, for New Game.
    fn count_cards(&mut self) {
        let cards = setup::set(&self.root);
        self.tokens = cards.values().filter(|c| setup::is_token(c)).count();
        self.spells = cards.values().filter(|c| is_spell(c)).count();
    }

    /// Read the saved games again, the set's or the Play library's: a file
    /// that doesn't read is listed apart and never hides the rest.
    fn load_games(&mut self) {
        let report = match &self.library {
            Some(library) => library.games_report(),
            None => store::report(&self.root),
        };
        self.games = report.games;
        self.broken_games = report.broken;
        self.deleted = self.library.as_ref().map(card::play::Library::deleted_games).unwrap_or_default();
    }

    /// Stop the bot and forget the open game: the Games page's home.
    pub fn show_home(&mut self) {
        self.stop();
        self.assist.drop_all();
        self.ai.reset(false);
        self.game = None;
        self.update_tab_path();
        self.state = State::default();
        self.lines.clear();
        self.page = Page::Home;
        self.paused = false;
        self.gone = false;
        self.error = None;
        self.notice.clear();
        self.clear_table();
        self.refresh();
        self.wants_focus = true;
    }

    /// Cancel a bot's remaining entries, the LLM opponent's reply in
    /// flight and a new game still being dealt (it is only listed). Pause
    /// pressed meanwhile holds the bots; an LLM move dropped holds them
    /// too, so going on is the person's click (Close resets that).
    pub fn stop(&mut self) {
        self.job = None;
        self.epoch += 1;
        self.busy = false;
        self.ai.thinking = None;
        if std::mem::take(&mut self.ai.pausing) {
            self.ai.held = true;
        }
        self.ai.interrupt();
    }

    /// Remember the open game's toggles and request counts.
    pub(crate) fn save_prefs(&mut self) {
        self.prefs.hide_hands = self.hide_hands;
        self.prefs.show_both = self.show_both;
        if let Some(game) = &self.game {
            prefs::save(&self.root, &game.id, self.prefs);
        }
    }

    fn clear_table(&mut self) {
        self.selected.clear();
        self.hover = None;
        self.focus = None;
        self.blocker = None;
        self.browse = None;
        self.prompt = None;
        self.attaching = None;
        self.review_open = false;
    }

    /// New game with seat 1 playing your latest build of `draft` and seat
    /// 2 one of that draft's other decks, played by a local bot.
    pub fn setup_from_draft(&mut self, draft: &card::draft::Draft) {
        self.show_home();
        let other = (1..card::draft::SEATS).find(|&s| draft.latest(s).is_some());
        self.setup = Setup {
            decks: [
                DeckChoice::Build { draft: draft.id.clone(), seat: 0 },
                other.map_or(DeckChoice::Quick, |seat| DeckChoice::Build { draft: draft.id.clone(), seat }),
            ],
            who: [Who::You, Who::Local],
            first: None,
            only: Some(draft.id.clone()),
            names: std::mem::take(&mut self.setup.names),
            me: self.setup.me.take(),
        };
        self.notice = "Your deck is seat 1. Choose the opponent’s deck and press Start.".into();
    }

    pub(crate) fn files_changed(
        &mut self,
        paths: &std::collections::HashSet<PathBuf>,
        set: Option<card::SetMeta>,
        cx: &mut Context<Self>,
    ) {
        if let Some(set) = set {
            self.set = set;
        }
        self.refresh_frozen(paths, cx);
        let games = self.root.join(store::DIR);
        let drafts = self.root.join("drafts");
        let touches = |dir: &PathBuf| paths.iter().any(|p| p.starts_with(dir) || dir.starts_with(p));
        if let Some(g) = &self.game {
            if touches(&games) {
                // A title change alone is safe even while a bot is thinking.
                // All other changes retain the existing stale-table protection.
                if let Ok(mut disk) = store::read(&self.root, &g.id) {
                    let title = std::mem::replace(&mut disk.custom_name, g.custom_name.clone());
                    if disk == *self.for_file(g) {
                        self.game.as_mut().unwrap().custom_name = title;
                        return cx.notify();
                    }
                }
                // Only a file not there is a deletion; another error of
                // looking at it is a change like any other.
                let gone = self.root.join(file(&g.id)).symlink_metadata();
                if gone.is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound) {
                    self.went();
                } else {
                    self.stop();
                    self.paused = true;
                    self.error = Some(self.outside_why());
                }
            }
        } else if touches(&games) || touches(&drafts) {
            self.refresh();
        } else if self.library.is_none() && touches(&card::folders::cards_dir(&self.root)) {
            self.count_cards();
        }
        cx.notify();
    }

    pub(crate) fn name(&self, card: &card::Card) -> String {
        crate::card_names::locale(self.table_set()).full_name(card)
    }

    fn narrate(&self, game: &Game, viewer: Option<usize>) -> Vec<Line> {
        let name = |c: &card::Card| self.name(c);
        game::narrate(game, viewer, &name).unwrap_or_default()
    }

    /// Show `game` at its table.
    pub(crate) fn open(&mut self, mut game: Game, cx: &mut Context<Self>) -> Result<()> {
        let state = game.state()?;
        self.renamed = old_names::rename_old_you(&mut game, self.setup.me.as_deref());
        self.stop();
        self.assist.drop_all();
        self.clear_table();
        self.paused = false;
        self.gone = false;
        self.error = None;
        self.notice.clear();
        self.stalled = None;
        self.reasoning = false;
        self.prefs = prefs::load(&self.root, &game.id);
        self.hide_hands = self.prefs.hide_hands;
        self.show_both = self.prefs.show_both;
        // A saved game never spends a request until the person says so.
        let llm = game.players.iter().any(|p| matches!(p.control, Control::Llm(_)));
        self.ai.reset(llm && state.loser.is_none());
        let humans: Vec<usize> = (0..SEATS).filter(|&s| game.players[s].control == Control::Human).collect();
        self.load_frozen(&game, cx);
        self.viewer = humans.first().copied().unwrap_or(0);
        self.covered = false;
        self.lines = self.narrate(&game, Some(self.viewer));
        self.state = state;
        self.game = Some(game);
        self.update_tab_path();
        self.study();
        self.page = Page::Table;
        self.scroll_log = true;
        self.wants_focus = true;
        self.drive(cx);
        Ok(())
    }

    /// The game at the table, if one is open.
    #[cfg(test)]
    pub(crate) fn current(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    pub(crate) fn two_humans(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.players.iter().all(|p| p.control == Control::Human))
    }

    /// The one way a game changes: add entries, save, keep the new table
    /// and tell the editor. On an error nothing changes.
    pub(crate) fn commit(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!self.paused, "{}", self.outside_why());
        let mut game = self.game.clone().context("Open a game first.")?;
        let state = game.record_all(entries)?;
        self.save_existing(&game)?;
        self.lines = self.narrate(&game, Some(self.viewer));
        self.selected.retain(|&id| state.object(id).is_ok());
        if self.focus.is_some_and(|id| state.object(id).is_err()) {
            self.focus = None;
        }
        if let Some((seat, zone)) = self.browse
            && state.zone(seat, zone).is_empty()
        {
            self.browse = None;
        }
        self.state = state;
        cx.emit(GameEvent::Changed(file(&game.id)));
        self.game = Some(game);
        self.study();
        self.scroll_log = true;
        Ok(())
    }

    /// Add a review to the open game and save it.
    pub(crate) fn add_review(&mut self, review: card::game::Review, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!self.paused, "{}", self.outside_why());
        let mut game = self.game.clone().context("Open a game first.")?;
        game.reviews.push(review);
        self.put(game, cx)
    }

    /// The rules hints for the open game: never a refusal, only notes.
    fn study(&mut self) {
        let Some(game) = &self.game else { return };
        self.facts = rules::facts(game, &self.state);
        self.hint_map.clear();
        for hint in rules::check_log(game) {
            self.hint_map.entry(hint.at).or_default().push(hint);
        }
    }

    /// A person's actions, in order, for the seat they're viewing. Any
    /// bot entries still waiting are dropped; the bot looks again after.
    pub(crate) fn record(&mut self, actions: Vec<Action>, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!actions.is_empty(), "Nothing to do.");
        let at = now_ms();
        // Chat changes nothing on the table: a bot thinking goes on.
        let talk = actions.iter().all(|a| matches!(a, Action::Say { .. }));
        let entries = actions.into_iter().map(|a| Entry::new(self.viewer, Source::Human, a, at)).collect();
        if talk {
            return self.commit(entries, cx);
        }
        self.stop();
        let from = self.game.as_ref().map_or(0, |g| g.log.len());
        let result = self.commit(entries, cx);
        self.stalled = None;
        self.ai.person_acted();
        if result.is_ok() {
            // A failure stays until Retry while the opponent still holds
            // priority; a move that hands the table back settles it.
            if self.acting_llm().is_none() {
                self.ai.failure = None;
            }
            self.comment_on(from, cx);
        }
        self.drive(cx);
        result
    }

    pub(crate) fn act(&mut self, action: Action, cx: &mut Context<Self>) -> Result<()> {
        self.record(vec![action], cx)
    }

    /// Run a table action, showing its error instead of returning it.
    pub(crate) fn run(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Context<Self>) -> Result<()>) {
        self.notice.clear();
        match f(self, cx) {
            Ok(()) => self.error = None,
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }

    /// Undo every action from log index `to` on.
    pub(crate) fn take_back(&mut self, to: usize, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("Open a game first.")?;
        ensure!(to >= game.setup_len(), "The opening hands stay dealt.");
        ensure!(to < game.log.len(), "Nothing to take back.");
        self.clear_table();
        self.act(Action::TakeBack { to }, cx)
    }

    /// Take back the viewer's last live action (and anything after it).
    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("Open a game first.")?;
        let live = game::live(&game.log);
        let to = (game.setup_len()..game.log.len())
            .rev()
            .find(|&i| live[i] && game.log[i].seat == self.viewer && !game.log[i].action.is_talk())
            .ok_or_else(|| anyhow!("Nothing of yours to take back."))?;
        self.take_back(to, cx)
    }

    /// The other seat at the bottom. Hot-seat may cover the table until
    /// the next player is ready.
    pub(crate) fn flip(&mut self) {
        if !self.two_humans() {
            self.error = Some("Only a game between two people turns around.".into());
            return;
        }
        self.viewer = Game::opponent(self.viewer);
        self.selected.clear();
        self.blocker = None;
        self.focus = None;
        self.hover = None;
        self.browse = None;
        self.prompt = None;
        self.covered = self.hide_hands && !self.show_both;
        if let Some(game) = &self.game {
            self.lines = self.narrate(game, Some(self.viewer));
        }
        self.scroll_log = true;
    }

    /// A new game from the setup choices.
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) -> Result<()> {
        if self.dealing() {
            return Ok(());
        }
        let seed = chrono::Utc::now().timestamp_micros() as u64;
        if self.library.is_some() {
            return self.start_constructed(seed, cx);
        }
        let cards = setup::set(&self.root);
        let needs_drafts = self.setup.decks.iter().any(|d| matches!(d, DeckChoice::Build { .. }));
        let drafts = if needs_drafts { card::draft::store::load(&self.root)? } else { vec![] };
        let mut quick = None;
        let mut decks = vec![];
        for seat in 0..SEATS {
            let deck = match &self.setup.decks[seat] {
                DeckChoice::Quick => {
                    if quick.is_none() {
                        quick = Some(setup::quick(&cards, seed)?);
                    }
                    quick.as_ref().map(|q| q[seat].clone()).context("No quick deck.")?
                }
                DeckChoice::Build { draft, seat: from } => {
                    let d = drafts.iter().find(|d| &d.id == draft).context("That draft is gone.")?;
                    let b = d.latest(*from).context("That draft seat has no saved build.")?;
                    setup::from_build(d, b, &format!("Seat {}", from + 1))?
                }
                DeckChoice::Saved(_) => anyhow::bail!("The library's decks play constructed games."),
            };
            decks.push(deck);
        }
        let controls = self.controls()?;
        let mut seats = vec![];
        for ((seat, deck), control) in decks.into_iter().enumerate().zip(controls) {
            seats.push(setup::Seat { name: self.setup.name(seat), control, deck });
        }
        let seats: [setup::Seat; SEATS] = seats.try_into().map_err(|_| anyhow!("A game has two seats."))?;
        let first = self.setup.first.unwrap_or((seed % SEATS as u64) as usize);
        let tokens = cards.into_iter().filter(|(_, c)| setup::is_token(c)).collect();
        let origin = match &self.setup.decks {
            [DeckChoice::Build { draft: a, seat: s0 }, DeckChoice::Build { draft: b, seat: s1 }] if a == b => {
                Some(Origin { draft: a.clone(), seats: [*s0, *s1], ..Origin::default() })
            }
            _ => None,
        };
        // Both decks are one pinned draft's: the game is that version.
        let of_draft = origin.as_ref().and_then(|origin| drafts.iter().find(|d| d.id == origin.draft));
        let draft = of_draft.and_then(|d| Some((d.deal.commit.clone()?, d.deal.live.clone(), d.deal.keywords.clone())));
        let job = frozen::NewGame { root: self.root.clone(), seed, first, seats, tokens, origin, at: now_ms(), draft };
        self.deal(move || job.make(), cx)
    }

    /// Who plays each seat of a new game: an LLM bot the model picked.
    fn controls(&self) -> Result<[Control; SEATS]> {
        let model = self.bot_model.clone().or_else(|| self.llm_model());
        let control = |who: Who| -> Result<Control> {
            Ok(match who {
                Who::You | Who::Person => Control::Human,
                Who::Local => Control::Local,
                Who::Llm => Control::Llm(model.clone().context("Connect an AI before playing an LLM bot.")?),
            })
        };
        Ok([control(self.setup.who[0])?, control(self.setup.who[1])?])
    }

    /// A constructed game of the library's decks ([`constructed`]).
    fn start_constructed(&mut self, seed: u64, cx: &mut Context<Self>) -> Result<()> {
        let first = self.setup.first.unwrap_or((seed % SEATS as u64) as usize);
        let job = self.new_constructed_game(self.controls()?, first, seed)?;
        self.deal(job, cx)
    }

    /// A new game, saved: tell the window, and sit down at it.
    fn started(&mut self, game: Game, cx: &mut Context<Self>) -> Result<()> {
        cx.emit(GameEvent::Changed(file(&game.id)));
        let yourself = self.setup.who.iter().all(|w| *w == Who::You);
        self.open(game, cx)?;
        self.show_both = yourself;
        self.hide_hands = !yourself;
        self.save_prefs();
        self.load_games();
        // The New Game page showed what an LLM opponent costs: it plays.
        self.ai.held = false;
        self.drive(cx);
        Ok(())
    }

    /// The model an LLM opponent would use: the connected one.
    pub(crate) fn llm_model(&self) -> Option<String> {
        self.ai.transport.model()
    }

    /// Send the table's AI requests somewhere else: a script, in tests
    /// and screenshot runs.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn set_transport(&mut self, transport: std::rc::Rc<dyn crate::game_llm::Transport>) {
        self.ai.transport = transport;
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let chat = cx.new(|cx| InputState::new(window, cx).placeholder("Say something…"));
        self._inputs = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit_prompt(window, cx);
                }
            }),
            cx.subscribe_in(&chat, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.say(window, cx);
                }
            }),
        ];
        self.input = Some(input);
        self.chat = Some(chat);
        for seat in 0..SEATS {
            let name = cx.new(|cx| InputState::new(window, cx));
            self._inputs.push(cx.subscribe_in(&name, window, move |this, input, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    this.setup.names[seat] = input.read(cx).value().to_string();
                }
            }));
            self.name_inputs.push(name);
        }
        self.name_hints = vec![String::new(); SEATS];
    }
}

fn build_label(d: &card::draft::Draft, b: &card::draft::Build) -> String {
    let who = match &b.source {
        Source::Human => "you".to_owned(),
        Source::Local => "Non-LLM bot".to_owned(),
        Source::Llm(model) => model.clone(),
    };
    format!("{}  ·  {}  ·  Seat {} ({who})", pages::stamp(&d.id), d.deal.name, b.seat + 1)
}

impl Render for GameView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        if let Some((value, placeholder)) = self.pending.take()
            && let Some(input) = &self.input
        {
            input.update(cx, |i, cx| {
                i.set_placeholder(placeholder, window, cx);
                i.set_value(value, window, cx);
            });
        }
        for seat in 0..self.name_inputs.len().min(SEATS) {
            let hint = self.setup.default_name(seat);
            if self.name_hints[seat] != hint {
                self.name_inputs[seat].update(cx, |i, cx| i.set_placeholder(hint.clone(), window, cx));
                self.name_hints[seat] = hint;
            }
        }
        if std::mem::take(&mut self.wants_submit) {
            self.submit_prompt(window, cx);
        }
        if std::mem::take(&mut self.wants_say) {
            self.say(window, cx);
        }
        if std::mem::take(&mut self.focus_prompt)
            && let Some(input) = self.input.clone()
        {
            self.wants_focus = false;
            cx.defer_in(window, move |_, window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
        } else if std::mem::take(&mut self.wants_focus) {
            let keys = self.keys.clone();
            cx.defer_in(window, move |_, window, cx| keys.focus(window, cx));
        }
        if std::mem::take(&mut self.scroll_log) {
            self.log_scroll.scroll_to_bottom();
        }
        let colors = theme::colors(cx);
        let body = match self.page {
            Page::Home => self.home(cx).into_any_element(),
            Page::Table => self.table(window, cx).into_any_element(),
            Page::Replay => self.replay(window, cx).into_any_element(),
            Page::Stats => self.stats_page(cx).into_any_element(),
        };
        div()
            .id("game")
            .key_context(input::CONTEXT)
            .track_focus(&self.keys)
            .on_action(cx.listener(Self::turn_table))
            .on_key_down(cx.listener(Self::key_down))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(self.in_pane(body, cx))
            .child(div().h(pt(0.)))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_close;
#[cfg(test)]
mod tests_delete;
#[cfg(test)]
mod tests_guards;
#[cfg(test)]
mod tests_llm;
#[cfg(test)]
mod tests_menus;
