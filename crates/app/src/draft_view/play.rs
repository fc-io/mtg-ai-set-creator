//! The builder doesn't disappear when a new pack comes around.
use super::{pages::*, *};
use gpui_kit::prelude::FluentBuilder as _;
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy)]
pub(super) enum Draw {
    Pick(Id),
    Basic(usize),
}
#[derive(Clone)]
struct Drag {
    draft: String,
    id: Id,
    name: String,
}
impl Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        panel(cx).child(self.name.clone())
    }
}
fn cost(card: &card::Card) -> u32 {
    card::mana::mana_value(card.mana_cost.as_deref().unwrap_or(""))
}
fn opening(d: &Draft) -> Vec<Draw> {
    let mut hand = d.working.main.iter().copied().map(Draw::Pick).collect::<Vec<_>>();
    for (i, &n) in d.working.basics.iter().enumerate() {
        hand.extend(std::iter::repeat_n(Draw::Basic(i), n));
    }
    let rng = RandomState::new();
    for i in 0..7.min(hand.len()) {
        let j = i + rng.hash_one(i) as usize % (hand.len() - i);
        hand.swap(i, j);
    }
    hand.truncate(7);
    hand
}

/// Match card_render: localize keyword lines before expanding English
/// reminders, on the whole card before splitting it into faces.
pub(super) fn inspector_text(card: &card::Card, set: &card::SetMeta) -> Vec<(String, String)> {
    let shown = card::lang::shown::with_shown_rules(card, set);
    let shown = card::keywords::with_reminders(&shown, &set.keywords);
    shown
        .face_cards()
        .iter()
        .map(|face| {
            let cost = face.mana_cost.as_deref().unwrap_or_default();
            (format!("{cost}  {}", set.locale.type_line(face)), set.locale.rules(face).to_owned())
        })
        .collect()
}
pub(super) fn stats(d: &Draft, b: &Build) -> String {
    let mut curve = [0; 7];
    let mut creatures = 0;
    let mut colors = String::new();
    for &id in &b.main {
        let card = d.deal.card(id);
        if card::stats::is_creature(card) {
            creatures += 1;
        }
        if !card::stats::is_land(card) {
            curve[cost(card).min(6) as usize] += 1;
        }
        for c in card::mana::colors(card.mana_cost.as_deref().unwrap_or("")) {
            if !colors.contains(c.letter()) {
                colors.push(c.letter());
            }
        }
    }
    let n = b.main.len() + b.basics.iter().sum::<usize>();
    let colors = if colors.is_empty() { "Colorless".to_owned() } else { colors };
    format!(
        "{n} {}   ·   {creatures} {}   ·   {colors}   ·   Curve 0–6+   {}",
        if n == 1 { "card" } else { "cards" },
        if creatures == 1 { "creature" } else { "creatures" },
        curve.map(|x| x.to_string()).join(" / ")
    )
}
impl DraftView {
    pub(super) fn basics(&self) -> [String; 5] {
        let names = crate::card_names::locale(&self.set);
        deck::BASICS.map(|name| names.dict.type_line(name))
    }
    pub(super) fn rail(&self, window: &Window) -> Option<f32> {
        let width = f32::from(window.viewport_size().width);
        (matches!(self.page, Page::Table | Page::Replay) && width >= 930.).then(|| (width * 0.26).clamp(282., 400.))
    }
    fn preview_hover(&mut self, id: Id, over: bool, cx: &mut Context<Self>) {
        if over || self.hover == Some(id) {
            self.hover = over.then_some(id);
            if self.focus.is_none() {
                cx.notify();
            }
        }
    }
    pub(super) fn inspector(&self, d: &Draft, id: Id, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.shown(d, id);
        let side = usize::from(self.back && c.sides() > 1);
        let image = crate::card_image::view_side(
            c,
            &self.set,
            &self.root,
            px(self.rail(window).map_or(198., |w| (w - 42. * crate::zoom::get(cx) - 2.).max(100.))),
            side,
            format!("draft-inspect-{}-{id}-{side}", d.id),
            window,
            cx,
        );
        let mut actions = row();
        if self.focus.is_none() {
            return panel(cx)
                .child(image)
                .child(heading(self.name(d, id)))
                .child(note("Click the card to inspect it.", cx));
        }
        actions = actions.child(button(cx, "close-card", "Close", false, |v, _| {
            v.focus = None;
            v.back = false;
            Ok(())
        }));
        if c.sides() > 1 {
            actions = actions.child(button(cx, "flip", "Turn over", false, |v, _| {
                v.back = !v.back;
                Ok(())
            }));
        }
        let stem = d.deal.copies[id].clone();
        actions = actions.child(button(cx, "edit-card", "Edit card", false, move |v, cx| {
            let path = card::card_ids::card_path(&v.root, &stem)
                .ok_or_else(|| anyhow::anyhow!("Card no longer in this set."))?;
            cx.emit(DraftEvent::Open(path));
            Ok(())
        }));
        if self.page == Page::Table && d.pool(0).contains(&id) {
            let main = d.working.main.contains(&id);
            actions = actions.child(button(
                cx,
                "move-focus",
                if main { "Move to sideboard" } else { "Add to deck" },
                true,
                move |v, cx| v.move_card(id, !main, cx),
            ));
        }
        if self.page == Page::Table && d.turn(0).is_some_and(|p| p.offered.contains(&id)) {
            actions = actions
                .child(button(cx, "into-main", "Pick → Main", true, move |v, cx| v.choose(id, true, cx)))
                .child(button(cx, "into-side", "Pick → Sideboard", false, move |v, cx| v.choose(id, false, cx)));
            if d.deal.format == Format::Booster {
                actions = actions.child(button(cx, "watch", "Watch", d.watched.contains(&id), move |v, cx| {
                    v.change(cx, |d| {
                        if d.watched.contains(&id) {
                            d.watched.retain(|i| *i != id)
                        } else {
                            d.watched.push(id);
                        }
                        Ok(())
                    })
                }));
            }
        }
        if self.page == Page::Replay && d.deal.format == Format::Booster {
            actions = actions.child(button(cx, "follow", "Follow this copy", true, move |v, _| {
                v.follow(id);
                Ok(())
            }));
        }
        let mut info = stack().flex_1().child(heading(self.name(d, id))).child(actions);
        for (types, rules) in inspector_text(c, &self.set) {
            info = info.child(note(types, cx)).child(rules);
        }
        panel(cx).when(self.rail(window).is_none(), |el| el.flex_row()).child(image).child(info)
    }
    pub(super) fn grid(
        &self,
        d: &Draft,
        ids: &[Id],
        highlight: Option<Id>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = theme::colors(cx);
        let zoom = crate::zoom::get(cx);
        let available =
            f32::from(window.viewport_size().width) - self.rail(window).unwrap_or_default() - 32. * zoom - 2.;
        let arena = d.deal.format == Format::Arena;
        let cols = if arena {
            3
        } else {
            let limit = (available / 120.).floor().max(1.) as usize;
            ids.len().div_ceil(2).max(5).min(limit)
        };
        let cap = if arena { (f32::from(window.viewport_size().height) * 0.35).clamp(170., 340.) } else { 173. };
        let width = (available / cols as f32 - 12. * zoom - 3.).floor().clamp(85., cap);
        let mut grid = row().gap_1().when(arena, |g| g.justify_center());
        for (index, &id) in ids.iter().enumerate() {
            let card = self.shown(d, id);
            let selected = self.focus == Some(id) || highlight == Some(id);
            let image = crate::card_image::view(
                card,
                &self.set,
                &self.root,
                px(width),
                format!("draft-{}-{id}", d.id),
                window,
                cx,
            );
            let mut tile = div()
                .id(("pack-card", id))
                .flex()
                .flex_col()
                .p_1()
                .rounded(pt(6.))
                .cursor_pointer()
                .border_1()
                .border_color(if selected || d.watched.contains(&id) { c.text_accent } else { c.border_variant })
                .hover(|h| h.bg(c.ghost_element_hover).border_color(c.text_accent))
                .child(image)
                .on_hover(cx.listener(move |v, over: &bool, _, cx| v.preview_hover(id, *over, cx)))
                .on_click(cx.listener(move |v, _, window, cx| {
                    if v.rail(window).is_none() {
                        v.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    v.focus = Some(id);
                    v.back = false;
                    cx.notify();
                }));
            if arena && self.page == Page::Table {
                tile = tile.child(row().justify_center().child(note(format!("{}  ·  Inspect", index + 1), cx)));
            }
            if highlight == Some(id) {
                tile = tile.child(note("✓ Picked", cx));
            } else if d.watched.contains(&id) {
                tile = tile.child(note("★ Watching", cx));
            } else if let Some(rank) = d.guide.iter().position(|k| *k == d.deal.copies[id]) {
                tile = tile.child(note(format!("Guide #{}", rank + 1), cx));
            }
            grid = grid.child(tile);
        }
        grid
    }
    fn move_card(&mut self, id: Id, main: bool, cx: &mut Context<Self>) -> Result<()> {
        self.edit_deck(cx, |b| {
            b.main.retain(|&x| x != id);
            if main {
                b.main.push(id);
            }
        })
    }
    fn pile(&self, d: &Draft, main: bool, cx: &Context<Self>) -> Stateful<Div> {
        let mut ids = d.pool(0);
        ids.retain(|id| d.working.main.contains(id) == main);
        let total = ids.len();
        if !main && let Some(filter) = self.pool_filter {
            ids.retain(|&id| {
                let c = d.deal.card(id);
                let colors = card::mana::colors(c.mana_cost.as_deref().unwrap_or(""));
                match filter {
                    'L' => card::stats::is_land(c),
                    'C' => colors.is_empty() && !card::stats::is_land(c),
                    _ => colors.into_iter().any(|color| color.letter() == filter),
                }
            });
        }
        ids.sort_by_key(|&id| cost(d.deal.card(id)));
        let name = if main { "Main deck" } else { "Sideboard" };
        let mut list = panel(cx)
            .flex_1()
            .min_w(pt(180.))
            .gap_1()
            .id(name)
            .child(heading(if ids.len() == total {
                format!("{name} · {total}")
            } else {
                format!("{name} · {} of {total}", ids.len())
            }))
            .on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
                if v.current.as_ref().is_some_and(|d| d.id == drag.draft)
                    && let Err(e) = v.move_card(drag.id, main, cx)
                {
                    v.error = Some(e.to_string());
                }
                cx.notify();
            }));
        if !main && d.complete() {
            let filters = ["All", "W", "U", "B", "R", "G", "C", "Lands"];
            list = list.child(row().gap_1().children(filters.into_iter().enumerate().map(|(i, label)| {
                let filter = if i == 0 { None } else { label.chars().next() };
                button(cx, ("pool-filter", i), label, self.pool_filter == filter, move |v, _| {
                    v.pool_filter = filter;
                    Ok(())
                })
                .px_2()
            })));
        }
        for id in ids {
            let card = d.deal.card(id);
            let text = self.name(d, id);
            let drag = Drag { draft: d.id.clone(), id, name: text.clone() };
            list = list.child(
                row()
                    .gap_1()
                    .child(button(cx, ("move", id), if main { "→" } else { "←" }, false, move |v, cx| {
                        v.move_card(id, !main, cx)
                    }))
                    .child(
                        div()
                            .id(("in-pool", id))
                            .flex_1()
                            .cursor_pointer()
                            .hover(|el| el.text_color(theme::ThemeColors::one_dark().text_accent))
                            .child(format!("{}   {}", text, card.mana_cost.as_deref().unwrap_or("")))
                            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                            .on_hover(cx.listener(move |v, over: &bool, _, cx| v.preview_hover(id, *over, cx)))
                            .on_click(cx.listener(move |v, _, window, cx| {
                                v.focus = Some(id);
                                v.back = false;
                                if v.rail(window).is_none() {
                                    v.scroll.set_offset(point(px(0.), px(0.)));
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        list
    }
    pub(super) fn controls(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let mut controls = row();
        let needs_bots = !d.complete() || (1..SEATS).any(|s| d.latest(s).is_none());
        if self.paused && needs_bots {
            controls = controls.child(button(cx, "retry", "Resume / retry", true, |v, cx| {
                v.paused = false;
                v.error = None;
                v.drive(cx);
                Ok(())
            }));
            if !d.local {
                controls = controls.child(button(cx, "fallback", "Finish with local bots", false, |v, cx| {
                    v.change(cx, |d| {
                        d.local = true;
                        Ok(())
                    })?;
                    v.paused = false;
                    v.error = None;
                    v.drive(cx);
                    Ok(())
                }));
            }
        } else if needs_bots {
            controls = controls.child(button(cx, "pause", "Pause bots", false, |v, _| {
                v.job = None;
                v.epoch += 1;
                v.busy = false;
                v.paused = true;
                Ok(())
            }));
        }
        if self.busy {
            controls = controls
                .child(note(if d.complete() { "Building and reviewing decks…" } else { "Opponents picking…" }, cx));
        }
        controls.child(note(if d.local { "Local bots" } else { &d.model }, cx))
    }
    pub(super) fn table(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = stack().gap_3();
        let t = d.picks.len() / SEATS;
        let size = d.deal.size();
        let arena = d.deal.format == Format::Arena;
        if !d.complete() {
            let n = t / size;
            let progress = if arena {
                format!("Choose one   ·   Pick {} / {}", t + 1, d.deal.picks_per_seat())
            } else {
                format!(
                    "Pack {} / 3    ·    Pick {} / {}    ·    Pass {}",
                    n + 1,
                    t % size + 1,
                    size,
                    if n == 1 { "right →" } else { "← left" }
                )
            };
            page = page.child(row().child(heading(progress)).child(self.controls(d, cx)).child(button(
                cx,
                "collapse",
                if self.collapsed { "Show deck  ·  D" } else { "Hide deck  ·  D" },
                false,
                |v, _| {
                    v.collapsed = !v.collapsed;
                    Ok(())
                },
            )));
            page = page.child(row().children((0..SEATS).map(|s| {
                let label = if s == 0 { "You".to_string() } else { format!("Seat {}", s + 1) };
                note(format!("{label} {}", if d.turn(s).is_some() { "…" } else { "✓" }), cx)
            })));
        } else {
            page = page.child(
                row()
                    .child(heading(format!("Build your deck   ·   {} cards in pool", d.pool(0).len())))
                    .child(self.controls(d, cx)),
            );
        }
        if self.rail(window).is_none()
            && let Some(id) = self.focus
        {
            page = page.child(self.inspector(d, id, window, cx));
        }
        if let Some(turn) = d.turn(0) {
            let hint = if arena {
                "Click or press 1–3 to inspect. Enter picks for your deck, Shift+Enter for the sideboard."
            } else {
                "Click to inspect or watch. Enter picks for your deck, Shift+Enter for the sideboard."
            };
            page = page.child(note(hint, cx)).child(self.grid(d, &turn.offered, None, window, cx));
        } else if !d.complete() {
            page = page.child(note("Pick saved. Waiting for the other seats…", cx));
        }
        if !d.complete() && self.collapsed {
            return page;
        }
        let b = &d.working;
        let mut controls = row()
            .child(button(cx, "suggest", "Suggest lands", false, |v, cx| {
                v.hand.clear();
                v.change(cx, |d| {
                    d.working.basics = deck::suggest(d, &d.working.main);
                    Ok(())
                })
            }))
            .child(button(cx, "hand", "Draw seven", false, |v, _| {
                if let Some(d) = &v.current {
                    v.hand = opening(d);
                }
                Ok(())
            }));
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
            controls = controls.child(button(cx, "save-build", "Save build", true, |v, cx| v.finish(cx))).child(
                button(cx, "reveal", "Reveal table →", false, |v, cx| {
                    v.change(cx, |d| {
                        d.revealed = true;
                        Ok(())
                    })?;
                    v.navigate(Page::Results);
                    Ok(())
                }),
            );
        }
        let mut lands = row();
        let basics = self.basics();
        for (i, basic) in basics.iter().enumerate() {
            lands = lands.child(
                row()
                    .gap_1()
                    .child(button(cx, ("minus", i), "−", false, move |v, cx| {
                        v.edit_deck(cx, |b| b.basics[i] = b.basics[i].saturating_sub(1))
                    }))
                    .child(format!("{} {basic}", b.basics[i]))
                    .child(button(cx, ("plus", i), "+", false, move |v, cx| v.edit_deck(cx, |b| b.basics[i] += 1))),
            );
        }
        page = page.child(panel(cx).child(heading(stats(d, b))).child(controls).child(lands));
        if !self.hand.is_empty() {
            let names = self
                .hand
                .iter()
                .map(|&draw| match draw {
                    Draw::Pick(id) => self.name(d, id),
                    Draw::Basic(i) => basics[i].clone(),
                })
                .collect::<Vec<_>>();
            page = page.child(note(format!("Opening hand: {}", names.join(" · ")), cx));
        }
        page.child(note(
            "Click a card to inspect it. Drag between piles or use the arrows. Additional basics are counted above.",
            cx,
        ))
        .child(row().items_start().child(self.pile(d, true, cx)).child(self.pile(d, false, cx)))
    }
}
