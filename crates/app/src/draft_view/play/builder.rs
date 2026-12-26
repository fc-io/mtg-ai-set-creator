//! The deck area under the picks: the main deck and the sideboard, each a
//! row of columns of overlapping cards (each card's title bar shows, the
//! last card whole), sorted by mana cost or color or arranged by dragging;
//! added basics are stacks in the main deck. Where each card sits is the
//! draft's layout (`card::draft::layout`); the deck is still
//! `working.main`.
use super::{menu::Target, *};
use card::draft::layout::{self, Layout, Slot, Sort};
use std::borrow::Cow;

fn status(n: usize) -> String {
    match n.cmp(&40) {
        std::cmp::Ordering::Less => format!("{} to reach 40", 40 - n),
        std::cmp::Ordering::Equal => "Ready at 40".into(),
        std::cmp::Ordering::Greater => format!("{} {} to reach 40", n - 40, if n == 41 { "cut" } else { "cuts" }),
    }
}

/// A card or an added basic's stack being dragged in draft `draft`.
#[derive(Clone)]
pub(super) struct Drag {
    pub(super) draft: String,
    pub(super) slot: Slot,
}

/// What follows the pointer while dragging: the card itself, a little
/// smaller and below the pointer's right, so the line or column it would
/// land in stays in sight. `offset` is where the card was grabbed.
struct Ghost {
    card: Option<(card::Card, card::SetMeta, PathBuf)>,
    width: f32,
    offset: Point<Pixels>,
}
impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((card, set, root)) = &self.card else { return div() };
        let image = crate::card_image::view(card, set, root, px(self.width * 0.7), "draft-drag", window, cx);
        div()
            .pl(self.offset.x + px(14.))
            .pt(self.offset.y + px(14.))
            .child(div().opacity(0.85).shadow_lg().child(image))
    }
}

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
        if !self.current.as_ref().is_some_and(|d| d.id == drag.draft) {
            return Ok(());
        }
        self.hand.clear();
        self.change(cx, |d| d.place(drag.slot, main, column, index))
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
        let count = |main: bool| {
            let columns = &layout.area(main).columns;
            columns.len() + usize::from(columns.last().is_none_or(|col| !col.is_empty()))
        };
        let n = count(true).max(count(false)).max(6);
        ((self.available(window, cx) - 26. * z - 4.) / n as f32 - 8. * z).floor().clamp(76., 165.)
    }
    fn tile(
        &self,
        d: &Draft,
        slot: Slot,
        (main, column, index, last): (bool, usize, usize, bool),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme::colors(cx);
        let (key, count) = match slot {
            Slot::Card(id) => (id, 1),
            Slot::Basic(i) => (usize::MAX - i, d.working.basics[i]),
        };
        let image = crate::card_image::view(
            &self.slot_card(d, slot),
            self.card_set(d),
            self.card_root(d),
            px(width),
            format!("draft-deck-{}-{key}", d.id),
            window,
            cx,
        );
        let strip = (width * 0.17).max(21.);
        let name = match slot {
            Slot::Card(id) => id.to_string(),
            Slot::Basic(i) => format!("~basic/{i}"),
        };
        let group = SharedString::from(format!("deck-tile-{}-{name}", if main { "main" } else { "side" }));
        let this = cx.entity().downgrade();
        let drag = Drag { draft: d.id.clone(), slot };
        let tile = div()
            .id(group.clone())
            .test_support()
            .group(group.clone())
            .relative()
            .w(px(width))
            .flex_none()
            .overflow_hidden()
            .rounded(px(width * 0.05))
            .cursor_pointer()
            .when(!last, |el| el.h(px(strip)))
            .child(image)
            .when(matches!(slot, Slot::Card(id) if self.edit(d, id).is_some()), |el| el.child(edited_mark(width)))
            .when(count > 1, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(strip * 0.18))
                        .right(px(width * 0.2))
                        .px_1()
                        .rounded(pt(4.))
                        .bg(c.editor_background)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(c.text)
                        .child(format!("× {count}")),
                )
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(3.))
                    // GPUI styles a group's drag-over only on an element
                    // with a hitbox of its own; a no-op hover gives it one.
                    .group_hover(group.clone(), |s| s)
                    .group_drag_over::<Drag>(group, |s| s.bg(c.text_accent)),
            )
            .on_drag(drag, move |drag, offset, _, cx| {
                let card = this.upgrade().and_then(|v| {
                    let v = v.read(cx);
                    let d = v.current.as_ref()?;
                    let card = v.slot_card(d, drag.slot).into_owned();
                    Some((card, v.card_set(d).clone(), v.card_root(d).to_owned()))
                });
                cx.new(|_| Ghost { card, width, offset })
            })
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(e) = v.drop_card(drag, main, column, index, cx) {
                    v.error = Some(format!("{e:#}"));
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                if e.click_count() == 2
                    && let Slot::Card(id) = slot
                    && let Err(e) = v.move_card(id, !main, cx)
                {
                    v.error = Some(format!("{e:#}"));
                }
                cx.notify();
            }));
        let tile = match slot {
            Slot::Card(id) => tile.on_hover(cx.listener(move |v, over: &bool, _, cx| v.hovered(id, *over, cx))),
            Slot::Basic(_) => tile,
        };
        let target = match slot {
            Slot::Card(id) => Target::Card(id),
            Slot::Basic(i) => Target::Basic(i),
        };
        self.with_menu(tile, target, cx)
    }
    /// The space under a column's last card, and an empty column: drop
    /// targets that light up while a card is over them.
    fn drop_zone(
        &self,
        id: impl Into<ElementId>,
        (main, column, index): (bool, usize, usize),
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        div()
            .id(id)
            .flex_1()
            .min_h(px(height))
            .rounded(pt(5.))
            .border_1()
            .border_color(transparent_black())
            .drag_over::<Drag>(move |s, drag: &Drag, _, _| {
                if !main && matches!(drag.slot, Slot::Basic(_)) {
                    s
                } else {
                    s.bg(c.ghost_element_hover).border_color(c.text_accent)
                }
            })
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if let Err(e) = v.drop_card(drag, main, column, index, cx) {
                    v.error = Some(format!("{e:#}"));
                }
                cx.notify();
            }))
    }
    fn area(
        &self,
        d: &Draft,
        layout: &Layout,
        main: bool,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let area = layout.area(main);
        let c = theme::colors(cx);
        let cards: usize = area.columns.iter().flatten().map(|&s| self.count(d, s)).sum();
        let mut header = row()
            .child(heading(format!("{} · {cards}", if main { "Main deck" } else { "Sideboard" })))
            .child(note("Sort", cx));
        for (i, sort) in [Sort::Cost, Sort::Color].into_iter().enumerate() {
            header = header.child(
                button(
                    cx,
                    (if main { "sort-main" } else { "sort-side" }, i),
                    sort.label(),
                    area.sort == sort,
                    move |v, cx| v.sort_area(main, sort, cx),
                )
                .test_support()
                .px_2(),
            );
        }
        if area.sort == Sort::Custom {
            // Arranged by dragging: a state, not a third choice.
            header = header.child(note("Custom order", cx).italic().ml_2());
        }
        let strip = (width * 0.17).max(21.);
        let full = f32::from(crate::card_image::height_for(px(width)));
        let mut columns = div().flex().flex_row().flex_wrap().gap(px(8. * crate::zoom::get(cx))).items_stretch();
        let n = area.columns.len();
        let trailing = area.columns.last().is_none_or(|col| !col.is_empty());
        for (ci, col) in area.columns.iter().enumerate() {
            let count: usize = col.iter().map(|&s| self.count(d, s)).sum();
            let label = match col.first().and_then(|&s| layout::heading(d, area.sort, s)) {
                Some(name) => format!("{name}  ·  {count}"),
                None if col.is_empty() => "Empty".into(),
                None => count.to_string(),
            };
            let mut column = div().flex().flex_col().flex_none().w(px(width)).child(note(label, cx).mb_1());
            for (index, &slot) in col.iter().enumerate() {
                column = column.child(self.tile(d, slot, (main, ci, index, index + 1 == col.len()), width, window, cx));
            }
            let zone =
                self.drop_zone((if main { "main-end" } else { "side-end" }, ci), (main, ci, col.len()), strip * 2., cx);
            column = column.child(
                if col.is_empty() { zone.min_h(px(full)).border_color(c.border_variant) } else { zone }.test_support(),
            );
            columns = columns.child(column);
        }
        if trailing {
            let zone = self
                .drop_zone(if main { "main-new" } else { "side-new" }, (main, n, 0), full, cx)
                .border_color(c.border_variant)
                .flex()
                .items_center()
                .justify_center()
                .child(note(if n == 0 { "Drop cards here" } else { "New column" }, cx).text_center().px_1())
                .test_support();
            // An empty area's only column is wide enough for its words.
            let wide = if n == 0 { width.max(170.) } else { width };
            columns = columns.child(
                div().flex().flex_col().flex_none().w(px(wide)).child(note("", cx).mb_1().min_h(pt(14.))).child(zone),
            );
        }
        let fallback = area.columns.iter().rposition(|col| !col.is_empty()).unwrap_or(0);
        panel(cx).id(if main { "main-area" } else { "side-area" }).child(header).child(columns).on_drop(cx.listener(
            move |v, drag: &Drag, _, cx| {
                if let Err(e) = v.drop_card(drag, main, fallback, usize::MAX, cx) {
                    v.error = Some(format!("{e:#}"));
                }
                cx.notify();
            },
        ))
    }
    /// How many cards a slot stands for: an added basic's stack is all of them.
    pub(super) fn count(&self, d: &Draft, slot: Slot) -> usize {
        match slot {
            Slot::Card(_) => 1,
            Slot::Basic(i) => d.working.basics[i],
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
        let mut lands = row().child(note("Basic lands", cx));
        for (i, basic) in self.basics(d).iter().enumerate() {
            lands = lands.child(
                row()
                    .gap_1()
                    .child(
                        button(cx, ("basic-minus-main", i), "−", false, move |v, cx| {
                            v.edit_deck(cx, |b| b.basics[i] = b.basics[i].saturating_sub(1))
                        })
                        .test_support(),
                    )
                    .child(format!("{} {basic}", b.basics[i]))
                    .child(
                        button(cx, ("basic-plus-main", i), "+", false, move |v, cx| {
                            v.edit_deck(cx, |b| b.basics[i] += 1)
                        })
                        .test_support(),
                    ),
            );
        }
        let mut summary = panel(cx)
            .child(
                row()
                    .child(heading(format!("{n} cards · {}", status(n))))
                    .child(note(format!("{bodies} creatures · {added} added basics"), cx)),
            )
            .child(controls)
            .child(lands);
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
             moves a card across · Right-click for more",
            cx,
        ))
        .child(self.area(d, &layout, true, width, window, cx))
        .child(self.area(d, &layout, false, width, window, cx))
    }
}
