//! Limited's parts, each drawn on its own: Play Mode's own window draws
//! the one its page is ([`DraftView::shown_part`]) under its row of
//! buttons; a pane ([`DraftView::open_part`]) draws one alone, as large as
//! the pane ([`DraftView::room`]), never as the window.
//!
//! **One event, one owner.** An event open in panes belongs to a *desk*: a
//! [`DraftView`] that draws nothing and holds the draft, its undo steps and
//! its bots' job. The panes on it keep what is a view's own (the card
//! selected, the scroll, a section's pan and zoom) and a copy of the
//! desk's draft to draw from. Every change goes to the desk
//! ([`DraftView::on_desk`]), which applies it to its own draft, and all its
//! panes copy it again ([`DraftView::pull`]). So two panes on one event
//! can't fork it, and no bot is asked twice. Opening an event again finds
//! its desk ([`open_desk`]). The last pane to leave lets go of the desk,
//! which stops its bots.
use super::*;

/// A part of Limited: what a page of the old window shows, or a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The Draft Lobby: a new event, and those to go on with.
    Lobby,
    /// The set's events, saved in its `drafts/`.
    Events,
    /// The pack to pick from, the deck area under it.
    Table,
    /// The deck builder: also while picking, with the cards picked so far.
    Deck,
    Results,
    Replay,
    PickOrder,
    Analytics,
    /// The set's games.
    Games,
}

impl Part {
    /// The page that shows it.
    fn page(self) -> Page {
        match self {
            Part::Lobby => Page::Lobby,
            Part::Events => Page::History,
            Part::Table | Part::Deck => Page::Table,
            Part::Results => Page::Results,
            Part::Replay => Page::Replay,
            Part::PickOrder => Page::Rank,
            Part::Analytics => Page::Analytics,
            Part::Games => Page::Game,
        }
    }
}

/// What a view in a pane has besides a window's.
pub(super) struct Pane {
    /// The part it was opened as.
    part: Part,
    /// Names its card images: another pane draws the same cards at another
    /// size.
    id: EntityId,
    /// The pane's size, once laid out.
    room: Option<Size<Pixels>>,
    desk: Option<Desk>,
}

/// The event's owner, followed.
struct Desk {
    view: Entity<DraftView>,
    /// Its error when last looked at: a new one is this pane's too.
    told: Option<String>,
    _follow: [Subscription; 2],
}

/// The desks of the events open in panes.
#[derive(Default)]
struct Desks(Vec<WeakEntity<DraftView>>);
impl Global for Desks {}

/// The desk of the event `id` of the set at `root`, if a pane has it open.
fn desk_of(root: &Path, id: &str, cx: &mut App) -> Option<Entity<DraftView>> {
    let desks = &mut cx.default_global::<Desks>().0;
    desks.retain(|desk| desk.upgrade().is_some());
    let desks: Vec<_> = desks.iter().filter_map(WeakEntity::upgrade).collect();
    desks.into_iter().find(|desk| {
        let v = desk.read(cx);
        v.root == root && v.current.as_ref().is_some_and(|d| d.id == id)
    })
}

/// A desk for `d`, just started (or `resuming`), its bots at work.
fn new_desk(root: &Path, d: Draft, resuming: bool, script: Option<bots::Script>, cx: &mut App) -> Entity<DraftView> {
    let desk = cx.new(|cx| {
        let mut v = DraftView::bare(root.to_path_buf(), cx);
        v.script = script;
        v.activate(d, resuming);
        v.drive(cx);
        v
    });
    cx.default_global::<Desks>().0.push(desk.downgrade());
    desk
}

/// The desk of the saved event `id`: the one panes have open, else a new
/// one. An event changed outside the app since is read again.
fn open_desk(root: &Path, id: &str, cx: &mut App) -> Result<Entity<DraftView>> {
    let d = store::read(root, id).map_err(|_| anyhow::anyhow!("That draft is gone."))?;
    let Some(desk) = desk_of(root, id, cx) else { return Ok(new_desk(root, d, true, None, cx)) };
    if desk.read(cx).current.as_ref() != Some(&d) {
        desk.update(cx, |v, cx| {
            v.activate(d, true);
            v.drive(cx);
            cx.notify();
        });
    }
    Ok(desk)
}

/// Changes the saved event `id` of the set at `root`, on its desk when a
/// pane has it open, so that one's next change doesn't find another draft in
/// its place. One closed has its bots stopped.
pub(super) fn change_event(
    root: &Path,
    id: &str,
    cx: &mut App,
    edit: impl FnOnce(&mut Draft) -> Result<()>,
) -> Result<()> {
    if let Some(desk) = desk_of(root, id, cx) {
        return desk.update(cx, |v, cx| {
            v.change_unstepped(cx, edit)?;
            if v.current.as_ref().is_some_and(|d| d.closed) {
                v.pause_bots();
            }
            cx.notify();
            Ok(())
        });
    }
    let mut record = store::read(root, id)?;
    edit(&mut record)?;
    store::save(root, &record)
}

