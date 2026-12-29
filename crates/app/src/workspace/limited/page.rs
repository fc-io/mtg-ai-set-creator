//! A tab of Limited: a set's Draft Lobby, its Pick order or Set analytics,
//! or one of its events. It keeps the tab's name and place, and draws the
//! part of [`DraftView`] it opened. A lobby whose event starts becomes that
//! event's tab. One whose set or event isn't there says so, and shows it
//! once it is back.
//!
//! An event is one tab with four views, Draft, Deck, Results and Replay
//! (`draft_view/event_tab.rs`), and opens where you are in it. Its bots work
//! while a tab has it open, also behind another; closing the last one stops
//! them ([`crate::draft_view`]'s desks), and opening it again goes on from
//! the file. LLM bots wait for Resume Bots then, as they cost.

use std::collections::HashSet;

use super::*;
use crate::draft_view::{DraftEvent, DraftView, EditorTask, Part};
use crate::theme;
use crate::ui;

pub struct LimitedPage {
    root: PathBuf,
    /// The set's code, before an overview's name.
    code: String,
    spot: Spot,
    path: PathBuf,
    title: SharedString,
    shows: Shows,
    /// Files changed while it was out of sight.
    stale: HashSet<PathBuf>,
    focus: FocusHandle,
    _follow: Vec<Subscription>,
}

/// What a tab shows.
enum Shows {
    View(Entity<DraftView>),
    /// Why there is nothing to draw, and the button that helps.
    Note {
        why: SharedString,
        offer: Option<Offer>,
    },
}

/// What a tab with nothing to draw offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offer {
    /// For a closed event.
    Reopen,
    /// For a set whose folder is gone: open it from where it is.
    OpenSet,
}

impl LimitedPage {
    fn new(set: &LimitedSet, spot: Spot, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            root: set.root.clone(),
            code: set.code.clone(),
            path: PathBuf::new(),
            title: "".into(),
            spot: Spot::Set,
            shows: Shows::Note { why: "".into(), offer: None },
            stale: HashSet::new(),
            focus: cx.focus_handle(),
            _follow: Vec::new(),
        };
        page.be(spot, None);
        page
    }

    /// Is the tab of `spot` from now on; an event's is named `title`.
    fn be(&mut self, spot: Spot, title: Option<String>) {
        self.path = spot.path(&self.root);
        let name = match &spot {
            Spot::PickOrder => "Pick order",
            Spot::Analytics => "Set analytics",
            Spot::Lobby => "Draft Lobby",
            _ => "",
        };
        self.title = match (&spot, title) {
            (_, Some(title)) => title.into(),
            (Spot::Event(id), None) => EventSummary::title_of(id).into(),
            _ => format!("{} · {name}", self.code).into(),
        };
        self.spot = spot;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    pub(in crate::workspace) fn root(&self) -> &Path {
        &self.root
    }

    pub(in crate::workspace) fn view(&self) -> Option<&Entity<DraftView>> {
        match &self.shows {
            Shows::View(view) => Some(view),
            Shows::Note { .. } => None,
        }
    }

    /// Why nothing shows, when nothing does.
    #[cfg(test)]
    pub(super) fn why(&self) -> Option<&str> {
        match &self.shows {
            Shows::View(_) => None,
            Shows::Note { why, .. } => Some(why),
        }
    }

    fn say(&mut self, why: impl Into<SharedString>, offer: Option<Offer>) {
        self.shows = Shows::Note { why: why.into(), offer };
        self._follow.clear();
        self.stale.clear();
    }

    pub(super) fn files_changed(&mut self, root: &Path, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        // An event's own writes are its desk's.
        let own = matches!(self.spot, Spot::Event(_)) && paths.iter().all(|path| *path == self.path);
        if self.root == root && self.view().is_some() && !own {
            self.stale.extend(paths.iter().cloned());
            cx.notify();
        }
    }

    /// Whether an event's tab shows it otherwise than its file has it now.
    /// (One that has nothing to show looks again too.)
    pub(super) fn differs_from_disk(&self, cx: &App) -> bool {
        let Spot::Event(id) = &self.spot else { return false };
        let shown = self.view().and_then(|view| view.read(cx).shown_event());
        shown.is_none() || shown != card::draft::store::read(&self.root, id).ok().as_ref()
    }

    pub(super) fn is_stale(&self) -> bool {
        !self.stale.is_empty()
    }

    /// Takes in what changed while the tab was out of sight.
    pub(super) fn catch_up(&mut self, cx: &mut Context<Self>) {
        let paths = std::mem::take(&mut self.stale);
        let Some(view) = self.view().cloned().filter(|_| !paths.is_empty()) else { return };
        let (root, cards) = (&self.root, card::folders::cards_dir(&self.root));
        // What a set is read with; a report may name only the folder above.
        let with_set = [
            root.join(card::project::SET_FILE),
            card::folders::keywords_dir(root),
            root.join(card::lang::LOCALES_DIR),
            root.join(card::card_types::DIR),
        ];
        let touches = |place: &Path| paths.iter().any(|path| path.starts_with(place) || place.starts_with(path));
        let set = with_set.iter().any(|place| touches(place));
        let set = set.then(|| card::project::load_set(root).ok()).flatten();
        let cards_changed = touches(&cards);
        view.update(cx, |view, cx| view.files_changed(&paths, set, cards_changed, cx));
    }
}

