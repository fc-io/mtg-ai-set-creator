//! Play Mode's Limited as a workspace: the editor's own shell, as
//! Constructed is ([`super::constructed`]), on the sets a person has added
//! to it. Play Mode's window shows it (`drafts/limited.rs`).
//!
//! - **The sets.** Only those added show in the tree ([`tree`]), by Add
//!   Set… here. The list is `in_limited` in the Play library's `sets.toml`
//!   (`card::play::Sets`), which already knows each set's code and folder,
//!   and is this computer's own: adding or removing a set writes nothing in
//!   the set, and a collaborator never sees it. Sets with drafts or games
//!   from before there was such a list are added by themselves, each looked
//!   at once ([`Workspace::add_played_sets`]).
//! - **A set's folder** has its Pick order, Set analytics, Events, Active
//!   Games, Draft Lobby and Game Lobby. The games are [`super::games`]'.
//! - **Tabs.** The others are a [`LimitedPage`] ([`page`]) around the part
//!   of [`DraftView`] it opens ([`DraftView::open_part`]).
//!
//! Rows and tabs are known by paths in the set: an event's is its file, the
//! rest are only names under the set's `.mtg/` ([`Spot`]). The workspace's
//! own folder, for its session and chats, is the library's `.mtg/limited/`;
//! without a library it is a temporary one, and nothing is remembered.

mod actions;
#[cfg(test)]
mod event_tests;
mod finder;
mod page;
#[cfg(feature = "screenshot")]
mod script;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};
use card::play::{Candidate, Library, Sets};
use card::watch::FileStamp;
use gpui_kit::*;

use super::games::LimitedEvent;
use super::*;
use crate::draft_view::EventSummary;

pub use actions::*;
pub use page::LimitedPage;

/// Limited's own folder in the Play library.
const DIR: &str = ".mtg/limited";
/// In it, the codes of the sets that were missing when the others were
/// looked at for drafts and games: to look at once they are back.
const UNSEEN: &str = "unseen-sets";
const GREETING: &str = "The agent can't see your drafts yet.";

/// What of a set a row or tab is, by its path in the set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum Spot {
    /// The set's folder itself.
    Set,
    PickOrder,
    Analytics,
    /// The folder of its events.
    Events,
    /// Those closed.
    Closed,
    Event(String),
    /// Your saved build of an event, by its number from 1.
    Build(String, usize),
    Lobby,
}

impl Spot {
    const PICK_ORDER: &str = ".mtg/limited-pick-order";
    const ANALYTICS: &str = ".mtg/limited-analytics";
    const CLOSED: &str = ".mtg/limited-closed";
    const LOBBY: &str = ".mtg/limited-draft-lobby";
    const EVENTS: &str = "drafts";

    pub(in crate::workspace) fn path(&self, root: &Path) -> PathBuf {
        let event = |id: &str| root.join(Self::EVENTS).join(format!("{id}.json"));
        match self {
            Spot::Set => root.to_path_buf(),
            Spot::PickOrder => root.join(Self::PICK_ORDER),
            Spot::Analytics => root.join(Self::ANALYTICS),
            Spot::Events => root.join(Self::EVENTS),
            Spot::Closed => root.join(Self::CLOSED),
            Spot::Event(id) => event(id),
            Spot::Build(id, n) => event(id).join(format!("build-{n}")),
            Spot::Lobby => root.join(Self::LOBBY),
        }
    }

    fn of(root: &Path, path: &Path) -> Option<Spot> {
        let named = [Spot::Set, Spot::PickOrder, Spot::Analytics, Spot::Events, Spot::Closed, Spot::Lobby];
        if let Some(spot) = named.into_iter().find(|spot| spot.path(root) == path) {
            return Some(spot);
        }
        let mut parts = path.strip_prefix(root.join(Self::EVENTS)).ok()?.components();
        let mut next = || parts.next().map(|part| part.as_os_str().to_str());
        let id = next()??.strip_suffix(".json")?.to_owned();
        match next() {
            None => Some(Spot::Event(id)),
            Some(build) => {
                let n = build?.strip_prefix("build-")?.parse().ok()?;
                next().is_none().then_some(Spot::Build(id, n))
            }
        }
    }

