//! Play Mode's sets. The **limited** set is the one set the view drafts
//! and plays limited games in: its `drafts/` and `games/` ([`DraftView`]'s
//! `root`; none at first when no set is open anywhere). The **Play
//! library** (`card::play`) holds what belongs to no set: the registry of
//! sets Play Mode knows (`sets.toml`, with which of them the constructed
//! pool holds and the set last used for limited), constructed decks and
//! constructed games, with a history of its own.
//!
//! Play Mode never takes a set's lock and writes nothing in a set but its
//! `drafts/` and `games/` files (and `.mtg/` caches). Who commits those
//! is the window's business (`workspace/drafts.rs`): an editor with the
//! set open, else Play Mode itself.
use super::*;
use card::play::{Candidate, DeckSummary, KnownSet, Library, Pool, Sets};
use std::sync::Arc;

/// The Play library as Play Mode sees it.
#[derive(Default)]
pub(crate) struct Play {
    pub library: Option<Library>,
    /// Why there is no library, when there isn't one.
    pub error: Option<String>,
    pub sets: Sets,
    /// What `sets.toml` skipped: shown, never an error.
    pub problems: Vec<String>,
    /// The sets editor windows have open: first in the picker.
    pub editors: Vec<PathBuf>,
    /// The library's decks, summed up against the constructed pool.
    pub decks: Vec<DeckSummary>,
    /// Home's games, newest first: the limited set's and the library's.
    pub games: Vec<(Games, card::game::Game)>,
    /// The files in their `games/` that don't read: shown, never hiding
    /// the rest.
    pub broken_games: Vec<(Games, card::play::BrokenFile)>,
    /// The constructed pool the decks were summed up against, kept while
    /// its sets' cards don't change ([`Pool::is_stale`]).
    pub pool: Option<Arc<Pool>>,
    /// Home's lists need reading again ([`DraftView::reload_home`]).
    pub stale: bool,
    /// Which reading of Home's lists is the latest: an older one that
    /// finishes later is dropped.
    epoch: u64,
    reading: Option<Task<()>>,
}

/// Home's lists as read in the background ([`DraftView::reload_home`]).
struct HomeRead {
    sets: Option<(Sets, Vec<String>)>,
    pool: Option<Arc<Pool>>,
    decks: Vec<DeckSummary>,
    games: Vec<(Games, card::game::Game)>,
    broken_games: Vec<(Games, card::play::BrokenFile)>,
}

impl HomeRead {
    /// Reads `sets.toml`, the decks (against `pool` if it is still fresh,
    /// else the pool read again) and the games of the set at `limited`
    /// and of the library. Off the UI thread: it reads every card of the
    /// constructed sets and every game.
    fn read(library: Option<&Library>, limited: Option<&Path>, pool: Option<Arc<Pool>>) -> HomeRead {
        let sets = library.map(Library::sets);
        let pool = sets.as_ref().map(|(sets, _)| match pool {
            Some(pool) if !pool.is_stale(sets) => pool,
            _ => Arc::new(Pool::load(sets)),
        });
        let decks = match (library, &sets, &pool) {
            (Some(library), Some((sets, _)), Some(pool)) => library.decks(sets, pool),
            _ => Vec::new(),
        };
        // A file that doesn't read is listed apart, never hiding the rest.
        let (mut games, mut broken_games) = (Vec::new(), Vec::new());
        for (kind, root) in [(Games::Limited, limited), (Games::Constructed, library.map(Library::root))] {
            let Some(root) = root else { continue };
            let report = card::game::store::report(root);
            games.extend(report.games.into_iter().map(|game| (kind, game)));
            broken_games.extend(report.broken.into_iter().map(|file| (kind, file)));
        }
        games.sort_by(|a, b| b.1.id.cmp(&a.1.id));
        HomeRead { sets, pool, decks, games, broken_games }
    }
}