impl EventEmitter<Offer> for LimitedPage {}

impl Focusable for LimitedPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.view().map_or_else(|| self.focus.clone(), |view| view.focus_handle(cx))
    }
}

impl Render for LimitedPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (why, offer) = match &self.shows {
            Shows::View(view) => return div().size_full().child(view.clone()),
            Shows::Note { why, offer } => (why.clone(), *offer),
        };
        let button = offer.map(|offer| {
            let (id, label) = match offer {
                Offer::Reopen => ("reopen-event", "Reopen"),
                Offer::OpenSet => ("find-missing-set", "Open a Set…"),
            };
            ui::small_button(id, label, cx).on_click(cx.listener(move |_, _, _, cx| cx.emit(offer))).test_support()
        });
        let colors = theme::colors(cx);
        let page = ui::stack().p_4().gap_3().child(ui::page_title(self.title.clone(), cx));
        let page = page.child(ui::note(why, cx)).children(button.map(|button| ui::row().child(button)));
        div()
            .size_full()
            .track_focus(&self.focus)
            .bg(colors.editor_background)
            .text_color(colors.text)
            .child(page.debug_selector(|| "limited-note".into()))
    }
}

impl Workspace {
    /// Limited's tabs, each once.
    pub(in crate::workspace) fn limited_pages(&self) -> Vec<Entity<LimitedPage>> {
        self.all_items()
            .filter_map(|item| match item {
                TabItem::Limited(page) => Some(page.clone()),
                _ => None,
            })
            .collect()
    }

    /// Whether a tab `session.toml` names can come back: one of a set still
    /// added, and an event whose file is there (or whose set is missing,
    /// which may be back).
    pub(in crate::workspace) fn limited_tab_there(&self, path: &Path) -> bool {
        self.limited_spot(path).is_some_and(|(set, spot)| {
            spot.is_page() && (!matches!(spot, Spot::Event(_)) || set.missing || path.is_file())
        })
    }

    /// A tab on what of a set `path` is, if it is one of Limited's pages.
    pub(in crate::workspace) fn new_limited_page(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let (set, spot) = self.limited_spot(path)?;
        if !spot.is_page() {
            return None;
        }
        let set = set.clone();
        let page = cx.new(|cx| LimitedPage::new(&set, spot, cx));
        self.load_page(&page, window, cx);
        cx.subscribe_in(&page, window, |this, page, offer: &Offer, window, cx| {
            if *offer == Offer::OpenSet {
                return cx.emit(LimitedEvent::Editor(page.read(cx).root.clone(), EditorTask::OpenSet));
            }
            let (root, spot) = (page.read(cx).root.clone(), page.read(cx).spot.clone());
            if let Spot::Event(id) = spot {
                let result = this.reopen_event(&root, &id, cx);
                this.say_error(result, cx);
                this.load_page(page, window, cx);
            }
        })
        .detach();
        Some(TabItem::Limited(page))
    }

    /// The part of [`DraftView`] a tab opens.
    fn part_of(spot: &Spot) -> Option<Part> {
        Some(match spot {
            Spot::Lobby => Part::Lobby,
            Spot::PickOrder => Part::PickOrder,
            Spot::Analytics => Part::Analytics,
            // Or further on, where the event is.
            Spot::Event(_) => Part::Table,
            Spot::Set | Spot::Events | Spot::Closed | Spot::Build(..) => return None,
        })
    }

