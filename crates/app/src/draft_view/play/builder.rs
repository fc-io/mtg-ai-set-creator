//! The deck area under the picks: the main deck and the sideboard, each a
//! row of columns of overlapping cards (each card's title bar shows, the
//! last card whole), sorted by mana cost or color or arranged by dragging;
//! basic lands are added from the main deck's land icons. Where each card sits is the
//! draft's layout (`card::draft::layout`); the deck is still
//! `working.main`.
use super::{menu::Target, *};
use crate::deck_sections::{self, At, Eyes, Look, OneCopy, Pointed, Sections, Selecting, Under, ghost, select, under};
use card::draft::layout::{self, Drawn, Layout, Slot, Sort, Spot};
use card::steps::Shift;
use gpui_kit::component::menu::ContextMenuExt;
use std::borrow::Cow;

fn status(n: usize) -> String {
    match n.cmp(&40) {
        std::cmp::Ordering::Less => format!("{} to reach 40", 40 - n),
        std::cmp::Ordering::Equal => "Ready at 40".into(),
        std::cmp::Ordering::Greater => format!("{} {} to reach 40", n - 40, if n == 41 { "cut" } else { "cuts" }),
    }
}

/// Why a deck of `n` cards with no saved build can't be played yet.
pub(in crate::draft_view) fn unsaved(n: usize) -> String {
    match 40usize.saturating_sub(n) {
        0 => "To play this deck, click Save build first.".into(),
        1 => "To play this deck, add 1 more card (40 in all, basic lands counted), then click Save build.".into(),
        more => {
            format!("To play this deck, add {more} more cards (40 in all, basic lands counted), then click Save build.")
        }
    }
}

/// How many cards the main deck or the sideboard has.
fn cards_in(d: &Draft, main: bool) -> usize {
    let picked = if main { d.working.main.len() } else { d.pool(0).len() - d.working.main.len() };
    picked + d.working.basics_in(main).iter().sum::<usize>()
}

/// A card or an added basic being dragged: `owner` is the draft's ID.
pub(super) type Drag = deck_sections::Drag<Slot, bool>;