impl Play {
    /// The library at `dir` (made if it isn't there) with `candidates`
    /// registered ([`Library::register`]); none without a folder.
    pub(crate) fn open(dir: Option<PathBuf>, candidates: &[Candidate], editors: Vec<PathBuf>) -> Play {
        let Some(dir) = dir else {
            return Play { error: Some("There is no folder for the Play library.".into()), editors, ..Play::default() };
        };
        let opened = Library::open(&dir).and_then(|library| {
            let (sets, _, problems) = library.register(candidates)?;
            Ok((library, sets, problems))
        });
        let mut play = match opened {
            Ok((library, sets, problems)) => Play { library: Some(library), sets, problems, ..Play::default() },
            Err(err) => Play { error: Some(format!("Can't open the Play library: {err:#}")), ..Play::default() },
        };
        play.editors = editors;
        // Home's decks and games are read in the background once it shows.
        play.stale = true;
        play
    }

    fn apply(&mut self, read: HomeRead) {
        if let Some((sets, problems)) = read.sets {
            (self.sets, self.problems) = (sets, problems);
        }
        (self.pool, self.decks, self.games, self.broken_games) = (read.pool, read.decks, read.games, read.broken_games);
    }

    /// The sets to pick for limited: those editor windows have open
    /// first, then the others as registered.
    pub(crate) fn picker(&self) -> Vec<&KnownSet> {
        let open = |set: &&KnownSet| self.editors.iter().any(|root| same(root, &set.path));
        let (mut first, rest): (Vec<&KnownSet>, Vec<&KnownSet>) = self.sets.list().iter().partition(open);
        first.extend(rest);
        first
    }

    /// The code the registry knows the set at `root` by.
    pub(crate) fn code_of(&self, root: &Path) -> Option<String> {
        self.sets.list().iter().find(|set| same(&set.path, root)).map(|set| set.code.clone())
    }

    /// The set last used for limited, if its folder is there.
    pub(crate) fn last_limited(&self) -> Option<PathBuf> {
        self.sets.limited().filter(|set| !set.is_missing()).map(|set| set.path.clone())
    }
}

/// Whether two set folders are the same, canonically.
fn same(a: &Path, b: &Path) -> bool {
    card::platform::canonical_or_same(a) == card::platform::canonical_or_same(b)
}

/// Which games the Games page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Games {
    /// The limited set's (`<set>/games/`).
    #[default]
    Limited,
    /// The library's constructed games.
    Constructed,
}

/// What the deck builder is asked for when Play Mode opens its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeckWanted {
    /// The Constructed area's New Deck.
    New,
    /// A deck of the library, by stem.
    Open(String),
}

impl DraftView {
    /// Play Mode's view: limited play in the set at `root` (none: `None`),
    /// and the Play library `play`.
    pub(crate) fn play_mode(root: Option<PathBuf>, play: Play, cx: &mut Context<Self>) -> Self {
        let root = root.map(|root| card::platform::canonical_or_same(&root)).unwrap_or_default();
        let mut view = Self::new(root, cx);
        if let Some(library) = &play.library {
            let library = library.clone();
            let games = cx.new(|cx| GameView::constructed(library, cx));
            view._constructed = Some(cx.subscribe(&games, |this, _, event: &GameEvent, cx| match event {
                GameEvent::Changed(_) => {
                    // Home's games are read again when it shows.
                    this.play.stale = true;
                    cx.emit(DraftEvent::Library)
                }
                GameEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
            }));
            view.constructed = Some(games);
        }
        view.play = play;
        view.mount_decks(cx);
        view
    }

    /// The limited set's folder, if there is one.
    pub(crate) fn limited(&self) -> Option<&Path> {
        (!self.root.as_os_str().is_empty()).then_some(self.root.as_path())
    }

    /// The Play library, if Play Mode has one.
    pub(crate) fn library(&self) -> Option<&Library> {
        self.play.library.as_ref()
    }

