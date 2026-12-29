//! Play Mode's sets. The **limited** set is the one set the view drafts
//! and plays limited games in: its `drafts/` and `games/` ([`DraftView`]'s
//! `root`; none at first when no set is open anywhere). The **Play
//! library** (`card::play`) holds what belongs to no set: the registry of
//! sets Play Mode knows (`sets.toml`, with the set last used for
//! limited), constructed formats, decks and games, with a history of its
//! own.
//!
//! Play Mode never takes a set's lock and writes nothing in a set but its
//! `drafts/` and `games/` files (and `.mtg/` caches). Who commits those
//! is the window's business (`workspace/drafts.rs`): an editor with the
//! set open, else Play Mode itself.
use super::*;
use card::play::{Candidate, KnownSet, Library, Sets};

/// Why there is no Play library.
pub(super) const NO_LIBRARY: &str = "Play Mode can't open the folder it keeps decks and its list of sets in, so Constructed isn't \
                          available. Check that the disk isn't full and that you may write in your own folders, then \
                          close Play Mode and open it again.";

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
    /// Home's lists need reading again ([`DraftView::reload_home`]).
    pub stale: bool,
    /// Which reading of Home's lists is the latest: an older one that
    /// finishes later is dropped.
    epoch: u64,
    reading: Option<Task<()>>,
}

/// Home's sets as read in the background ([`DraftView::reload_home`]).
struct HomeRead {
    sets: Option<(Sets, Vec<String>)>,
}

impl HomeRead {
    /// Reads `sets.toml`, off the UI thread.
    fn read(library: Option<&Library>) -> HomeRead {
        HomeRead { sets: library.map(Library::sets) }
    }
}

impl Play {
    /// The library at `dir` (made if it isn't there) with `candidates`
    /// registered ([`Library::register`]); none without a folder.
    pub(crate) fn open(dir: Option<PathBuf>, candidates: &[Candidate], editors: Vec<PathBuf>) -> Play {
        let Some(dir) = dir else {
            return Play { error: Some(NO_LIBRARY.into()), editors, ..Play::default() };
        };
        let opened = Library::open(&dir).and_then(|library| {
            let (sets, _, problems) = library.register(candidates)?;
            Ok((library, sets, problems))
        });
        let mut play = match opened {
            Ok((library, sets, problems)) => Play { library: Some(library), sets, problems, ..Play::default() },
            Err(err) => {
                eprintln!("mtg-ai-set-creator: can't open the Play library: {err:#}");
                Play { error: Some(NO_LIBRARY.into()), ..Play::default() }
            }
        };
        play.editors = editors;
        // Home's sets are read again in the background once it shows.
        play.stale = true;
        play
    }