    /// Opens what `page` is of, or has it say why it can't be.
    pub(super) fn load_page(&mut self, page: &Entity<LimitedPage>, window: &mut Window, cx: &mut Context<Self>) {
        let (root, spot) = (page.read(cx).root.clone(), page.read(cx).spot.clone());
        let Some(part) = Self::part_of(&spot) else { return };
        let missing = self.limited_set(&root).is_none_or(|set| set.missing);
        if missing {
            let why = format!(
                "This set's folder isn't at {} any more: it was moved, renamed or deleted, or its disk isn't \
                 connected. Connect the disk or put it back there, or remove the set from Limited and add it from its \
                 new place. Nothing is lost: its drafts are in its folder.",
                root.display()
            );
            return page.update(cx, |page, cx| {
                page.say(why, Some(Offer::OpenSet));
                cx.notify();
            });
        }
        let mut id = None;
        if let Spot::Event(event) = &spot {
            let Some(event) = EventSummary::read(&root, event) else {
                return page.update(cx, |page, cx| {
                    page.say("This event's file is gone from the set's drafts folder.", None);
                    cx.notify();
                });
            };
            let why = match event.problem.clone() {
                Some(problem) => Some((problem, None)),
                None => event.closed.then(|| ("This event is closed.".to_owned(), Some(Offer::Reopen))),
            };
            page.update(cx, |page, _| page.be(spot.clone(), Some(event.title.clone())));
            if let Some((why, offer)) = why {
                return page.update(cx, |page, cx| {
                    page.say(why, offer);
                    cx.notify();
                });
            }
            id = Some(event.id);
        }
        // An event open already is read again where it is: its tab keeps its
        // view, its place in it and the keys.
        let open = page.read(cx).view().filter(|view| view.read(cx).event_view().is_some()).cloned();
        if let Some(view) = open {
            if let Err(err) = view.update(cx, |view, cx| view.read_again(cx)) {
                page.update(cx, |page, _| page.say(format!("{err:#}"), None));
            }
            return page.update(cx, |_, cx| cx.notify());
        }
        let view = match DraftView::open_part(part, &root, id.as_deref(), cx) {
            Ok(view) => view,
            Err(err) => {
                return page.update(cx, |page, cx| {
                    page.say(format!("{err:#}"), None);
                    cx.notify();
                });
            }
        };
        if spot == Spot::PickOrder
            && let Some(set) = self.limited_set(&root)
        {
            let kept = crate::filters::Kept::new(&self.root(cx), set.code.clone());
            view.update(cx, |view, _| view.keep_order_filter(kept));
        }
        let weak = page.downgrade();
        let follow = vec![
            cx.observe_in(&view, window, move |this, _, window, cx| {
                if let Some(page) = weak.upgrade() {
                    this.page_followed(&page, window, cx);
                }
            }),
            cx.subscribe_in(&view, window, move |this, _, event: &DraftEvent, window, cx| {
                this.page_asks(&root, event, window, cx)
            }),
        ];
        page.update(cx, |page, cx| {
            page.shows = Shows::View(view);
            page.stale.clear();
            page._follow = follow;
            cx.notify();
        });
    }

    /// `page`'s view changed: a lobby that started or took up an event is
    /// that event's tab now, or shows the tab that has it already.
    fn page_followed(&mut self, page: &Entity<LimitedPage>, window: &mut Window, cx: &mut Context<Self>) {
        let (view, started) = {
            let this = page.read(cx);
            let Some(view) = this.view() else { return };
            let event = view.read(cx).shown_event();
            let started = event.filter(|d| this.spot == Spot::Lobby && !d.id.is_empty()).map(EventSummary::of);
            (view.clone(), started)
        };
        let Some(event) = started else { return };
        let spot = Spot::Event(event.id);
        let path = spot.path(page.read(cx).root());
        let is_there = |item: &TabItem, cx: &App| item.path(cx) == path;
        if self.all_items().any(|item| is_there(item, cx)) {
            view.update(cx, |view, cx| view.back_to_lobby(cx));
            self.show_existing(is_there, window, cx);
            return;
        }
        page.update(cx, |page, cx| {
            page.be(spot, Some(event.title));
            cx.notify();
        });
        self.save_session(cx);
        cx.notify();
    }