impl DraftView {
    /// An added basic as a card: the set's own, a dealt one if there is
    /// ([`card::draft::Deal::basic`]), else a plain one.
    pub(super) fn basic_card<'a>(&'a self, d: &'a Draft, index: usize) -> Cow<'a, card::Card> {
        let name = deck::BASICS[index];
        match d.deal.basic(index) {
            Some((stem, _)) if d.deal.cards.contains_key(stem) => {
                return Cow::Borrowed(self.legacy.card(&d.deal, stem));
            }
            Some((_, own)) => return Cow::Borrowed(own),
            None => {}
        }
        Cow::Owned(card::Card {
            name: self.basics(d)[index].clone(),
            type_line: Some(format!("Basic Land — {name}")),
            rules_text: Some(format!("{{T}}: Add {{{}}}.", "WUBRG".as_bytes()[index] as char)),
            ..Default::default()
        })
    }
    pub(super) fn slot_card<'a>(&'a self, d: &'a Draft, slot: Slot) -> Cow<'a, card::Card> {
        match slot {
            Slot::Card(id) => Cow::Borrowed(self.shown(d, id)),
            Slot::Basic(i) => self.basic_card(d, i),
        }
    }
    /// Drop `drag` in the main deck (or the sideboard) at `at`: the card, or
    /// all those selected with it.
    pub(super) fn drop_card(&mut self, drag: &Drag, main: bool, at: Spot, cx: &mut Context<Self>) -> Result<()> {
        if !self.current.as_ref().is_some_and(|d| d.id == drag.owner) {
            return Ok(());
        }
        let shift = match at {
            Spot::Cell(cell) => cell.before(),
            Spot::Flat(..) => return self.put_down(drag, main, at, cx),
        };
        let shift = Shift { part: usize::from(!main), columns: shift.0 as i32, rows: shift.1 as i32 };
        // The view stays with the cards that lie there, now and when it is
        // undone.
        let making = |v: &mut Self, shift, cx: &mut Context<Self>| {
            v.on_desk(cx, |v, _| v.steps.entry(drag.owner.clone()).or_default().making(shift));
        };
        making(self, Some(shift), cx);
        let result = self.put_down(drag, main, at, cx);
        making(self, None, cx);
        if result.is_ok() {
            self.eyes.landed(main, shift.columns, shift.rows);
        }
        result
    }
    fn put_down(&mut self, drag: &Drag, main: bool, at: Spot, cx: &mut Context<Self>) -> Result<()> {
        let group = drag.group();
        if let (Slot::Basic(i), true) = (drag.slot, group.is_empty()) {
            // A land icon: one more.
            self.hand.clear();
            return self.change(cx, |d| d.drop_basic(i, None, main, Some(at), None));
        }
        let was_selected = group.first().is_some_and(|(part, slot, nth)| self.selecting.has(*part, slot, *nth));
        self.move_group(&group, main, Some(at), cx)?;
        if group.len() == 1 && !was_selected {
            self.selecting.clear();
        }
        Ok(())
    }
    /// Moves `group` to the main deck or the sideboard, together: to a
    /// place in a column, or where the area puts them. They stay selected.
    pub(in crate::draft_view) fn move_group(
        &mut self,
        group: &[OneCopy<bool, Slot>],
        main: bool,
        at: Option<Spot>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.hand.clear();
        let mut now = Vec::new();
        let drawn = self.drawn.get();
        self.change(cx, |d| {
            now = d.move_copies(group, main, at, drawn)?;
            Ok(())
        })?;
        self.selecting.set(now);
        Ok(())
    }
    /// Delete: added basics go, and the main deck's cards go to the
    /// sideboard, as the pool's cards stay in the pool.
    pub(in crate::draft_view) fn remove_group(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let group = select::group(self);
        self.hand.clear();
        self.change(cx, |d| d.remove_copies(&group))
    }
    /// `⌘C`: the selected cards as a deck list.
    pub(in crate::draft_view) fn copy_group(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.current else { return };
        let mut lists: [Vec<(String, usize)>; 2] = Default::default();
        for (main, slot, _) in select::group(self) {
            let name = match slot {
                Slot::Card(id) => self.shown(d, id).full_name(),
                Slot::Basic(i) => deck::BASICS[i].to_owned(),
            };
            let list = &mut lists[usize::from(!main)];
            match list.iter_mut().find(|(other, _)| *other == name) {
                Some((_, n)) => *n += 1,
                None => list.push((name, 1)),
            }
        }
        let [main, side] = lists.map(|list| list.iter().map(|(name, n)| format!("{n} {name}\n")).collect::<String>());
        let text = match (main.is_empty(), side.is_empty()) {
            (true, true) => return,
            (false, true) => format!("Deck\n{main}"),
            (true, false) => format!("Sideboard\n{side}"),
            (false, false) => format!("Deck\n{main}\nSideboard\n{side}"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
    pub(super) fn sort_area(&mut self, main: bool, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        // A section sorted has the same cards: they stay selected.
        let selecting = std::mem::take(&mut self.selecting);
        let result = self.change(cx, |d| {
            d.sort_area(main, sort);
            Ok(())
        });
        self.selecting = selecting;
        result
    }
    /// The room inside a section, its panel's padding and border left out.
    fn section_room(&self, window: &Window, cx: &App) -> f32 {
        self.available(window, cx) - 26. * crate::zoom::get(cx) - 4.
    }
    /// One width for both areas' columns, so that the widest fits.
    fn column_width(&self, layout: &Layout, window: &Window, cx: &App) -> f32 {
        let z = crate::zoom::get(cx);
        let area = |main| layout.area(main);
        let count = |main| deck_sections::columns_needed(&area(main).columns, area(main).rows.as_ref());
        let n = count(true).max(count(false)).max(6);
        (self.section_room(window, cx) / n as f32 - 8. * z).floor().clamp(76., 165.)
    }
    /// The same, but as wide as they were after a drop.
    fn card_width(&self, layout: &Layout, window: &Window, cx: &App) -> f32 {
        let room = (self.section_room(window, cx), crate::zoom::get(cx));
        self.eyes.card_width(room, || self.column_width(layout, window, cx))
    }
    /// A section: its top row, its columns.
    fn area(
        &self,
        d: &Draft,
        layout: &Layout,
        main: bool,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let area = layout.area(main);
        let cards = cards_in(d, main);
        let header = deck_sections::Header {
            title: Sections::title(self, main),
            short_title: format!("{} · {cards}", if main { "Main" } else { "Sideboard" }),
            part: main,
            sort: area.sort,
            choices: &[Sort::Cost, Sort::Color],
            spread: None,
            room: self.section_room(window, cx),
            lands: main.then_some(width),
            quick: None,
        };
        let header = deck_sections::header(self, header, window, cx);
        let room = (self.section_room(window, cx), width);
        let z = crate::zoom::get(cx);
        let columns = deck_sections::fitting(room.0, width, z);
        self.drawn.set(Some(Drawn { columns, points: (room.0 / z) as u32, card: None }));
        let body = deck_sections::columns(self, &area.columns, area.rows.as_ref(), area.sort, main, room, window, cx);
        deck_sections::section(self, main, header, body, cx)
    }
    /// How many copies of a slot an area holds.
    pub(super) fn count(&self, d: &Draft, main: bool, slot: Slot) -> usize {
        match slot {
            Slot::Card(_) => 1,
            Slot::Basic(i) => d.working.basics_in(main)[i],
        }
    }
    fn hand_view(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        let width = ((self.available(window, cx) - 26. * z - 4.) / 7. - 8. * z).floor().clamp(78., 200.);
        let mut cards = row().items_start();
        for (i, &draw) in self.hand.iter().enumerate() {
            let (card, id) = match draw {
                Draw::Pick(id) => (Cow::Borrowed(self.shown(d, id)), Some(id)),
                Draw::Basic(index) => (self.basic_card(d, index), None),
            };
            let image = crate::card_image::play::view(
                &card,
                self.card_set(d),
                self.card_root(d),
                px(width),
                self.image_slot(format!("hand-{}-{i}", d.id)),
                window,
                cx,
            );
            let tile = div().id(("hand-card", i)).relative().child(image);
            cards = cards.child(match id {
                Some(id) => {
                    let tile = tile
                        .when(self.edit(d, id).is_some(), |el| el.child(edited_mark(width)))
                        .child(under::loose(self, Slot::Card(id), i));
                    self.with_menu(tile, Target::Card(id), cx)
                }
                None => tile.into_any_element(),
            });
        }
        panel(cx)
            .child(
                row().child(heading(format!("Opening hand · {}", self.hand.len()))).child(
                    button(cx, "clear-hand", "Close", false, |v, _| {
                        v.hand.clear();
                        Ok(())
                    })
                    .test_support(),
                ),
            )
            .child(cards)
    }
    pub(in crate::draft_view) fn draw_seven(&mut self) {
        if let Some(d) = &self.current {
            self.hand = opening(d);
        }
    }
    /// A deck from your pool, by fixed rules.
    pub(in crate::draft_view) fn suggest_deck(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let Some(d) = &self.current else { return Ok(()) };
        let suggested = deck::local_build(d, 0);
        self.edit_deck(cx, |b| {
            b.main = suggested.main;
            b.basics = suggested.basics;
        })
    }
    /// Shows every seat's picks and decks, for good.
    pub(in crate::draft_view) fn reveal(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            d.revealed = true;
            Ok(())
        })?;
        self.go_view(event_tab::EventView::Results, cx);
        Ok(())
    }
    /// The deck once the picks are done: its count, what to do with it.
    fn summary(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let b = &d.working;
        let added = b.basics.iter().sum::<usize>();
        let n = b.main.len() + added;
        let bodies = b.main.iter().filter(|&&id| card::stats::is_creature(d.deal.card(id))).count();
        // An event's tab has the others in its Commands sidebar, while it
        // shows.
        let aside = self.commands_shown(cx);
        let mut controls = row();
        if !aside {
            controls = controls.child(
                button(cx, "hand", "Draw seven", false, |v, _| {
                    v.draw_seven();
                    Ok(())
                })
                .test_support(),
            );
        }
        if !aside && b.main.is_empty() && b.basics == [0; 5] {
            controls = controls.child(button(cx, "suggest-build", "Suggest deck", false, |v, cx| v.suggest_deck(cx)));
        }
        if d.latest(0).is_some() {
            controls = controls.child(button(cx, "play-deck", "Play this deck →", false, |v, cx| v.play_deck(cx)));
        } else {
            controls =
                controls.child(unavailable("play-deck-blocked", "Play this deck →", unsaved(n), cx).test_support());
        }
        controls = controls.child(button(cx, "save-build", "Save build", true, |v, cx| v.finish(cx)).test_support());
        // A Sealed or Arena event has no table to reveal: no opponents.
        if d.has_opponents() && !aside {
            controls =
                controls.child(button(cx, "reveal", "Reveal table →", false, |v, cx| v.reveal(cx)).test_support());
        }
        let count = row()
            .debug_selector(|| "deck-count".into())
            .child(heading(format!("{n} cards · {}", status(n))))
            .child(note(format!("{bodies} creatures · {added} added basics"), cx));
        let mut summary = panel(cx).child(count).child(controls);
        if d.latest(0).is_none() {
            summary = summary.child(note(unsaved(n), cx));
        }
        if n > 40 {
            summary = summary.child(note("Suggested cuts · optional, based on a 23-spell / 17-land deck", cx));
            for (i, cut) in deck::cuts(d, b).into_iter().enumerate() {
                let (name, why) = match cut {
                    deck::Cut::Pick(id, why) => (self.name(d, id), why),
                    deck::Cut::Basic(index) => (
                        self.basics(d)[index].clone(),
                        "More than 17 lands and above the suggested count for this source.",
                    ),
                };
                summary = summary.child(
                    row()
                        .child(button(cx, ("cut", i), format!("Cut {name}"), false, move |v, cx| match cut {
                            deck::Cut::Pick(id, _) => v.move_card(id, false, cx),
                            deck::Cut::Basic(index) => {
                                v.edit_deck(cx, |b| b.basics[index] = b.basics[index].saturating_sub(1))
                            }
                        }))
                        .child(note(why, cx)),
                );
            }
        }
        summary
    }
    /// The section that fills the window, while the deck area shows.
    pub(in crate::draft_view) fn filling(&self) -> Option<bool> {
        self.eyes.expanded().filter(|_| self.page == Page::Table && self.deck_shown())
    }
    /// The view with only that section, `main` or the sideboard.
    pub(in crate::draft_view) fn filled(&self, main: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = &self.current else { return div().into_any_element() };
        let c = theme::colors(cx);
        let layout = d.layout.shown(d);
        let width = self.card_width(&layout, window, cx);
        let section = self.area(d, &layout, main, width, window, cx);
        let mut lines = stack().flex_none().px_4().text_size(theme::TEXT_UI_SM_SIZE);
        if let Some(error) = &self.error {
            lines = lines.child(div().text_color(c.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            lines = lines.child(div().text_color(c.text_accent).child(self.notice.clone()));
        }
        let name = (self.set.name.clone(), d.deal.format.label().to_owned());
        deck_sections::expand::page(self, name, None, Some(lines.into_any_element()), section, cx).into_any_element()
    }
    pub(super) fn builder(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let layout = d.layout.shown(d);
        let width = self.card_width(&layout, window, cx);
        // While cards are still picked, neither the count to 40 nor a sample
        // hand says anything.
        let summary = d.complete().then(|| self.summary(d, cx));
        let mut area = stack().gap_3().children(summary);
        if !self.hand.is_empty() {
            area = area.child(self.hand_view(d, window, cx));
        }
        area.child(note(
            format!(
                "{} · Drag them to rearrange them, to an empty column or between the deck and sideboard · \
                 Double-click moves a card across · Double-click or drag a land icon to add a land · Right-click for \
                 more",
                deck_sections::select::hint()
            ),
            cx,
        ))
        .child(self.area(d, &layout, true, width, window, cx))
        .child(self.area(d, &layout, false, width, window, cx))
    }
}

impl Sections for DraftView {
    type Slot = Slot;
    /// The main deck (`true`) or the sideboard.
    type Part = bool;

    const LOOK: Look = Look { title_size: 16., ghost_scale: 0.7, ghost_below: true };
    const PARTS: &'static [bool] = &[true, false];

    fn part_id(main: bool) -> &'static str {
        if main { "main" } else { "side" }
    }

    fn slot_key(slot: &Slot) -> String {
        match slot {
            Slot::Card(id) => id.to_string(),
            Slot::Basic(i) => format!("~basic/{i}"),
        }
    }

    fn owner(&self) -> Option<String> {
        self.current.as_ref().map(|d| d.id.clone())
    }

    fn held(&self, main: bool, slot: &Slot) -> usize {
        self.current.as_ref().map_or(0, |d| self.count(d, main, *slot))
    }

    fn copies_shown(&self, main: bool) -> Vec<OneCopy<bool, Slot>> {
        self.current.as_ref().map(|d| d.copies_shown(main)).unwrap_or_default()
    }

    fn selecting(&self) -> &Selecting<bool, Slot> {
        &self.selecting
    }

    fn selecting_mut(&mut self) -> &mut Selecting<bool, Slot> {
        &mut self.selecting
    }

    fn scrolled(&self) -> &ScrollHandle {
        &self.scroll
    }

    fn title(&self, main: bool) -> String {
        let cards = self.current.as_ref().map_or(0, |d| cards_in(d, main));
        format!("{} · {cards}", if main { "Main deck" } else { "Sideboard" })
    }

    fn heading(&self, sort: Sort, first: &Slot) -> Option<String> {
        layout::heading(self.current.as_ref()?, sort, *first)
    }

    fn name_line(&self, width: f32, _: f32) -> f32 {
        (width * 0.17).max(21.)
    }

    fn eyes(&self) -> &Eyes<bool> {
        &self.eyes
    }

    fn eyes_mut(&mut self) -> &mut Eyes<bool> {
        &mut self.eyes
    }

    fn keys(&self) -> &FocusHandle {
        &self.keys
    }

    fn image(
        &self,
        main: bool,
        slot: &Slot,
        (width, _): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(d) = &self.current else { return div().into_any_element() };
        let key = match *slot {
            Slot::Card(id) => id,
            Slot::Basic(i) => usize::MAX - i - if main { 0 } else { 5 },
        };
        crate::card_image::play::view(
            &self.slot_card(d, *slot),
            self.card_set(d),
            self.card_root(d),
            px(width),
            self.image_slot(format!("draft-deck-{}-{key}", d.id)),
            window,
            cx,
        )
    }

    /// The edited mark.
    fn marks(&self, _: bool, slot: &Slot, (width, _): (f32, f32), _: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(d) = &self.current else { return Vec::new() };
        let edited = matches!(*slot, Slot::Card(id) if self.edit(d, id).is_some());
        edited.then(|| edited_mark(width).into_any_element()).into_iter().collect()
    }

    fn ghost_card(&self, slot: &Slot) -> Option<ghost::Look> {
        let d = self.current.as_ref()?;
        Some((self.slot_card(d, *slot).into_owned(), self.card_set(d).clone(), self.card_root(d).to_owned()))
    }

    /// Dropped on a section itself: at the bottom of its last column with
    /// cards.
    fn drop_drag(&mut self, drag: &Drag, main: bool, at: &At, _: &Window, cx: &mut Context<Self>) -> Result<()> {
        let at = match at {
            At::Cell(cell) => Spot::Cell(*cell),
            At::Section | At::Slots(_) => {
                let fallback = self
                    .current
                    .as_ref()
                    .and_then(|d| d.layout.shown(d).area(main).columns.iter().rposition(|col| !col.is_empty()));
                Spot::Flat(fallback.unwrap_or(0), usize::MAX)
            }
            At::Free(_) => return Ok(()),
        };
        self.drop_card(drag, main, at, cx)
    }

    /// A card, or an added basic, moves across, to the main deck or the
    /// sideboard.
    fn double_clicked(&mut self, main: bool, slot: &Slot, nth: usize, cx: &mut Context<Self>) -> Result<()> {
        match *slot {
            Slot::Card(id) => self.move_card(id, !main, cx),
            Slot::Basic(i) => {
                let drawn = self.drawn.get();
                self.change(cx, |d| d.drop_basic(i, Some((main, nth)), !main, None, drawn))
            }
        }
    }

    /// The pool's cards are as many as were drafted.
    fn counted(&self, slot: &Slot) -> bool {
        matches!(slot, Slot::Basic(_))
    }

    fn step(&mut self, main: bool, slot: &Slot, nth: usize, more: bool, cx: &mut Context<Self>) -> Result<()> {
        let Slot::Basic(i) = *slot else { return Ok(()) };
        self.hand.clear();
        let mut selecting = std::mem::take(&mut self.selecting);
        selecting.stepped(main, slot, nth, more);
        let result = self.change(cx, |d| {
            if more {
                d.add_basic(main, i, nth);
            } else {
                d.remove_basic(main, i, nth);
            }
            Ok(())
        });
        self.selecting = selecting;
        result
    }

    fn pointed(&self) -> &Pointed<bool, Slot> {
        &self.pointed
    }

    fn pointed_mut(&mut self) -> &mut Pointed<bool, Slot> {
        &mut self.pointed
    }

    fn pointed_at(&mut self, under: &Under<bool, Slot>) {
        if let Slot::Card(id) = under.slot {
            self.hover = Some(id);
        }
    }

    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        main: bool,
        slot: &Slot,
        nth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = match *slot {
            Slot::Card(id) => Target::Card(id),
            Slot::Basic(i) => Target::Basic(main, i, nth),
        };
        DraftView::with_area_menu(self, tile, target, (main, *slot, nth), cx)
    }

    /// Added basics only: the pool's cards are as many as were drafted.
    fn duplicate(&mut self, copies: &[OneCopy<bool, Slot>], cx: &mut Context<Self>) -> Result<()> {
        let mut now = Vec::new();
        self.change(cx, |d| {
            now = d.duplicate_basics(copies)?;
            Ok(())
        })?;
        self.hand.clear();
        self.selecting.set(now);
        Ok(())
    }

    fn sort_section(&mut self, main: bool, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.sort_area(main, sort, cx)
    }

    fn split_column(&mut self, main: bool, column: usize, cx: &mut Context<Self>) -> Result<()> {
        let drawn = self.drawn.get();
        self.change(cx, |d| d.split_piles(main, column, drawn))
    }

    fn land(&self, index: usize) -> Slot {
        Slot::Basic(index)
    }

    fn added_basics(&self) -> ([String; 5], [usize; 5]) {
        self.current.as_ref().map(|d| (self.basics(d), d.working.basics)).unwrap_or_default()
    }

    fn add_basics(&mut self, index: usize, delta: i32, cx: &mut Context<Self>) -> Result<()> {
        self.edit_deck(cx, |b| b.add_basics(true, index, delta))
    }

    fn fail(&mut self, err: anyhow::Error) {
        self.error = Some(format!("{err:#}"));
    }

    fn suggest_lands(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.hand.clear();
        let drawn = self.drawn.get();
        self.change(cx, |d| {
            d.adding(drawn, |d| d.working.basics = deck::suggest(d, &d.working.main));
            Ok(())
        })
    }

    fn acting(&mut self) {
        self.notice.clear();
    }
}