/// Opening parts in panes: the workspace's, once Limited is one.
impl DraftView {
    /// `part` of the set at `root` for a pane; with `event`, of that saved
    /// event, which every pane on it shares. The table, the deck, the
    /// results and the replay need one. The set's games are no part here:
    /// they have tabs of their own (`workspace/games.rs`), one table per
    /// game; a pane leads there with [`DraftEvent::Games`].
    pub(crate) fn open_part(part: Part, root: &Path, event: Option<&str>, cx: &mut App) -> Result<Entity<Self>> {
        ensure!(part != Part::Games, "A set's games have tabs of their own.");
        let root = card::platform::canonical_or_same(root);
        let of_event = matches!(part, Part::Table | Part::Deck | Part::Results | Part::Replay);
        ensure!(of_event == event.is_some(), "Only an event's own pages open with one.");
        let desk = event.map(|id| open_desk(&root, id, cx)).transpose()?;
        Ok(cx.new(|cx| {
            // Those of an event have no use for the set's others.
            let mut v = if of_event { Self::bare(root, cx) } else { Self::new(root, cx) };
            v.pane = Some(Pane { part, id: cx.entity_id(), room: None, desk: None });
            v.navigate(part.page());
            if let Some(desk) = desk {
                v.follow_desk(desk, cx);
            }
            v
        }))
    }
}

impl DraftView {
    /// The part the page shows; none for Play Mode's start and Constructed.
    pub(super) fn shown_part(&self) -> Option<Part> {
        let set = self.limited().is_some();
        Some(match (self.page, &self.current) {
            (Page::Start | Page::Decks, _) => return None,
            (Page::Table, Some(d)) if d.complete() || self.deck_only() => Part::Deck,
            (Page::Table, Some(_)) => Part::Table,
            (Page::Results, Some(_)) => Part::Results,
            (Page::Replay, Some(_)) => Part::Replay,
            (Page::Lobby, _) => Part::Lobby,
            (Page::Rank, _) if set => Part::PickOrder,
            (Page::Analytics, _) if set => Part::Analytics,
            (Page::Game, _) => Part::Games,
            _ => Part::Events,
        })
    }

    /// `part`'s page. Games ([`GameView`]) and the pick order
    /// ([`Self::pick_order_page`]) fill the room themselves.
    pub(super) fn part(&self, part: Part, window: &mut Window, cx: &mut Context<Self>) -> Div {
        match (part, &self.current) {
            (Part::Table, Some(d)) => self.table(d, window, cx),
            (Part::Deck, Some(d)) => self.deck(d, window, cx),
            // The other seats' cards are nobody's to see before.
            (Part::Results | Part::Replay, Some(d)) if !d.revealed => {
                pages::stack().child(pages::note("Reveal the table in the deck builder to see this.", cx))
            }
            (Part::Results, Some(d)) => self.results(d, cx),
            (Part::Replay, Some(d)) => self.replay(d, window, cx),
            (Part::Lobby, _) => self.lobby_page(window, cx),
            (Part::Analytics, _) => self.analytics(cx),
            (Part::PickOrder | Part::Games, _) => div(),
            (Part::Events | Part::Table | Part::Deck | Part::Results | Part::Replay, _) => self.home_page(window, cx),
        }
    }

    /// The event a pane shows: a lobby's too, once it became one.
    pub(crate) fn shown_event(&self) -> Option<&Draft> {
        self.current.as_ref()
    }

    pub(super) fn in_pane(&self) -> bool {
        self.pane.is_some()
    }

    /// Whether this is a pane of the deck alone: no pack to pick from.
    pub(super) fn deck_only(&self) -> bool {
        self.pane.as_ref().is_some_and(|pane| pane.part == Part::Deck)
    }

    /// Whether the event's page shows the deck area, not hidden with D.
    pub(super) fn deck_shown(&self) -> bool {
        self.current.as_ref().is_some_and(|d| d.complete() || self.deck_only() || !self.collapsed)
    }

    /// The room the view is laid out in: its pane's, or the window's when
    /// it fills one.
    pub(super) fn room(&self, window: &Window) -> Size<Pixels> {
        self.pane.as_ref().and_then(|pane| pane.room).unwrap_or_else(|| window.viewport_size())
    }

    /// Whether the view knows its room: a pane does once laid out, and
    /// draws nothing before, rather than a page as wide as the window.
    pub(super) fn has_room(&self) -> bool {
        self.pane.as_ref().is_none_or(|pane| pane.room.is_some())
    }