    /// Whether it opens as a tab of its own.
    fn is_page(&self) -> bool {
        matches!(self, Spot::PickOrder | Spot::Analytics | Spot::Event(_) | Spot::Lobby)
    }
}

/// A set added to Limited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) struct LimitedSet {
    pub(in crate::workspace) code: String,
    pub(in crate::workspace) name: String,
    pub(in crate::workspace) root: PathBuf,
    /// Its folder is gone, or no set any more.
    pub(in crate::workspace) missing: bool,
}

/// A set's saved events, read in the background once its folder is open or
/// a search looks at them.
#[derive(Default)]
struct Events {
    /// By ID, which begins with when each began.
    list: BTreeMap<String, EventSummary>,
    read: bool,
    /// Why they can't be listed at all.
    problem: Option<String>,
    /// What changed since it was last read: these events, or all of them.
    due: BTreeSet<String>,
    all_due: bool,
    reading: Option<Task<()>>,
}

/// What reading a set's events found.
enum EventsRead {
    All(anyhow::Result<Vec<EventSummary>>),
    Some(Vec<(String, Option<EventSummary>)>),
}

/// What a Limited workspace keeps beside the editor's state.
pub(super) struct Limited {
    /// None when Play Mode has none: then the list isn't remembered.
    library: Option<Library>,
    known: Sets,
    /// Those added, as the tree lists them.
    sets: Vec<LimitedSet>,
    events: HashMap<PathBuf, Events>,
    /// What the files written here looked like then: a report of the same
    /// is no news ([`Workspace::limited_disk_changed`]).
    written: HashMap<PathBuf, Option<FileStamp>>,
    /// Without a library, the workspace's folder while it is open.
    _temporary: Option<tempfile::TempDir>,
}

impl Workspace {
    /// Limited, on the sets `library` lists for it; `candidates` are the
    /// sets the app knows of, to choose from without a library.
    pub(crate) fn limited(
        library: Option<Library>,
        candidates: &[Candidate],
        backend: Arc<dyn AgentBackend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let temporary = match library {
            Some(_) => None,
            None => tempfile::Builder::new().prefix("mtg-limited-").tempdir().ok(),
        };
        let folder = match (&library, &temporary) {
            (Some(library), _) => library.root().join(DIR),
            (None, Some(dir)) => dir.path().to_path_buf(),
            (None, None) => std::env::temp_dir().join("mtg-limited"),
        };
        if let Err(err) = std::fs::create_dir_all(&folder) {
            eprintln!("mtg-ai-set-creator: Limited can't make {}: {err}", folder.display());
        }
        let root = card::platform::canonical_or_same(&folder);
        let (mut known, problems) = library.as_ref().map(Library::sets).unwrap_or_default();
        if library.is_none() {
            known.register(candidates);
        }
        let mut this = Self::build(root.clone(), backend, WorkspaceKind::Limited, None, window, cx);
        let remembers = library.is_some();
        this.limited = Some(Limited {
            library,
            known,
            sets: Vec::new(),
            events: HashMap::new(),
            written: HashMap::new(),
            _temporary: temporary,
        });
        this.lock.opened_library();
        this.add_played_sets(cx);
        // The agent has nothing to go by here yet.
        this.right_open = false;
        // The games' places are there before their tabs are restored.
        this.list_sets(cx);
        this.expanded = session::saved_expanded(&root)
            .unwrap_or_else(|| this.limited_sets().iter().map(|set| set.root.clone()).collect());
        this.agent.update(cx, |agent, cx| {
            agent.set_greeting(GREETING);
            agent.set_project(root, cx);
        });
        this.restore_session(window, cx);
        if this.all_items().next().is_none() {
            this.focus_handle.focus(window, cx);
        }
        let notice = match remembers {
            true => (!problems.is_empty()).then(|| problems.join(" · ").into()),
            false => Some(
                "Play Mode can't open its library, so the sets you add and your tabs won't be remembered. Drafts are \
                 still saved in their sets."
                    .into(),
            ),
        };
        this.notice = notice.or(this.notice.take());
        cx.notify();
        this
    }

    // ---- The sets ----