    /// Drafts and plays limited in the set at `root` from now on (`None`:
    /// none), remembered in `sets.toml`. An open draft or game is left as
    /// Home leaves it: both are saved as they go, so nothing is lost.
    pub(crate) fn use_set(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        let root = root.map(|root| card::platform::canonical_or_same(&root));
        if root.as_deref() == self.limited() {
            return;
        }
        self.leave_games(cx);
        self.root = root.clone().unwrap_or_default();
        self.set = self.limited().and_then(|root| card::project::load_set(root).ok()).unwrap_or_default();
        self.legacy = Default::default();
        self.history.clear();
        self.closed.clear();
        self.set_games(cx);
        self.navigate(Page::History);
        if let Some(code) = root.as_deref().and_then(|root| self.play.code_of(root))
            && self.play.sets.set_limited(Some(&code))
        {
            self.save_sets(cx);
        }
        cx.emit(DraftEvent::Limited(root));
        cx.notify();
    }

    /// Puts the set `code`'s cards in the constructed pool, or takes them
    /// out, in `sets.toml`.
    pub(crate) fn set_constructed(&mut self, code: &str, on: bool, cx: &mut Context<Self>) {
        if self.play.sets.set_constructed(code, on) {
            self.save_sets(cx);
            self.reload_home(cx);
            cx.notify();
        }
    }