    fn apply(&mut self, read: HomeRead) {
        if let Some((sets, problems)) = read.sets {
            (self.sets, self.problems) = (sets, problems);
        }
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
                    this.play.stale = true;
                    cx.emit(DraftEvent::Library)
                }
                GameEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
                GameEvent::Editor(task) => cx.emit(DraftEvent::Editor(None, task.clone())),
                GameEvent::Decks => this.open_constructed_mode(cx),
            }));
            view.constructed = Some(games);
        }
        view.play = play;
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
    /// Home leaves it: both are saved as they go, so nothing is lost. The
    /// lobby stays, dealing from the new set, and so does the start screen;
    /// any other page goes to Home.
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
        self.navigate(match self.page {
            page @ (Page::Start | Page::Lobby) => page,
            _ => Page::History,
        });
        if let Some(code) = root.as_deref().and_then(|root| self.play.code_of(root))
            && self.play.sets.set_limited(Some(&code))
        {
            self.save_sets(cx);
        }
        cx.emit(DraftEvent::Limited(root));
        cx.notify();
    }

    /// Whether the page lists the sets to pick from.
    pub(super) fn lists_sets(&self) -> bool {
        matches!(self.page, Page::History | Page::Lobby)
    }

    /// Reads Home's sets again in the background; what an
    /// older reading finds after a newer one started is dropped.
    pub(crate) fn reload_home(&mut self, cx: &mut Context<Self>) {
        self.play.stale = false;
        self.play.epoch += 1;
        let epoch = self.play.epoch;
        let library = self.play.library.clone();
        let read = cx.background_spawn(async move { HomeRead::read(library.as_ref()) });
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
        if self.play.stale && self.lists_sets() {
            self.reload_home(cx);
        }
    }

    /// Writes `sets.toml`; the window commits it with the library's other
    /// changes once they settle.
    fn save_sets(&mut self, cx: &mut Context<Self>) {
        let Some(library) = &self.play.library else { return };
        match library.save_sets(&self.play.sets) {
            Ok(()) => cx.emit(DraftEvent::Library),
            Err(err) => {
                eprintln!("mtg-ai-set-creator: can't save Play Mode's sets: {err:#}");
                self.error = Some("Play Mode couldn't remember this set for next time. You can still play it.".into());
            }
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
                Err(err) => {
                    eprintln!("mtg-ai-set-creator: can't add to Play Mode's sets: {err:#}");
                    self.play.problems = vec![
                        "Play Mode couldn't add the set to its list. Check that the disk isn't full, then open Play Mode \
                         again."
                            .into(),
                    ];
                }
            }
            if self.lists_sets() {
                self.reload_home(cx);
            }
        }
        self.look_at_decks(cx);
        cx.notify();
    }

    /// New Game's constructed decks again while it shows: one made or
    /// changed, or a set of theirs back in its place.
    fn look_at_decks(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Game
            && self.games_of == Games::Constructed
            && let Some(games) = &self.constructed
        {
            games.update(cx, |games, cx| {
                games.refresh_saved_decks();
                cx.notify();
            });
        }
    }

    /// Files of the library changed (a deck saved, a game played, a hand
    /// edit): Home's sets follow (now when it shows, else
    /// as it opens), and so does the constructed game at the table.
    pub(crate) fn library_changed(&mut self, paths: &std::collections::HashSet<PathBuf>, cx: &mut Context<Self>) {
        if self.lists_sets() {
            self.reload_home(cx);
        } else {
            self.play.stale = true;
        }
        if self.constructed_view.is_none()
            && let Some(games) = &self.constructed
        {
            games.update(cx, |games, cx| games.files_changed(paths, None, cx));
        }
        self.look_at_decks(cx);
        // The sidebar follows the formats and decks; open decks look for
        // themselves.
        if let Some(view) = &self.constructed_view {
            let (view, paths) = (view.clone(), paths.clone());
            if let Some(window) = self.window {
                // The window may be updating now.
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, cx| {
                            view.update(cx, |view, cx| view.library_changed(&paths, window, cx))
                        })
                        .ok();
                });
            }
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
            cx.subscribe(game, |this, _, event: &GameEvent, cx| match event {
                GameEvent::Changed(file) => cx.emit(DraftEvent::Changed(file.clone())),
                GameEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
                GameEvent::Editor(task) => this.editor(task.clone(), cx),
                GameEvent::Decks => {}
            })
        });
    }

    /// Stops both tables' bots, as leaving the Games page does.
    pub(super) fn leave_games(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = &self.constructed_view {
            view.update(cx, |view, cx| view.sync_game_visibility(false, cx));
        }
        for games in self.game.iter().chain(self.constructed.iter().filter(|_| self.constructed_view.is_none())) {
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
        if let (Some(view), Some(window), Some(library)) =
            (self.constructed_view.clone(), self.window, self.library().cloned())
        {
            self.open_constructed_mode(cx);
            let games = cx.new(|cx| GameView::constructed(library, cx));
            self._constructed = None;
            self.constructed = Some(games.clone());
            // A menu or deck action may already be updating the window.
            cx.defer(move |cx| {
                window
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.open_games_tab(games, window, cx));
                    })
                    .ok();
            });
            return;
        }
        let Some(games) = self.constructed.clone() else { return };
        self.show_games(Games::Constructed, cx);
        games.update(cx, |games, _| games.show_home());
    }

    /// A `play:<command>` screenshot step: `start`, `limited`,
    /// `constructed-mode` (the modes, as the start screen opens them),
    /// `home`, `lobby` (the Draft Lobby, on the format last chosen),
    /// `lobby=booster|sealed|arena`, `bots-demo` or
    /// `bots-demo=<engine:model>` (LLM bots on made-up models,
    /// [`Self::screenshot_bots_demo`]), `set=<n>` (the picker's nth set),
    /// `pick-order`, `analytics`, `games`, `constructed` (its games), `decks`,
    /// `closed`.
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_play(&mut self, command: &str, cx: &mut Context<Self>) {
        match command.split_once('=') {
            Some(("bots-demo", key)) => self.screenshot_bots_demo(key),
            Some(("lobby", format)) => {
                let format = match format {
                    "sealed" => Format::Sealed,
                    "arena" => Format::Arena,
                    _ => Format::Booster,
                };
                self.choose_format(format, cx);
            }
            Some(("set", n)) => {
                let path = n.parse::<usize>().ok().and_then(|n| self.play.picker().get(n).map(|set| set.path.clone()));
                self.use_set(path, cx);
            }
            _ => match command {
                "start" => self.open_start(cx),
                "limited" => self.open_limited(cx),
                "constructed-mode" => self.open_constructed_mode(cx),
                "lobby" => self.navigate(Page::Lobby),
                "home" => self.navigate(Page::History),
                "pick-order" => self.navigate(Page::Rank),
                "analytics" => self.navigate(Page::Analytics),
                "bots-demo" => self.screenshot_bots_demo("codex:gpt-quick"),
                "games" => self.open_games(cx),
                "constructed" => self.open_constructed_games(cx),
                "decks" => self.open_constructed_mode(cx),
                "closed" => self.show_closed = !self.show_closed,
                other => eprintln!("screenshot: bad play step {other:?}"),
            },
        }
        cx.notify();
    }

    /// Constructed's workspace.
    pub(crate) fn constructed_workspace(&self) -> Option<Entity<crate::workspace::Workspace>> {
        self.constructed_view.clone()
    }

    /// The constructed games' table.
    pub(crate) fn constructed_games(&self) -> Option<&Entity<GameView>> {
        self.constructed.as_ref()
    }
}