    /// Adds the known sets that have drafts or games already, so that no
    /// one's look gone. Each set is looked at once: one taken out stays out.
    /// A missing one is looked at when it is back.
    fn add_played_sets(&mut self, cx: &mut Context<Self>) {
        let unseen = self.root(cx).join(UNSEEN);
        let Some(limited) = self.limited.as_mut() else { return };
        let left = std::fs::read_to_string(&unseen).ok();
        let left: Option<Vec<&str>> = left.as_deref().map(|codes| codes.lines().collect());
        if left.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        let looked = limited.known.list().iter().filter(|set| left.as_ref().is_none_or(|l| l.contains(&&*set.code)));
        let (missing, there): (Vec<_>, Vec<_>) = looked.cloned().partition(|set| set.is_missing());
        let mut known = limited.known.clone();
        let mut added = false;
        for set in there.iter().filter(|set| was_played(&set.path)) {
            added |= known.set_in_limited(&set.code, true);
        }
        if added && let Err(err) = self.keep_sets(known, cx) {
            // Not marked as looked at: the next start tries again.
            return self.say_error(Err(err), cx);
        }
        let codes: String = missing.iter().map(|set| format!("{}\n", set.code)).collect();
        if let Err(err) = std::fs::write(&unseen, codes) {
            eprintln!("mtg-ai-set-creator: {}: {err}", unseen.display());
        }
    }

    /// The folders of the added sets that are there.
    pub(crate) fn limited_roots(&self) -> Vec<PathBuf> {
        self.limited_sets().iter().filter(|set| !set.missing).map(|set| set.root.clone()).collect()
    }