    /// What a set's tab asks of the workspace, or of Play Mode's window.
    fn page_asks(&mut self, root: &Path, event: &DraftEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            DraftEvent::Changed(file) => self.event_written(root, file, cx),
            DraftEvent::Open(path) => cx.emit(LimitedEvent::Open(path.clone())),
            DraftEvent::Editor(EditorTask::SetUpAi) => self.open_setup(crate::setup::SetupPage::Ai, window, cx),
            DraftEvent::Editor(task) => cx.emit(LimitedEvent::Editor(root.to_path_buf(), task.clone())),
            DraftEvent::Games(event) => {
                let result = self.open_set_lobby(root, event.as_deref(), window, cx);
                self.say_error(result, cx);
            }
            DraftEvent::Close(id) => {
                let result = self.close_limited_event(root, id, window, cx);
                self.say_error(result, cx);
            }
            DraftEvent::SamePacks(id) => {
                let result = self.same_packs(root, id, window, cx);
                self.say_error(result, cx);
            }
        }
    }

    // ---- What a row's menu does to an event ----

    /// Closes an unfinished event and its tabs, which stops its bots.
    pub(super) fn close_limited_event(
        &mut self,
        root: &Path,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        crate::draft_view::close_event(root, id, cx)?;
        self.close_path(&Spot::Event(id.to_owned()).path(root), window, cx);
        self.event_written(root, &format!("drafts/{id}.json"), cx);
        Ok(())
    }

    /// The set's Draft Lobby, with the deal of the event `id`.
    pub(super) fn same_packs(
        &mut self,
        root: &Path,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.open_lobby(root, window, cx)?.update(cx, |view, cx| view.same_packs(id, cx))
    }

    /// The set's Draft Lobby, in front.
    fn open_lobby(
        &mut self,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Entity<DraftView>> {
        let path = Spot::Lobby.path(root);
        self.open_path(path.clone(), window, cx);
        let lobby = self.limited_pages().into_iter().find(|page| page.read(cx).path() == path);
        lobby.and_then(|page| page.read(cx).view().cloned()).context("The Draft Lobby can't open.")
    }

    /// Simulate Draft: the Draft Lobby of the set at `root`, on a Booster
    /// draft of `source` ([`DraftView::simulate`]).
    pub(crate) fn simulate_in(
        &mut self,
        root: &Path,
        source: (String, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = card::platform::canonical_or_same(root);
        let result = self.add_limited_set(&root, window, cx).and_then(|()| self.open_lobby(&root, window, cx));
        let result = result.map(|view| view.update(cx, |view, cx| view.simulate(source, cx)));
        self.say_error(result, cx);
    }

    /// The tab the row or file `path` opens, and, for a saved build, which of
    /// its event's to show there ([`Self::show_build`]).
    pub(in crate::workspace) fn limited_target(&self, path: PathBuf) -> (PathBuf, Option<usize>) {
        match self.limited_spot(&path) {
            Some((set, Spot::Build(id, n))) => (Spot::Event(id).path(&set.root), Some(n)),
            _ => (path, None),
        }
    }

    /// Shows saved build `n` in the active tab, which was opened for it: its
    /// event's Deck view.
    pub(in crate::workspace) fn show_build(&mut self, n: Option<usize>, cx: &mut Context<Self>) {
        if let (Some(n), Some(event)) = (n, self.active_event(cx)) {
            event.update(cx, |event, cx| event.open_build(n, cx));
        }
    }

    /// The event of the active tab.
    pub(in crate::workspace) fn active_event(&self, cx: &App) -> Option<Entity<DraftView>> {
        let Some(TabItem::Limited(page)) = self.active_item() else { return None };
        page.read(cx).view().filter(|view| view.read(cx).event_view().is_some()).cloned()
    }

    pub(super) fn reopen_event(&mut self, root: &Path, id: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.change_event(root, id, cx, |d| d.closed = false)
    }

    pub(super) fn change_event(
        &mut self,
        root: &Path,
        id: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut card::draft::Draft),
    ) -> anyhow::Result<()> {
        crate::draft_view::change_event(root, id, cx, |d| {
            edit(d);
            Ok(())
        })?;
        self.event_written(root, &format!("drafts/{id}.json"), cx);
        Ok(())
    }
}
