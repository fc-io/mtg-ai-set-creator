//! The pick page: the offered cards, the preview of the card under the
//! pointer, and the deck area under the pack, which doesn't disappear
//! when a new pack comes around. A click selects an offer for the keys;
//! everything else a card offers is in its right-click menu.
use super::{pages::*, *};
use crate::deck_sections::{hover, under};
use card::draft::layout::Slot;
mod builder;
#[cfg(test)]
pub(super) use builder::unsaved;
mod edited;
mod menu;
pub(super) use menu::{CardAction, Target};
#[cfg(feature = "screenshot")]
mod script;
pub(crate) use edited::{Edited, Edits, edits};
use gpui_kit::prelude::FluentBuilder as _;
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy)]
pub(super) enum Draw {
    Pick(Id),
    Basic(usize),
}
fn cost(card: &card::Card) -> u32 {
    card.mana_value()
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
        for c in card.colors() {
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
/// The quiet mark on a card edited since the deal: a small dot on its
/// top-left corner, over the frame's border.
pub(super) fn edited_mark(width: f32) -> Div {
    let size = (width * 0.07).clamp(7., 11.);
    div()
        .absolute()
        .top(px(size * 0.5))
        .left(px(size * 0.5))
        .size(px(size))
        .rounded_full()
        .border_1()
        .border_color(rgba(0x1e2127cc))
        .bg(rgba(0xe5c07bff))
}
impl DraftView {
    pub(super) fn basics(&self, d: &Draft) -> [String; 5] {
        let names = crate::card_names::locale(self.card_set(d));
        deck::BASICS.map(|name| names.dict.type_line(name))
    }
    /// How wide what is right of the page is: an event tab's Commands
    /// sidebar, else the preview's rail.
    pub(super) fn rail(&self, window: &Window, cx: &App) -> Option<f32> {
        if self.eyes.expanded().is_some() {
            return None;
        }
        if self.event_tab() {
            let width = crate::workspace::resize::sidebar_width(cx);
            return self.commands_shown(cx).then(|| f32::from(width));
        }
        let width = f32::from(self.room(window).width);
        (matches!(self.page, Page::Table | Page::Replay) && width >= 930.).then(|| (width * 0.26).clamp(282., 400.))
    }
    pub(super) fn edit(&self, d: &Draft, id: Id) -> Option<&Edited> {
        self.edited.get(&d.deal.copies[id])
    }
    /// A click on an offer selects it for Enter; a double-click on the
    /// selected offer picks it to the main deck.
    pub(super) fn click_offer(&mut self, id: Id, count: usize, cx: &mut Context<Self>) {
        if count == 2 && self.page == Page::Table && self.focus == Some(id) {
            if let Err(e) = self.choose(id, true, cx) {
                self.error = Some(format!("{e:#}"));
            }
            return;
        }
        if self.current.as_ref().and_then(|d| d.turn(0)).is_some_and(|t| t.offered.contains(&id)) {
            self.focus = Some(id);
        }
        self.hover = Some(id);
    }
    /// What the preview shows: the card last hovered, else the selected
    /// one.
    pub(super) fn previewed(&self, d: &Draft) -> Option<Id> {
        self.hover.or(self.focus).filter(|&id| id < d.deal.copies.len())
    }
    /// Card `id` large, both sides of a double-faced card side by side,
    /// `width` wide in all, with its name, what changed since the deal, its
    /// type lines and rules text.
    pub(super) fn card_preview(&self, d: &Draft, id: Id, width: f32, window: &mut Window, cx: &mut App) -> Div {
        let c = self.shown(d, id);
        let sides = c.sides().clamp(1, 2);
        // Two sides side by side, or one above the other when that draws
        // them larger and both still fit the room's height with the text.
        let beside = ((width - 6. * (sides - 1) as f32) / sides as f32).floor();
        // In an event's tab the commands are under it, in view.
        let under = if self.event_tab() { 330. + 260. * crate::zoom::get(cx) } else { 330. };
        let room = f32::from(self.room(window).height) - under;
        let above = (room / 2. / 1.4).floor().min(width);
        let stacked = sides == 2 && above > beside + 12.;
        let each = if stacked { above } else { beside };
        let mut images = div().flex().gap(px(6.)).items_start().when(stacked, |el| el.flex_col().items_center());
        for side in 0..sides {
            images = images.child(crate::card_image::view_side(
                c,
                self.card_set(d),
                self.card_root(d),
                px(each),
                side,
                self.image_slot(format!("draft-preview-{}-{side}", d.id)),
                window,
                cx,
            ));
        }
        let mut info = stack().gap_1().child(heading(self.name(d, id)));
        if let Some(edit) = self.edit(d, id) {
            info = info.child(
                row()
                    .gap_1()
                    .items_start()
                    .child(div().mt(px(5.)).flex_none().size(px(7.)).rounded_full().bg(rgba(0xe5c07bff)))
                    .child(div().flex_1().min_w_0().child(note(edit.line(), cx))),
            );
        }
        for (types, rules) in inspector_text(c, self.card_set(d)) {
            info = info.child(note(types, cx)).child(rules);
        }
        stack().gap_3().child(images).child(info)
    }
    /// The preview rail's card: the last card hovered, else the selected
    /// offer, else a line saying how to see one.
    pub(super) fn preview(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(id) = self.previewed(d) else {
            return panel(cx).child(note("Hover over a card to see it here.", cx));
        };
        let width = self.rail(window, cx).map_or(198., |w| (w - 42. * crate::zoom::get(cx) - 2.).max(100.));
        panel(cx).child(self.card_preview(d, id, width, window, cx))
    }
    /// Without a rail, the card under the pointer shows beside it, only
    /// while the pointer is on a card.
    pub(super) fn popup(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let d = self.current.as_ref()?;
        let here = matches!(self.page, Page::Table | Page::Replay) && self.rail(window, cx).is_none();
        let under = self.pointed.now().filter(|_| here)?;
        let card = self.slot_card(d, under.slot);
        let card = (&*card, self.card_set(d), self.card_root(d));
        hover::popup(&cx.weak_entity(), card, under.width, "draft-popup", window, cx)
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
        // Your pool is no offer, in whatever format.
        let pool = self.shows_pool();
        let arena = d.deal.format == Format::Arena && !pool;
        let width = self.pack_width(window, cx, ids.len(), arena);
        let mut grid = row().gap_1().items_start().when(arena, |g| g.justify_center());
        // Keep ranks available as a reference but only draw attention to
        // a strong offer while choosing colors. Never preselect a card.
        let nudge = if self.page == Page::Table && !pool && ids.len() > 1 && !d.guide.is_empty() {
            let pool = if d.working.main.is_empty() { d.pool(0) } else { d.working.main.clone() };
            let usage = deck::guide_use(d, &pool);
            d.guide
                .iter()
                .take(d.guide.len().div_ceil(2))
                .position(|stem| ids.iter().any(|&id| d.deal.copies[id] == *stem))
                .map(|rank| (rank, usage))
        } else {
            None
        };
        for (index, &id) in ids.iter().enumerate() {
            let card = self.shown(d, id);
            let selected = self.focus == Some(id) || highlight == Some(id);
            let image = crate::card_image::view(
                card,
                self.card_set(d),
                self.card_root(d),
                px(width),
                self.image_slot(format!("draft-{}-{id}", d.id)),
                window,
                cx,
            );
            let mut tile = div()
                .id(("pack-card", id))
                .w(px(width + 8. * crate::zoom::get(cx) + 2.))
                .flex_none()
                .flex()
                .flex_col()
                .p_1()
                .rounded(pt(6.))
                .cursor_pointer()
                .border_1()
                .border_color(if selected || d.watched.contains(&id) { c.text_accent } else { c.border_variant })
                .when(selected, |el| el.bg(c.ghost_element_selected))
                .hover(|h| h.bg(c.ghost_element_hover).border_color(c.text_accent))
                .child(
                    div()
                        .relative()
                        .w(px(width))
                        .child(image)
                        .when(self.edit(d, id).is_some(), |el| el.child(edited_mark(width)))
                        .child(under::loose(self, Slot::Card(id), index)),
                )
                .on_click(cx.listener(move |v, event: &ClickEvent, _, cx| {
                    v.click_offer(id, event.click_count(), cx);
                    cx.notify();
                }));
            if arena && self.page == Page::Table {
                tile = tile.child(row().justify_center().child(note(format!("{}", index + 1), cx)));
            }
            if arena && self.explain_offers {
                tile = tile.child(self.offer_details(d, id, cx));
            }
            if highlight == Some(id) {
                tile = tile.child(note("✓ Picked", cx));
            } else if d.watched.contains(&id) {
                tile = tile.child(note("★ Watching", cx));
            } else if let Some(rank) = d.guide.iter().position(|k| *k == d.deal.copies[id]) {
                let label = note(format!("Guide #{}", rank + 1), cx);
                tile = tile.child(match nudge {
                    Some((best, deck::GuideUse::FirstPick)) if best == rank => {
                        label.text_color(c.text_accent).font_weight(FontWeight::SEMIBOLD)
                    }
                    Some((best, deck::GuideUse::Open)) if best == rank => label.text_color(c.text_accent),
                    _ => label,
                });
            }
            grid = grid.child(self.with_menu(tile.test_support(), menu::Target::Card(id), cx));
        }
        if arena {
            stack()
                .child(
                    row().child(self.explain_button(cx)).child(note("Weights are relative, not guaranteed picks.", cx)),
                )
                .child(grid)
        } else {
            grid
        }
    }
    fn move_card(&mut self, id: Id, main: bool, cx: &mut Context<Self>) -> Result<()> {
        self.edit_deck(cx, |b| {
            b.main.retain(|&x| x != id);
            if main {
                b.main.push(id);
            }
        })
    }
    pub(super) fn controls(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let mut controls = row();
        if !d.has_opponents() {
            // A Sealed or Arena event: you alone, no bots to pause or name.
            return controls;
        }
        let needs_bots = commands::bots_due(d);
        if self.paused && needs_bots {
            controls = controls.child(
                button(cx, "retry", "Resume / retry", true, |v, cx| {
                    v.error = None;
                    v.on_desk(cx, |v, cx| v.resume_bots(cx));
                    Ok(())
                })
                .test_support(),
            );
            if !d.local {
                controls = controls
                    .child(button(cx, "fallback", "Finish with Non-LLM bots", false, |v, cx| v.finish_without_llm(cx)));
            }
        } else if needs_bots {
            controls = controls.child(
                button(cx, "pause", "Pause bots", false, |v, cx| {
                    v.on_desk(cx, |v, _| v.pause_bots());
                    Ok(())
                })
                .test_support(),
            );
        }
        if self.busy {
            controls = controls
                .child(note(if d.complete() { "Building and reviewing decks…" } else { "Opponents picking…" }, cx));
        }
        controls.child(note(bots::opponents_label(d), cx))
    }
    /// The bots go on with fixed rules, asking no AI.
    pub(super) fn finish_without_llm(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            d.local = true;
            Ok(())
        })?;
        self.error = None;
        self.on_desk(cx, |v, cx| v.resume_bots(cx));
        Ok(())
    }
    /// The draft table: the pack, and the deck area under it.
    pub(super) fn table(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = stack().gap_3();
        let t = d.picks.len() / d.seats();
        let size = d.deal.size();
        let arena = d.deal.format == Format::Arena;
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
        // In an event's tab the Commands sidebar has it, while it shows.
        let collapse = (!self.commands_shown(cx)).then(|| {
            button(
                cx,
                "collapse",
                if self.collapsed { "Show deck  ·  D" } else { "Hide deck  ·  D" },
                false,
                |v, _| {
                    v.collapsed = !v.collapsed;
                    Ok(())
                },
            )
        });
        page = page.child(row().child(heading(progress).max_w_full()).child(self.controls(d, cx)).children(collapse));
        page = page.child(row().children((0..d.seats()).filter(|_| d.has_opponents()).map(|s| {
            let label = if s == 0 { "You".to_string() } else { format!("Seat {}", s + 1) };
            note(format!("{label} {}", if d.turn(s).is_some() { "…" } else { "✓" }), cx)
        })));
        if let Some(why) = self.frozen_note(d) {
            page = page.child(note(why.to_owned(), cx));
        }
        if let Some(turn) = d.turn(0) {
            let hint = if arena {
                "1–3 or click to select · Double-click or Enter to pick, Shift+Enter for the sideboard · \
                 Right-click for more"
            } else {
                "Hover to see a card · Double-click or select and press Enter to pick, Shift+Enter for the \
                 sideboard · Right-click for more"
            };
            page = page.child(note(hint, cx)).child(self.grid(d, &turn.offered, None, window, cx));
        } else {
            page = page.child(note("Pick saved. Waiting for the other seats…", cx));
        }
        if self.collapsed {
            return page;
        }
        self.with_deck_area(page, d, window, cx)
    }
    /// The deck builder.
    pub(super) fn deck(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = format!("Build your deck   ·   {} cards in pool", d.pool(0).len());
        let saved = self.event_tab().then(|| self.as_saved(d)).flatten();
        let saved = saved.map(|n| note(format!("Build {n}, as saved"), cx).id("as-saved").test_support());
        let mut page =
            stack().gap_3().child(row().child(heading(title).max_w_full()).children(saved).child(self.controls(d, cx)));
        page = page.children(self.build_question(cx));
        if let Some(why) = self.frozen_note(d) {
            page = page.child(note(why.to_owned(), cx));
        }
        self.with_deck_area(page, d, window, cx)
    }
    /// `page` with the deck area, and its charts where no rail has them.
    fn with_deck_area(&self, mut page: Div, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.rail(window, cx).is_none() {
            page = page.child(self.charts(d, cx));
        }
        page.child(self.builder(d, window, cx))
    }
}

#[cfg(test)]
mod expand_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