    /// With no tab open: the Draft Lobby of the set last opened from an
    /// editor or added, else of the first.
    pub(crate) fn show_some_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.all_items().next().is_some() {
            return;
        }
        let last = self.limited.as_ref().and_then(|limited| Some(limited.known.limited()?.code.clone()));
        let there = || self.limited_sets().iter().filter(|set| !set.missing);
        let set = there().find(|set| Some(&set.code) == last.as_ref()).or_else(|| there().next());
        if let Some(root) = set.map(|set| set.root.clone()) {
            self.open_path(Spot::Lobby.path(&root), window, cx);
        }
    }

    /// The Draft Lobby of the set at `root`, added if it wasn't.
    pub(crate) fn show_set(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.add_limited_set(root, window, cx);
        self.say_error(result, cx);
    }

    pub(super) fn limited_sets(&self) -> &[LimitedSet] {
        self.limited.as_ref().map(|limited| limited.sets.as_slice()).unwrap_or_default()
    }

    pub(super) fn limited_set(&self, root: &Path) -> Option<&LimitedSet> {
        self.limited_sets().iter().find(|set| set.root == root)
    }

    /// The set `path` is in (or is), and what of it.
    pub(super) fn limited_spot(&self, path: &Path) -> Option<(&LimitedSet, Spot)> {
        let set = self.set_with(path)?;
        Some((set, Spot::of(&set.root, path)?))
    }

    /// The added set whose folder `path` is in: the inner one, should one
    /// set's folder lie in another's.
    fn set_with(&self, path: &Path) -> Option<&LimitedSet> {
        let within = self.limited_sets().iter().filter(|set| path.starts_with(&set.root));
        within.max_by_key(|set| set.root.as_os_str().len())
    }

    /// The set the menus act on: the active tab's, else the tree's selected
    /// row's, else the only one.
    pub(super) fn active_limited_set(&self, cx: &App) -> Option<&LimitedSet> {
        let of_tab = self.active_item().and_then(|item| self.set_with(item.path(cx)));
        of_tab.or_else(|| self.set_with(self.tree_selected.as_deref()?)).or(match self.limited_sets() {
            [only] => Some(only),
            _ => None,
        })
    }

    /// The status bar's count.
    pub(super) fn limited_counts(&self) -> String {
        match &self.limited {
            Some(limited) => crate::ui::count(limited.sets.len(), "set", "sets"),
            None => String::new(),
        }
    }

    /// Lists the sets `known` says were added; their games follow.
    fn list_sets(&mut self, cx: &mut Context<Self>) {
        let Some(limited) = self.limited.as_mut() else { return };
        let there = |sets: &[LimitedSet]| -> Vec<PathBuf> {
            sets.iter().filter(|set| !set.missing).map(|set| set.root.clone()).collect()
        };
        let before = there(&limited.sets);
        limited.sets = limited
            .known
            .in_limited()
            .map(|set| {
                let root = card::platform::canonical_or_same(&set.path);
                // As the set has it now; the library's list learns a new
                // name when Play Mode next looks at the sets.
                let missing = set.is_missing();
                let now = if missing { None } else { card::project::load_set(&root).ok() };
                let now = now.map(|set| set.name).unwrap_or_default();
                let named = [now, set.name.clone()].into_iter().find(|name| !name.trim().is_empty());
                LimitedSet { code: set.code.clone(), name: named.unwrap_or_else(|| set.code.clone()), root, missing }
            })
            .collect();
        let now = there(&limited.sets);
        if now != before {
            cx.emit(LimitedEvent::Sets(now));
        }
        let roots: Vec<PathBuf> = limited.sets.iter().map(|set| set.root.clone()).collect();
        limited.events.retain(|root, _| roots.contains(root));
        for set in limited.sets.iter().filter(|set| !set.missing) {
            // Its folder is the set from here on, whatever its set.toml is.
            card::links::opened(&set.root);
        }
        self.show_games_of(&roots, cx);
    }

    /// `sets.toml` may have changed, or a set's folder come or gone: the
    /// tree follows, and so does a tab that waited for its set.
    pub(crate) fn limited_sets_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(limited) = self.limited.as_mut() else { return };
        if let Some(library) = &limited.library {
            limited.known = library.sets().0;
        }
        let before = limited.sets.clone();
        self.list_sets(cx);
        if self.limited_sets() == before {
            return;
        }
        // Another window took it out.
        for set in &before {
            if self.limited_set(&set.root).is_none() {
                self.close_set_tabs(&set.root, window, cx);
            }
        }
        // Back in its place: its events and games were last looked for there
        // in vain.
        let back = |set: &&LimitedSet| before.iter().any(|was| was.root == set.root && was.missing && !set.missing);
        let back: Vec<PathBuf> = self.limited_sets().iter().filter(back).map(|set| set.root.clone()).collect();
        for root in back {
            self.limited_files_changed(&root, &[root.clone()].into(), cx);
        }
        for page in self.limited_pages() {
            let root = page.read(cx).root().to_path_buf();
            let was = before.iter().find(|set| set.root == root).map(|set| set.missing);
            if was != self.limited_set(&root).map(|set| set.missing) {
                self.load_page(&page, window, cx);
            }
        }
    }

    /// Play Mode's window came to the front: a missing set may be back, and
    /// a set that couldn't be watched may have changed.
    pub(crate) fn limited_activated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.limited_sets_changed(window, cx);
        let roots: Vec<PathBuf> = self.limited_sets().iter().map(|set| set.root.clone()).collect();
        for root in roots {
            if self.events_of(&root).is_some_and(|events| events.read) {
                self.read_events(&root, None, cx);
            }
        }
    }

    /// Adds the set in the folder `path` to Limited, or shows it if it is
    /// there already, with its Draft Lobby.
    pub(crate) fn add_limited_set(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let path = card::platform::canonical_or_same(path);
        ensure!(
            path.join(card::project::SET_FILE).is_file(),
            "{} isn't a set's folder: it has no {}.",
            path.display(),
            card::project::SET_FILE
        );
        let meta = card::project::load_set(&path).unwrap_or_default();
        let limited = self.limited.as_mut().context("This isn't Limited.")?;
        let mut known = match &limited.library {
            Some(library) => library.sets().0,
            None => limited.known.clone(),
        };
        known.register(&[Candidate { path: path.clone(), name: meta.name, code: meta.code }]);
        let code = known.list().iter().find(|set| set.path == path).map(|set| set.code.clone());
        let code = code.context("Play Mode's list of sets is full.")?;
        let changed = known.set_in_limited(&code, true) | known.set_limited(Some(&code));
        if changed || self.limited_set(&path).is_none() {
            self.keep_sets(known, cx)?;
        }
        self.expanded.insert(path.clone());
        self.open_path(Spot::Lobby.path(&path), window, cx);
        self.save_session(cx);
        Ok(())
    }

    /// Takes a set out of Limited: its row and its tabs. The set and its
    /// drafts stay as they are, and adding it again brings them back.
    pub(crate) fn remove_limited_set(
        &mut self,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let set = self.limited_set(root).context("That set isn't in Limited.")?.clone();
        let limited = self.limited.as_ref().context("This isn't Limited.")?;
        let mut known = match &limited.library {
            Some(library) => library.sets().0,
            None => limited.known.clone(),
        };
        known.set_in_limited(&set.code, false);
        self.keep_sets(known, cx)?;
        self.close_set_tabs(root, window, cx);
        self.expanded.retain(|path| !path.starts_with(root));
        self.tree_selected = self.tree_selected.take().filter(|path| !path.starts_with(root));
        self.save_session(cx);
        self.notice = Some(format!("Took {} out of Limited. Its drafts stay in the set.", set.name).into());
        cx.notify();
        Ok(())
    }

    /// Writes the sets to the library, if there is one, and lists them.
    fn keep_sets(&mut self, known: Sets, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let limited = self.limited.as_mut().context("This isn't Limited.")?;
        limited.known = match &limited.library {
            Some(library) => {
                let written = library.merge_sets(&known)?;
                cx.emit(LimitedEvent::Library);
                written
            }
            None => known,
        };
        self.list_sets(cx);
        cx.notify();
        Ok(())
    }

    fn close_set_tabs(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> =
            self.all_items().map(|item| item.path(cx).to_path_buf()).filter(|path| path.starts_with(root)).collect();
        for path in paths {
            self.close_path(&path, window, cx);
        }
    }

    // ---- The events ----

    fn events_of(&self, root: &Path) -> Option<&Events> {
        self.limited.as_ref()?.events.get(root)
    }

    pub(super) fn limited_event(&self, root: &Path, id: &str) -> Option<&EventSummary> {
        self.events_of(root)?.list.get(id)
    }

    /// Reads the event `id` of the set at `root` again in the background,
    /// or all its events: one reading at a time, so an older one never lands
    /// on a newer.
    fn read_events(&mut self, root: &Path, id: Option<&str>, cx: &mut Context<Self>) {
        let Some(limited) = self.limited.as_mut() else { return };
        let events = limited.events.entry(root.to_path_buf()).or_default();
        match id {
            Some(id) => drop(events.due.insert(id.to_owned())),
            None => events.all_due = true,
        }
        self.read_due_events(root, cx);
    }

    fn read_due_events(&mut self, root: &Path, cx: &mut Context<Self>) {
        let Some(events) = self.limited.as_mut().and_then(|limited| limited.events.get_mut(root)) else { return };
        if events.reading.is_some() || (!events.all_due && events.due.is_empty()) {
            return;
        }
        let (all, due) = (std::mem::take(&mut events.all_due), std::mem::take(&mut events.due));
        let root = root.to_path_buf();
        let read = cx.background_spawn({
            let root = root.clone();
            async move {
                let read = |id: &String| EventSummary::read(&root, id);
                match all {
                    true => EventsRead::All(
                        card::draft::store::ids(&root).map(|ids| ids.iter().filter_map(read).collect::<Vec<_>>()),
                    ),
                    false => EventsRead::Some(due.iter().map(|id| (id.clone(), read(id))).collect()),
                }
            }
        });
        events.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                let events = this.limited.as_mut().and_then(|limited| limited.events.get_mut(&root));
                let Some(events) = events else { return };
                events.take(read);
                this.read_due_events(&root, cx);
                this.refresh_limited_finder(cx);
                this.redraw_tree(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The file `file` (`drafts/<id>.json`) of the set at `root` was
    /// written here: its row, the set's other tabs and its Game Lobby follow.
    fn event_written(&mut self, root: &Path, file: &str, cx: &mut Context<Self>) {
        let paths = std::collections::HashSet::from([root.join(file)]);
        self.limited_files_changed(root, &paths, cx);
        self.say_set_changed(root, file.to_owned(), cx);
    }

    /// Tells Play Mode's window that `file` of the set at `root` was written
    /// here, and knows it when the watcher reports it.
    pub(super) fn say_set_changed(&mut self, root: &Path, file: String, cx: &mut Context<Self>) {
        if let Some(limited) = self.limited.as_mut() {
            let path = root.join(&file);
            let stamp = FileStamp::of(&path);
            limited.written.insert(path, stamp);
        }
        cx.emit(LimitedEvent::Changed(root.to_path_buf(), file));
    }

    /// The disk changed under the set at `root`, as a watcher saw: by
    /// another app, an editor's window or `git`, or by this workspace, which
    /// took that in as it wrote it.
    pub(crate) fn limited_disk_changed(
        &mut self,
        root: &Path,
        paths: &std::collections::HashSet<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(limited) = self.limited.as_ref().filter(|_| self.limited_set(root).is_some()) else { return };
        let ours = |path: &PathBuf| limited.written.get(path).is_some_and(|stamp| *stamp == FileStamp::of(path));
        let paths: std::collections::HashSet<PathBuf> = paths.iter().filter(|path| !ours(path)).cloned().collect();
        if paths.is_empty() {
            return;
        }
        let set_file = root.join(card::project::SET_FILE);
        if paths.iter().any(|path| set_file.starts_with(path)) {
            // Renamed, or its folder gone or back.
            self.limited_sets_changed(window, cx);
        }
        self.limited_files_changed(root, &paths, cx);
        // An open event changed under its tab: the tab shows it as it is now.
        for page in self.limited_pages() {
            let changed = {
                let page = page.read(cx);
                paths.iter().any(|path| page.path().starts_with(path)) && page.differs_from_disk(cx)
            };
            if changed {
                self.load_page(&page, window, cx);
            }
        }
    }

    /// Files of the set at `root` changed. Its tabs take it in when they
    /// next show: each reads every draft again.
    pub(crate) fn limited_files_changed(
        &mut self,
        root: &Path,
        paths: &std::collections::HashSet<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if self.limited_set(root).is_none() {
            return;
        }
        let read = self.events_of(root).is_some_and(|events| events.read || events.reading.is_some());
        if read {
            let folder = Spot::Events.path(root);
            if paths.iter().any(|path| folder.starts_with(path)) {
                self.read_events(root, None, cx);
            } else {
                for path in paths {
                    if let Some(Spot::Event(id)) = Spot::of(root, path) {
                        self.read_events(root, Some(&id), cx);
                    }
                }
            }
        }
        for page in self.limited_pages() {
            page.update(cx, |page, cx| page.files_changed(root, paths, cx));
        }
        self.games_changed(paths, None, cx);
        cx.notify();
    }

    /// As the workspace draws: reads the events the tree is about to list,
    /// and has the tabs in sight take in what changed.
    pub(super) fn follow_limited(&mut self, cx: &mut Context<Self>) {
        if self.limited.is_none() {
            return;
        }
        let searching = self.filter_query(cx).is_some();
        let unread: Vec<PathBuf> = self
            .limited_sets()
            .iter()
            .filter(|set| !set.missing && (searching || self.expanded.contains(&set.root)))
            .filter(|set| self.events_of(&set.root).is_none())
            .map(|set| set.root.clone())
            .collect();
        for root in unread {
            self.read_events(&root, None, cx);
        }
        for pane in &self.panes {
            if let Some(TabItem::Limited(page)) = pane.active_item()
                && page.read(cx).is_stale()
            {
                let page = page.clone();
                cx.defer(move |cx| page.update(cx, |page, cx| page.catch_up(cx)));
            }
        }
    }
}

impl Events {
    fn take(&mut self, read: EventsRead) {
        self.reading = None;
        match read {
            EventsRead::All(Ok(list)) => {
                self.list = list.into_iter().map(|event| (event.id.clone(), event)).collect();
                (self.read, self.problem) = (true, None);
            }
            EventsRead::All(Err(err)) => {
                self.list.clear();
                (self.read, self.problem) = (true, Some(format!("The set's drafts can't be read: {err:#}")));
            }
            EventsRead::Some(list) => {
                for (id, event) in list {
                    match event {
                        Some(event) => drop(self.list.insert(id, event)),
                        None => drop(self.list.remove(&id)),
                    }
                }
            }
        }
    }
}

/// Whether the set at `root` has a draft or a game.
fn was_played(root: &Path) -> bool {
    ["drafts", card::game::store::DIR].iter().any(|dir| {
        let files = std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten();
        files.filter_map(|file| file.file_name().into_string().ok()).any(|name| {
            // As the app names them: not hidden, not a README.
            card::play::is_play_file(&format!("{dir}/{name}"))
        })
    })
}
