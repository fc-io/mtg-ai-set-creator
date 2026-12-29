//! An event's tab in Limited's workspace: the row over its page with its
//! four views, and the Commands sidebar beside it ([`super::commands`]).
//! The views are pages of one [`DraftView`] on the event's desk
//! ([`super::pane`]), so a card picked in one is in the others.
//!
//! - **Draft**: the table while cards are picked; then your pool, as a
//!   Sealed event has from the start.
//! - **Deck**: the deck builder, also while picking.
//! - **Results** and **Replay**: once the table is revealed. An event you
//!   play alone has no table to reveal, so nothing to hide either.
use super::pages::note;
use super::*;
use crate::card_tab::{fit, sidebar, toolbar};
use crate::workspace::resize;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventView {
    Draft,
    Deck,
    Results,
    Replay,
}

impl EventView {
    const ALL: [(EventView, &'static str, &'static str); 4] = [
        (EventView::Draft, "event-draft", "Draft"),
        (EventView::Deck, "event-deck", "Deck"),
        (EventView::Results, "event-results", "Results"),
        (EventView::Replay, "event-replay", "Replay"),
    ];

    /// The one an event opens at: where you are in it.
    pub(super) fn of(d: &Draft) -> EventView {
        match (d.revealed, d.complete()) {
            (true, _) => EventView::Results,
            (false, true) => EventView::Deck,
            (false, false) => EventView::Draft,
        }
    }

    pub(super) fn part(self) -> Part {
        match self {
            EventView::Draft => Part::Table,
            EventView::Deck => Part::Deck,
            EventView::Results => Part::Results,
            EventView::Replay => Part::Replay,
        }
    }

    /// Why `d` has nothing to show in it yet.
    pub(super) fn off(self, d: &Draft) -> Option<&'static str> {
        let alone = !d.has_opponents();
        match self {
            EventView::Draft | EventView::Deck => None,
            EventView::Replay if d.deal.format == Format::Sealed => Some("A Sealed pool has no picks to replay"),
            _ if d.revealed => None,
            EventView::Results if alone => d.latest(0).is_none().then_some("Save a build to see it here"),
            EventView::Replay if alone => (!d.complete()).then_some("Make every pick first"),
            _ => Some("Reveal the table to see this"),
        }
    }
}

impl DraftView {
    /// Whether this is an event's tab, not a set's page or Play Mode's
    /// own window.
    pub(super) fn event_tab(&self) -> bool {
        self.desk().is_some()
    }

    /// The view an event's tab shows.
    pub(crate) fn event_view(&self) -> Option<EventView> {
        if !self.event_tab() {
            return None;
        }
        Some(match self.page {
            Page::Table if self.deck_only() => EventView::Deck,
            Page::Table => EventView::Draft,
            Page::Results => EventView::Results,
            Page::Replay => EventView::Replay,
            _ => return None,
        })
    }

    /// Whether the Draft view shows the pool: there is no pack any more.
    pub(super) fn shows_pool(&self) -> bool {
        self.event_view() == Some(EventView::Draft) && self.current.as_ref().is_some_and(Draft::complete)
    }

    /// Goes to `view`, if the event has something in it.
    pub(crate) fn go_view(&mut self, view: EventView, cx: &mut Context<Self>) {
        let there = self.current.as_ref().is_some_and(|d| view.off(d).is_none());
        if !there || self.event_view().is_none_or(|now| now == view) {
            return;
        }
        self.show_part(view.part());
        // What stopped the bots still has.
        self.error = self.desk().and_then(|desk| desk.read(cx).error.clone());
        cx.notify();
    }

    /// The deck builder: an event tab's Deck view, or the window's page.
    pub(super) fn go_deck(&mut self, cx: &mut Context<Self>) {
        if self.event_tab() {
            self.go_view(EventView::Deck, cx);
        } else {
            self.navigate(Page::Table);
        }
    }

    // ---- The Commands sidebar ----

    /// Whether it fits beside the page.
    fn commands_fit(&self, cx: &App) -> bool {
        let width = self.pane.as_ref().and_then(|pane| pane.room).map_or(px(0.), |room| room.width);
        fit::sidebar_fits(width, resize::sidebar_width(cx))
    }

    /// Whether it shows: open, as every tab's is or isn't, and with room,
    /// or asked for in this narrow pane.
    pub(crate) fn commands_shown(&self, cx: &App) -> bool {
        let forced = self.pane.as_ref().is_some_and(|pane| pane.commands_forced);
        self.event_view().is_some()
            && self.eyes.expanded().is_none()
            && sidebar::is_open(cx)
            && (forced || self.commands_fit(cx))
    }

    /// `⌘⇧K` and the row's button: as a card tab's
    /// ([`crate::card_tab::CardTab::toggle_sidebar`]).
    pub(crate) fn toggle_commands(&mut self, cx: &mut Context<Self>) {
        let (fits, open) = (self.commands_fit(cx), sidebar::is_open(cx));
        let Some(pane) = &mut self.pane else { return };
        pane.commands_forced = !fits && !(open && pane.commands_forced);
        if fits || !open {
            sidebar::toggle(cx);
        }
        cx.notify();
    }

    // ---- The row of views ----

