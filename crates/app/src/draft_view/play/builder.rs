//! The deck area under the picks: the main deck and the sideboard, each a
//! row of columns of overlapping cards (each card's title bar shows, the
//! last card whole), sorted by mana cost or color or arranged by dragging;
//! added basics are stacks, added from the main deck's land icons. Where each card sits is the
//! draft's layout (`card::draft::layout`); the deck is still
//! `working.main`.
use super::{menu::Target, *};
use crate::deck_sections::{self, At, Look, Sections};
use card::draft::layout::{self, Layout, Slot, Sort};
use gpui_kit::component::menu::ContextMenuExt;
use std::borrow::Cow;

fn status(n: usize) -> String {
    match n.cmp(&40) {
        std::cmp::Ordering::Less => format!("{} to reach 40", 40 - n),
        std::cmp::Ordering::Equal => "Ready at 40".into(),
        std::cmp::Ordering::Greater => format!("{} {} to reach 40", n - 40, if n == 41 { "cut" } else { "cuts" }),
    }
}

/// A card or an added basic's stack being dragged: `owner` is the draft's ID.
pub(super) type Drag = deck_sections::Drag<Slot, bool>;

impl DraftView {
    /// An added basic as a card: a drafted copy of it if the deal has one,
    /// else a plain one.
    pub(super) fn basic_card<'a>(&'a self, d: &'a Draft, index: usize) -> Cow<'a, card::Card> {
        let name = deck::BASICS[index];
        if let Some((stem, _)) = d.deal.cards.iter().find(|(_, c)| c.name == name && card::stats::is_basic_land(c)) {
            return Cow::Borrowed(self.legacy.card(&d.deal, stem));
        }
        Cow::Owned(card::Card {
            name: self.basics(d)[index].clone(),
            type_line: Some(format!("Basic Land — {name}")),
            rules_text: Some(format!("{{T}}: Add {{{}}}.", "WUBRG".as_bytes()[index] as char)),
            ..Default::default()
        })
    }
    fn slot_card<'a>(&'a self, d: &'a Draft, slot: Slot) -> Cow<'a, card::Card> {
        match slot {
            Slot::Card(id) => Cow::Borrowed(self.shown(d, id)),
            Slot::Basic(i) => self.basic_card(d, i),
        }
    }
    /// Drop `drag` in the main deck (or the sideboard), in column `column`
    /// before card `index`.
    pub(super) fn drop_card(
        &mut self,
        drag: &Drag,
        main: bool,
        column: usize,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if !self.current.as_ref().is_some_and(|d| d.id == drag.owner) {
            return Ok(());
        }
        self.hand.clear();
        self.change(cx, |d| match drag.slot {
            Slot::Basic(i) => d.drop_basic(i, drag.from, main, Some((column, index))),
            Slot::Card(_) => d.place(drag.slot, main, column, index),
        })
    }
    pub(super) fn sort_area(&mut self, main: bool, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            d.sort_area(main, sort);
            Ok(())
        })
    }
    /// One width for both areas' columns, so that the widest fits.
    fn column_width(&self, layout: &Layout, window: &Window, cx: &App) -> f32 {
        let z = crate::zoom::get(cx);
        let count = |main: bool| deck_sections::columns_shown(&layout.area(main).columns);
        let n = count(true).max(count(false)).max(6);
        ((self.available(window, cx) - 26. * z - 4.) / n as f32 - 8. * z).floor().clamp(76., 165.)
    }
    /// A section: its title, count and sort buttons, its columns.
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
        let cards: usize = area.columns.iter().flatten().map(|&s| self.count(d, main, s)).sum();
        let title = format!("{} · {cards}", if main { "Main deck" } else { "Sideboard" });
        let choices = [Sort::Cost, Sort::Color].map(|sort| (sort.label(), sort));
        let header = deck_sections::header::<Self>(title, main, area.sort, &choices, cx);
        let body = deck_sections::columns(self, &area.columns, area.sort, main, width, window, cx);
        let lands = main.then(|| deck_sections::land_icons(self, main, width, window, cx));
        deck_sections::section(main, header, lands, body.into_any_element(), cx)
    }
    /// How many cards a slot stands for: an added basic's stack is all of them.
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
            let image = crate::card_image::view(
                &card,
                self.card_set(d),
                self.card_root(d),
                px(width),
                format!("hand-{}-{i}", d.id),
                window,
                cx,
            );
            let tile = div().id(("hand-card", i)).relative().child(image);
            cards = cards.child(match id {
                Some(id) => {
                    let tile = tile
                        .when(self.edit(d, id).is_some(), |el| el.child(edited_mark(width)))
                        .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hovered(id, *over, cx)));
                    self.with_menu(tile, Target::Card(id), cx)
                }
                None => tile.into_any_element(),
            });
        }
        panel(cx)
            .child(row().child(heading(format!("Opening hand · {}", self.hand.len()))).child(button(
                cx,
                "clear-hand",
                "Close",
                false,
                |v, _| {
                    v.hand.clear();
                    Ok(())
                },
            )))
            .child(cards)
    }
    fn summary(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let b = &d.working;
        let added = b.basics.iter().sum::<usize>();
        let n = b.main.len() + added;
        let bodies = b.main.iter().filter(|&&id| card::stats::is_creature(d.deal.card(id))).count();
        let mut controls = row()
            .child(
                button(cx, "suggest", "Suggest lands", false, |v, cx| {
                    v.hand.clear();
                    v.change(cx, |d| {
                        d.working.basics = deck::suggest(d, &d.working.main);
                        Ok(())
                    })
                })
                .test_support(),
            )
            .child(
                button(cx, "hand", "Draw seven", false, |v, _| {
                    if let Some(d) = &v.current {
                        v.hand = opening(d);
                    }
                    Ok(())
                })
                .test_support(),
            );
        if d.complete() {
            if b.main.is_empty() && b.basics == [0; 5] {
                controls = controls.child(button(cx, "suggest-build", "Suggest deck", false, |v, cx| {
                    let d = v.current.as_ref().unwrap();
                    let suggested = deck::local_build(d, 0);
                    v.edit_deck(cx, |b| {
                        b.main = suggested.main;
                        b.basics = suggested.basics;
                    })
                }));
            }
            if d.latest(0).is_some() {
                controls =
                    controls.child(button(cx, "play-deck", "Play this deck →", false, |v, cx| v.play_deck(cx)));
            }
            controls = controls.child(button(cx, "save-build", "Save build", true, |v, cx| v.finish(cx)));
            // A Sealed or Arena event has no table to reveal: no opponents.
            if d.has_opponents() {
                controls = controls.child(button(cx, "reveal", "Reveal table →", false, |v, cx| {
                    v.change(cx, |d| {
                        d.revealed = true;
                        Ok(())
                    })?;
                    v.navigate(Page::Results);
                    Ok(())
                }));
            }
        }
        let mut summary = panel(cx)
            .child(
                row()
                    .child(heading(format!("{n} cards · {}", status(n))))
                    .child(note(format!("{bodies} creatures · {added} added basics"), cx)),
            )
            .child(controls);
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
    pub(super) fn builder(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let layout = d.layout.repaired(d);
        let width = self.column_width(&layout, window, cx);
        let mut area = stack().gap_3().child(self.summary(d, cx));
        if !self.hand.is_empty() {
            area = area.child(self.hand_view(d, window, cx));
        }
        area.child(note(
            "Drag cards to rearrange them, to an empty column or between the deck and sideboard · Double-click \
             moves a card across · Double-click or drag a land icon to add a land · Right-click for more",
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

    const LOOK: Look =
        Look { title_size: 16., ghost_scale: 0.7, ghost_at_grab: true, empty_width: 170., custom_note: true };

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

    fn stack_count(&self, main: bool, slot: &Slot) -> usize {
        self.current.as_ref().map_or(0, |d| self.count(d, main, *slot))
    }

    fn heading(&self, sort: Sort, first: &Slot) -> Option<String> {
        layout::heading(self.current.as_ref()?, sort, *first)
    }

    fn strip(&self, width: f32, _: &App) -> f32 {
        (width * 0.17).max(21.)
    }

    fn image(&self, main: bool, slot: &Slot, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = &self.current else { return div().into_any_element() };
        let key = match *slot {
            Slot::Card(id) => id,
            Slot::Basic(i) => usize::MAX - i - if main { 0 } else { 5 },
        };
        crate::card_image::view(
            &self.slot_card(d, *slot),
            self.card_set(d),
            self.card_root(d),
            px(width),
            format!("draft-deck-{}-{key}", d.id),
            window,
            cx,
        )
    }

    /// The edited mark, and an added basic's count.
    fn marks(&self, main: bool, slot: &Slot, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(d) = &self.current else { return Vec::new() };
        let c = theme::colors(cx);
        let mut marks = Vec::new();
        if matches!(*slot, Slot::Card(id) if self.edit(d, id).is_some()) {
            marks.push(edited_mark(width).into_any_element());
        }
        let count = self.count(d, main, *slot);
        if count > 1 {
            let strip = self.strip(width, cx);
            let badge = div()
                .absolute()
                .top(px(strip * 0.18))
                .right(px(width * 0.2))
                .px_1()
                .rounded(pt(4.))
                .bg(c.editor_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(c.text)
                .child(format!("× {count}"));
            marks.push(badge.into_any_element());
        }
        marks
    }

    fn ghost_card(&self, slot: &Slot) -> Option<(card::Card, card::SetMeta, PathBuf)> {
        let d = self.current.as_ref()?;
        Some((self.slot_card(d, *slot).into_owned(), self.card_set(d).clone(), self.card_root(d).to_owned()))
    }

    /// Dropped on a section itself: at the bottom of its last column with
    /// cards.
    fn drop_drag(&mut self, drag: &Drag, main: bool, at: At, _: &Window, cx: &mut Context<Self>) -> Result<()> {
        let (column, index) = match at {
            At::Column(column, index) => (column, index),
            At::Section => {
                let fallback = self
                    .current
                    .as_ref()
                    .and_then(|d| d.layout.repaired(d).area(main).columns.iter().rposition(|col| !col.is_empty()));
                (fallback.unwrap_or(0), usize::MAX)
            }
            At::Free { .. } => return Ok(()),
        };
        self.drop_card(drag, main, column, index, cx)
    }

    /// A card moves across, to the main deck or the sideboard.
    fn double_clicked(&mut self, main: bool, slot: &Slot, cx: &mut Context<Self>) -> Result<()> {
        match *slot {
            Slot::Card(id) => self.move_card(id, !main, cx),
            Slot::Basic(_) => Ok(()),
        }
    }

    fn hovered(&mut self, _: bool, slot: &Slot, over: bool, cx: &mut Context<Self>) {
        if let Slot::Card(id) = *slot {
            DraftView::hovered(self, id, over, cx);
        }
    }

    fn with_menu(
        &self,
        tile: impl ContextMenuExt + IntoElement + 'static,
        main: bool,
        slot: &Slot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = match *slot {
            Slot::Card(id) => Target::Card(id),
            Slot::Basic(i) => Target::Basic(main, i),
        };
        DraftView::with_menu(self, tile, target, cx)
    }

    fn sort_section(&mut self, main: bool, sort: Sort, cx: &mut Context<Self>) -> Result<()> {
        self.sort_area(main, sort, cx)
    }

    fn basic(index: usize) -> Slot {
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

    fn button(
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        active: bool,
        action: impl Fn(&mut Self, &mut Context<Self>) -> Result<()> + 'static,
    ) -> Stateful<Div> {
        button(cx, id, label, active, action)
    }
}