    /// Reads Home's sets, decks and games again in the background; what an
    /// older reading finds after a newer one started is dropped.
    pub(crate) fn reload_home(&mut self, cx: &mut Context<Self>) {
        self.play.stale = false;
        self.play.epoch += 1;
        let epoch = self.play.epoch;
        let (library, limited, pool) =
            (self.play.library.clone(), self.limited().map(Path::to_path_buf), self.play.pool.clone());
        let read = cx.background_spawn(async move { HomeRead::read(library.as_ref(), limited.as_deref(), pool) });
        self.play.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                if this.play.epoch == epoch {
                    this.play.apply(read);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Reads Home's lists when they're due and Home shows: as it draws.
    pub(super) fn reload_home_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.play.stale && self.page == Page::History {
            self.reload_home(cx);
        }
    }

    /// Writes `sets.toml`; the window commits it with the library's other
    /// changes once they settle.
    fn save_sets(&mut self, cx: &mut Context<Self>) {
        let Some(library) = &self.play.library else { return };
        match library.save_sets(&self.play.sets) {
            Ok(()) => cx.emit(DraftEvent::Library),
            Err(err) => self.error = Some(format!("{err:#}")),
        }
    }

    /// The sets editor windows have open now (the window asks when it
    /// comes to the front, and an editor opening Play Mode tells it). Only
    /// a set no editor had open before is registered: the Recent list and
    /// the Sample Set are registered once, as the window opens.
    pub(crate) fn refresh_sets(&mut self, editors: Vec<PathBuf>, cx: &mut Context<Self>) {
        let new: Vec<Candidate> = editors
            .iter()
            .filter(|root| !self.play.editors.iter().any(|known| same(known, root)))
            .flat_map(|root| crate::play_library::candidates_from(Some(root), &[], None))
            .collect();
        self.play.editors = editors;
        if let (Some(library), false) = (&self.play.library, new.is_empty()) {
            match library.register(&new) {
                Ok((sets, _, problems)) => (self.play.sets, self.play.problems) = (sets, problems),
                Err(err) => self.play.problems = vec![format!("{err:#}")],
            }
            if self.page == Page::History {
                self.reload_home(cx);
            }
        }
        cx.notify();
    }

    /// Files of the library changed (a deck saved, a game played, a hand
    /// edit): Home's sets, decks and games follow (now when it shows, else
    /// as it opens), and so does the constructed game at the table.
    pub(crate) fn library_changed(&mut self, paths: &std::collections::HashSet<PathBuf>, cx: &mut Context<Self>) {
        if self.page == Page::History {
            self.reload_home(cx);
        } else {
            self.play.stale = true;
        }
        if let Some(games) = &self.constructed {
            games.update(cx, |games, cx| games.files_changed(paths, None, cx));
        }
        cx.notify();
    }

    /// Makes the limited set's Games page for the set now in use (none
    /// without a set), its events sent on as the view's.
    pub(super) fn set_games(&mut self, cx: &mut Context<Self>) {
        self.game = self.limited().map(|root| {
            let root = root.to_path_buf();
            cx.new(|cx| GameView::new(root, cx))
        });
        self._game_events = self.game.as_ref().map(|game| {
            cx.subscribe(game, |_, _, event: &GameEvent, cx| match event {
                GameEvent::Changed(file) => cx.emit(DraftEvent::Changed(file.clone())),
                GameEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
            })
        });
    }

    /// Stops both tables' bots, as leaving the Games page does.
    pub(super) fn leave_games(&mut self, cx: &mut Context<Self>) {
        for games in self.game.iter().chain(&self.constructed) {
            games.update(cx, |games, _| games.stop());
        }
    }

    /// Shows the Games page of `kind`. The other kind's table goes out of
    /// sight with its game still open: its bots stop as leaving the page
    /// stops them, so none moves unseen.
    pub(super) fn show_games(&mut self, kind: Games, cx: &mut Context<Self>) {
        let hidden = match kind {
            Games::Limited => &self.constructed,
            Games::Constructed => &self.game,
        };
        if let Some(games) = hidden {
            games.update(cx, |games, _| games.stop());
        }
        self.navigate(Page::Game);
        self.games_of = kind;
    }

    /// The constructed games' home: the library's games and a new one.
    pub(crate) fn open_constructed_games(&mut self, cx: &mut Context<Self>) {
        let Some(games) = self.constructed.clone() else { return };
        self.show_games(Games::Constructed, cx);
        games.update(cx, |games, _| games.show_home());
    }

    /// A `play:<command>` screenshot step: `home`, `setup`, `bots-demo`
    /// or `bots-demo=<engine:model>` (LLM bots on made-up models,
    /// [`Self::screenshot_bots_demo`]),
    /// `set=<n>` (the picker's nth set), `games`, `constructed`, `decks`,
    /// `closed`.
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_play(&mut self, command: &str, cx: &mut Context<Self>) {
        match command.split_once('=') {
            Some(("bots-demo", key)) => self.screenshot_bots_demo(key),
            Some(("set", n)) => {
                let path = n.parse::<usize>().ok().and_then(|n| self.play.picker().get(n).map(|set| set.path.clone()));
                self.use_set(path, cx);
            }
            _ => match command {
                "home" => self.navigate(Page::History),
                "setup" => self.navigate(Page::Setup),
                "bots-demo" => self.screenshot_bots_demo("codex:gpt-quick"),
                "games" => self.open_games(cx),
                "constructed" => self.open_constructed_games(cx),
                "decks" => self.open_decks(None, cx),
                "closed" => self.show_closed = !self.show_closed,
                other => eprintln!("screenshot: bad play step {other:?}"),
            },
        }
        cx.notify();
    }

    /// The constructed games' table.
    pub(crate) fn constructed_games(&self) -> Option<&Entity<GameView>> {
        self.constructed.as_ref()
    }

    /// The Decks page, for a new deck or one of the library's.
    pub(crate) fn open_decks(&mut self, wanted: Option<DeckWanted>, cx: &mut Context<Self>) {
        self.navigate(Page::Decks);
        self.deck_wanted = wanted;
        if let Some(builder) = self.deck_builder_view() {
            let (new, open) = match self.take_deck_wanted() {
                Some(DeckWanted::New) => (true, None),
                Some(DeckWanted::Open(stem)) => (false, Some(stem)),
                None => (false, None),
            };
            builder.update(cx, |builder, cx| builder.want(new, open.as_deref(), cx));
        }
        cx.notify();
    }

    /// Mounts the deck builder on the Decks page ([`Page::Decks`]). The
    /// builder reads what is wanted with [`Self::take_deck_wanted`].
    pub(crate) fn mount_deck_builder(&mut self, builder: AnyView, cx: &mut Context<Self>) {
        self.deck_builder = Some(builder);
        cx.notify();
    }

    /// The deck builder mounted on the Decks page (`crate::deck_view`).
    pub(crate) fn deck_builder_view(&self) -> Option<Entity<crate::deck_view::DeckView>> {
        self.deck_builder.clone().and_then(|view| view.downcast().ok())
    }

    /// What the Constructed area asked the Decks page for, once.
    pub(crate) fn take_deck_wanted(&mut self) -> Option<DeckWanted> {
        self.deck_wanted.take()
    }
}