    pub(super) fn view_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let (d, now) = (self.current.as_ref()?, self.event_view()?);
        let fit = fit::ToolbarFit::for_width(self.room(window).width, false);
        let views = EventView::ALL.map(|(view, id, label)| (view, id, label, view.off(d)));
        let views = if fit == fit::ToolbarFit::Tiny {
            self.view_menu(now, views, cx)
        } else {
            let segments = views.map(|(view, id, label, off)| {
                toolbar::segment(id, view == now, off.is_none(), cx)
                    .map(|el| match off {
                        Some(why) => el.tooltip(move |window, cx| Tooltip::new(why).build(window, cx)),
                        None => el.on_click(cx.listener(move |v, _, _, cx| v.go_view(view, cx))),
                    })
                    .child(label)
                    .test_support()
            });
            toolbar::segments(cx).children(segments).into_any_element()
        };
        let toggle = toolbar::sidebar_toggle("Commands", self.commands_shown(cx), fit, cx)
            .on_click(cx.listener(|v, _, window, cx| {
                v.toggle_commands(cx);
                // Other tabs show theirs or not too.
                window.refresh();
            }))
            .test_support();
        Some(toolbar::bar(cx).child(views).child(div().flex_1()).child(toggle))
    }

    /// The views as a menu, "Draft ▾", in a pane too narrow for the row.
    fn view_menu(
        &self,
        now: EventView,
        views: [(EventView, &'static str, &'static str, Option<&'static str>); 4],
        cx: &Context<Self>,
    ) -> AnyElement {
        let current = views.iter().find(|(view, ..)| *view == now).map_or("", |(_, _, label, _)| *label);
        let this = cx.entity().downgrade();
        Button::new("view-menu")
            .ghost()
            .xsmall()
            .label(current)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                views.iter().fold(menu, |menu, &(view, _, label, off)| {
                    let this = this.clone();
                    let item: PopupMenuItem = crate::dropdown::choice(label, view == now).disabled(off.is_some());
                    menu.item(item.on_click(move |_, _, cx| {
                        this.update(cx, |v, cx| v.go_view(view, cx)).ok();
                    }))
                })
            })
            .into_any_element()
    }

    // ---- Your pool ----

    /// The Draft view once there is no pack: every card you have.
    pub(super) fn pool_page(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let pool = d.pool(0);
        let order = match d.deal.format {
            Format::Sealed => "Booster by booster, as you opened them",
            _ => "In the order you picked them",
        };
        pages::stack()
            .gap_3()
            .child(
                pages::row()
                    .child(pages::heading(format!("Your pool   ·   {}", ui::count(pool.len(), "card", "cards"))))
                    .child(self.controls(d, cx)),
            )
            .children(self.frozen_note(d).map(|why| note(why.to_owned(), cx)))
            .child(note(format!("{order} · Right-click a card for more · Build with them in Deck"), cx))
            .child(self.grid(d, &pool, None, window, cx))
    }

    // ---- Your saved builds ----

    /// Your saved builds, in their order.
    fn own_builds<'a>(&self, d: &'a Draft) -> Vec<&'a Build> {
        d.builds.iter().filter(|build| build.seat == 0).collect()
    }

    /// The saved build the deck is now, by its number from 1: the one last
    /// opened, when two are the same.
    pub(super) fn as_saved(&self, d: &Draft) -> Option<usize> {
        let builds = self.own_builds(d);
        let is = |ix: &usize| builds.get(*ix).is_some_and(|build| same_deck(build, &d.working));
        self.version.filter(is).or_else(|| (0..builds.len()).rev().find(is)).map(|ix| ix + 1)
    }

    /// Opens your saved build `n` in the Deck view. Changes to the deck
    /// that no build has are asked about first ([`Self::build_question`]).
    pub(crate) fn open_build(&mut self, n: usize, cx: &mut Context<Self>) {
        self.go_view(EventView::Deck, cx);
        let Some(d) = &self.current else { return };
        let builds = self.own_builds(d);
        let Some(build) = n.checked_sub(1).and_then(|ix| builds.get(ix)) else { return };
        let empty = d.working.main.is_empty() && d.working.basics == [0; 5] && d.working.side_basics == [0; 5];
        let kept = empty || builds.iter().any(|build| same_deck(build, &d.working));
        if same_deck(build, &d.working) {
            (self.version, self.wants_build) = (Some(n - 1), None);
        } else if kept {
            self.load_build(n, cx);
        } else {
            self.wants_build = Some(n);
        }
        cx.notify();
    }

    fn load_build(&mut self, n: usize, cx: &mut Context<Self>) {
        self.wants_build = None;
        let build = self.current.as_ref().and_then(|d| self.own_builds(d).get(n - 1).map(|build| (*build).clone()));
        let Some(build) = build else { return };
        match self.edit_build(build, cx) {
            Ok(()) => self.version = Some(n - 1),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// The deck is `build` from now on; undo takes it back.
    pub(super) fn edit_build(&mut self, mut build: Build, cx: &mut Context<Self>) -> Result<()> {
        build.assessment.clear();
        build.strategy_review.clear();
        self.change(cx, |d| {
            d.working = build;
            Ok(())
        })
    }

    /// Asks before a saved build takes the place of a deck that isn't saved.
    pub(super) fn build_question(&self, cx: &Context<Self>) -> Option<Div> {
        let n = self.wants_build?;
        let text = format!("Your deck has changes that aren't saved as a build. Opening Build {n} replaces them.");
        let open = pages::button(cx, "open-build", format!("Open Build {n}"), true, move |v, cx| {
            v.load_build(n, cx);
            Ok(())
        });
        let keep = pages::button(cx, "keep-deck", "Keep My Deck", false, |v, _| {
            v.wants_build = None;
            Ok(())
        });
        let buttons = pages::row().child(open.test_support()).child(keep.test_support());
        Some(pages::panel(cx).child(text).child(buttons))
    }
}

/// Whether two builds have the same cards in the main deck and the same
/// added basics.
fn same_deck(a: &Build, b: &Build) -> bool {
    let sorted = |build: &Build| {
        let mut main = build.main.clone();
        main.sort_unstable();
        main
    };
    (a.basics, a.side_basics) == (b.basics, b.side_basics) && sorted(a) == sorted(b)
}
