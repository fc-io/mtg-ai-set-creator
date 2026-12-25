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
        play.load_decks();
        play
    }

    /// Reads `sets.toml`, the decks and Home's games again; `limited` is
    /// the limited set's folder.
    pub(crate) fn reload(&mut self, limited: Option<&Path>) {
        if let Some(library) = &self.library {
            (self.sets, self.problems) = library.sets();
        }
        self.load_decks();
        let games = |kind: Games, root: Option<&Path>| {
            let games = root.and_then(|root| card::game::store::load(root).ok()).unwrap_or_default();
            games.into_iter().map(move |game| (kind, game))
        };
        let library = self.library.as_ref().map(Library::root);
        self.games = games(Games::Limited, limited).chain(games(Games::Constructed, library)).collect();
        self.games.sort_by(|a, b| b.1.id.cmp(&a.1.id));
    }

    fn load_decks(&mut self) {
        self.decks = match &self.library {
            Some(library) => library.decks(&self.sets, &Pool::load(&self.sets)),
            None => Vec::new(),
        };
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
            view._constructed = Some(cx.subscribe(&games, |_, _, event: &GameEvent, cx| match event {
                GameEvent::Changed(_) => cx.emit(DraftEvent::Library),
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
            let limited = self.limited().map(Path::to_path_buf);
            self.play.reload(limited.as_deref());
            cx.notify();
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

    /// The sets editors have open now, and new ones to register (the
    /// window asks when it comes to the front).
    pub(crate) fn refresh_sets(&mut self, candidates: &[Candidate], editors: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.play.editors = editors;
        if let Some(library) = &self.play.library {
            match library.register(candidates) {
                Ok((sets, _, problems)) => (self.play.sets, self.play.problems) = (sets, problems),
                Err(err) => self.play.problems = vec![format!("{err:#}")],
            }
        }
        if self.page == Page::History {
            let limited = self.limited().map(Path::to_path_buf);
            self.play.reload(limited.as_deref());
        }
        cx.notify();
    }

    /// Files of the library changed (a deck saved, a game played, a hand
    /// edit): Home's sets, decks and games follow (now when it shows, else
    /// as it opens), and so does the constructed game at the table.
    pub(crate) fn library_changed(&mut self, paths: &std::collections::HashSet<PathBuf>, cx: &mut Context<Self>) {
        if self.page == Page::History {
            let limited = self.limited().map(Path::to_path_buf);
            self.play.reload(limited.as_deref());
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

    /// The constructed games' home: the library's games and a new one.
    pub(crate) fn open_constructed_games(&mut self, cx: &mut Context<Self>) {
        let Some(games) = self.constructed.clone() else { return };
        self.navigate(Page::Game);
        self.games_of = Games::Constructed;
        games.update(cx, |games, _| games.show_home());
    }

    /// A `play:<command>` screenshot step: `home`, `setup`, `set=<n>` (the
    /// picker's nth set), `games`, `constructed`, `decks`, `closed`.
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_play(&mut self, command: &str, cx: &mut Context<Self>) {
        match command.split_once('=') {
            Some(("set", n)) => {
                let path = n.parse::<usize>().ok().and_then(|n| self.play.picker().get(n).map(|set| set.path.clone()));
                self.use_set(path, cx);
            }
            _ => match command {
                "home" => self.navigate(Page::History),
                "setup" => self.navigate(Page::Setup),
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
    #[cfg(test)]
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