    /// Measures the pane as it is laid out; nothing in Play Mode's window.
    pub(super) fn measured(&self, cx: &Context<Self>) -> Option<Canvas<()>> {
        let room = self.pane.as_ref()?.room;
        let this = cx.weak_entity();
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            if room == Some(bounds.size) {
                return;
            }
            let this = this.clone();
            window.defer(cx, move |_, cx| {
                this.update(cx, |v, cx| {
                    if let Some(pane) = &mut v.pane {
                        pane.room = Some(bounds.size);
                        cx.notify();
                    }
                })
                .ok();
            });
        };
        Some(canvas(measure, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }

    /// What names a card image of this view's: `name`, a pane's its own.
    pub(super) fn image_slot(&self, name: String) -> String {
        match &self.pane {
            Some(pane) => format!("{name}@{}", pane.id),
            None => name,
        }
    }

    fn desk(&self) -> Option<&Entity<DraftView>> {
        Some(&self.pane.as_ref()?.desk.as_ref()?.view)
    }

    /// Does `act` where the event is: on its desk, or here when the event
    /// is this view's own.
    pub(super) fn on_desk<R>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &mut Context<Self>) -> R,
    ) -> R {
        let Some(desk) = self.desk().cloned() else { return act(self, cx) };
        let out = desk.update(cx, |v, cx| {
            cx.notify();
            act(v, cx)
        });
        self.pull(cx);
        out
    }

    /// Shows `desk`'s event from now on.
    fn follow_desk(&mut self, desk: Entity<DraftView>, cx: &mut Context<Self>) {
        let follow = [
            cx.observe(&desk, |v, _, cx| {
                v.pull(cx);
                cx.notify();
            }),
            // Its files are this pane's owner's to commit.
            cx.subscribe(&desk, |_, _, event: &DraftEvent, cx| {
                if let DraftEvent::Changed(file) = event {
                    cx.emit(DraftEvent::Changed(file.clone()));
                }
            }),
        ];
        if let Some(pane) = &mut self.pane {
            pane.desk = Some(Desk { view: desk, told: None, _follow: follow });
        }
        self.pull(cx);
    }

    /// Copies the desk's event, letting go of what it no longer has.
    fn pull(&mut self, cx: &mut Context<Self>) {
        let Some(desk) = self.desk().cloned() else { return };
        let v = desk.read(cx);
        let old = std::mem::replace(&mut self.current, v.current.clone());
        self.set = v.set.clone();
        self.legacy = v.legacy.clone();
        self.frozen = v.frozen.mirror();
        self.edited = v.edited.clone();
        (self.busy, self.paused) = (v.busy, v.paused);
        let error = v.error.clone();
        if let Some(desk) = self.pane.as_mut().and_then(|pane| pane.desk.as_mut())
            && desk.told != error
        {
            desk.told = error.clone();
            self.error = error;
        }
        let (Some(old), Some(now)) = (old, &self.current) else { return };
        if old.arranged() != now.arranged() {
            self.selecting.clear();
        }
        if (&old.working.main, old.working.basics) != (&now.working.main, now.working.basics) {
            self.hand.clear();
        }
        // Another pack: from its top, nothing selected in it.
        if old.pool(0).len() != now.pool(0).len() {
            self.focus = None;
            if !self.deck_only() {
                self.scroll.set_offset(point(px(0.), px(0.)));
            }
        }
    }

    /// A pane that leaves its event for another page lets go of it.
    pub(super) fn leave_desk(&mut self) {
        if let Some(pane) = &mut self.pane {
            pane.desk = None;
        }
    }

    /// Shows the event `desk` has, in this pane.
    fn take_up(&mut self, desk: Entity<DraftView>, cx: &mut Context<Self>) {
        (self.collapsed, self.seat, self.compare, self.pos) = (false, 0, 1, 0);
        let revealed = desk.read(cx).current.as_ref().is_some_and(|d| d.revealed);
        self.navigate(if revealed { Page::Results } else { Page::Table });
        self.follow_desk(desk, cx);
    }

    /// Opens the saved event `id`, its bots at work unless they cost.
    pub(super) fn open_saved(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        if self.in_pane() {
            let desk = open_desk(&self.root, id, cx)?;
            self.take_up(desk, cx);
            return Ok(());
        }
        let d = store::read(&self.root, id).map_err(|_| anyhow::anyhow!("That draft is gone."))?;
        self.activate(d, true);
        self.drive(cx);
        Ok(())
    }

    /// Opens `d`, just started and saved.
    pub(super) fn open_started(&mut self, d: Draft, cx: &mut Context<Self>) {
        if self.in_pane() {
            let desk = new_desk(&self.root, d, false, self.script.clone(), cx);
            self.take_up(desk, cx);
            self.changed(cx);
        } else {
            self.activate(d, false);
            self.changed(cx);
            self.drive(cx);
        }
    }

    /// Changes the saved event `id`, which this view hasn't open
    /// ([`change_event`]).
    pub(super) fn change_saved(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Draft) -> Result<()>,
    ) -> Result<()> {
        change_event(&self.root, id, cx, edit)?;
        cx.emit(DraftEvent::Changed(format!("drafts/{id}.json")));
        Ok(())
    }

    /// Files changed, as [`Self::files_changed`] is told: a pane's event is
    /// its desk's to look at. Whether that was all.
    pub(super) fn desk_files_changed(
        &mut self,
        paths: &std::collections::HashSet<PathBuf>,
        set: &Option<card::SetMeta>,
        cards_changed: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let there = self.desk().is_some();
        if there {
            self.on_desk(cx, |v, cx| v.files_changed(paths, set.clone(), cards_changed, cx));
            cx.notify();
        }
        there
    }
}

#[cfg(test)]
#[path = "pane_tests.rs"]
pub(super) mod tests;
