//! The deck preview's page around its sections: its header (the deck's
//! name and format, Preview or TOML, Draw Seven, Play This Deck), the facts
//! always in view (counts, the mana curve, colors, lands, and the usual
//! limits as quiet hints that never block anything), the sample hand, the
//! notes ("what this deck is trying to do"; an LLM opponent playing the
//! deck is told this) and the preview: the last card hovered, large, with
//! its type line, rules text, set and how many the deck holds.
use super::*;
use card::stats::ColorGroup;
use gpui_kit::prelude::FluentBuilder as _;

/// What the facts panel shows of the open deck.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeckFacts {
    pub main: usize,
    pub sideboard: usize,
    pub lands: usize,
    pub creatures: usize,
    /// Spells by mana value, 0 to 6+.
    pub curve: [usize; 7],
    /// Spells by color, WUBRG then colorless; a multicolor spell in each.
    pub colors: [usize; 6],
    pub hints: Vec<String>,
    /// Cards outside the format's sets ([`card::play::legality`]).
    pub illegal: Vec<card::play::Illegal>,
}

/// The most hints listed; the rest are counted.
const HINTS: usize = 4;

/// A card's sides' type lines and rules text as the card is drawn: in
/// the set's language, keyword reminders added.
fn card_text(card: &card::Card, set: &card::SetMeta) -> Vec<(String, String)> {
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

impl DeckView {
    pub(crate) fn facts(&self) -> Option<DeckFacts> {
        let open = self.open.as_ref()?;
        let deck = &open.deck;
        let mut facts = DeckFacts {
            main: deck.main_count(),
            sideboard: deck.sideboard_count(),
            lands: deck.basics.total(),
            ..DeckFacts::default()
        };
        for line in deck.lines(Part::Main).0 {
            let n = line.count as usize;
            let Some(card) = self.pool.get(&line.key()) else { continue };
            if card::stats::is_land(card) {
                facts.lands += n;
                continue;
            }
            if card::stats::is_creature(card) {
                facts.creatures += n;
            }
            facts.curve[card.mana_value().min(6) as usize] += n;
            let colors = card::mana::colors(&card.colour_costs());
            if colors.is_empty() {
                facts.colors[5] += n;
            }
            for color in colors {
                facts.colors[color as usize] += n;
            }
        }
        facts.hints = card::play::DeckSummary::of(&open.stem, deck, &self.sets, &self.pool).hints;
        if let Some(format) = &self.format {
            let names = |key: &str| self.pool.get(key).map(|card| card.name.clone());
            facts.illegal = card::play::legality(deck, format, names);
        }
        Some(facts)
    }

    /// The view's width: its pane's, as last drawn (the window's before).
    pub(super) fn pane_width(&self, window: &Window) -> f32 {
        match self.width.get() {
            w if w > 1. => w,
            _ => f32::from(window.viewport_size().width),
        }
    }

    /// The preview rail's width, in a pane wide enough for one.
    pub(super) fn rail_width(&self, window: &Window, cx: &App) -> Option<f32> {
        let z = crate::zoom::get(cx);
        let width = self.pane_width(window);
        (width >= 980. * z).then(|| (width * 0.24).clamp(230. * z, 320. * z))
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let format = self.format.as_ref().map_or_else(|| "No format".to_owned(), |format| format.name.clone());
        let title =
            stack().gap_0().min_w_0().child(heading(self.deck_name())).child(note(format!("Deck of {format}"), cx));
        let header = row()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(c.border)
            .child(title)
            .child(div().flex_1())
            .child(button(cx, "show-toml", "TOML", false, |_, cx| {
                cx.emit(DeckEvent::ShowToml);
                Ok(())
            }))
            .child(
                button(cx, "draw-seven", "Draw Seven", false, |v, _| {
                    v.draw_seven();
                    Ok(())
                })
                .test_support(),
            )
            .child(button(cx, "play-deck", "Play This Deck →", true, |v, cx| v.play(cx)));
        let mut all = stack().gap_0();
        all = all.child(header);
        if let Some(error) = &self.error {
            let mut line = row().px_4().py_1().gap_2().child(div().min_w_0().text_color(c.error).child(error.clone()));
            // A close held for edits that can't be saved: close anyway,
            // keeping them in Recently Deleted.
            if self.close_refused {
                let close = ui::small_button("close-anyway", "Close Anyway", cx).py_1().px_2().flex_none();
                line = line.child(close.on_click(cx.listener(|v, _, window, cx| v.close_anyway(window, cx))));
            }
            all = all.child(line);
        }
        if let Some(notice) = &self.notice {
            // The text wraps in a narrow pane, the button beside it.
            let text = div().min_w_0().text_color(c.text_accent).child(notice.clone());
            let mut line = row().px_4().py_1().gap_2().child(text);
            // A deck deleted elsewhere, nothing edited here.
            let deleted = self.open.as_ref().is_some_and(|open| open.gone == Some(Gone::Deleted));
            if deleted {
                line = line.child(button(cx, "restore-open", "Restore", false, |v, cx| v.restore_open(cx)).flex_none());
            }
            all = all.child(line);
        }
        all
    }

    fn facts_panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(facts) = self.facts() else { return div().id("deck-facts") };
        let c = theme::colors(cx);
        let max = facts.curve.into_iter().max().unwrap_or(0).max(1) as f32;
        let mut bars = div().flex().gap_1().items_end().w(pt(160.));
        for (i, n) in facts.curve.into_iter().enumerate() {
            bars = bars.child(
                stack()
                    .flex_1()
                    .items_center()
                    .gap_0p5()
                    .child(note(n.to_string(), cx))
                    .child(div().w_full().h(pt((26. * n as f32 / max).max(2.))).rounded(pt(2.)).bg(if n == 0 {
                        c.border
                    } else {
                        c.text_accent
                    }))
                    .child(note(if i == 6 { "6+".into() } else { i.to_string() }, cx)),
            );
        }
        let mut colors = row().gap_2();
        for (i, n) in facts.colors.into_iter().enumerate() {
            let group = [
                ColorGroup::White,
                ColorGroup::Blue,
                ColorGroup::Black,
                ColorGroup::Red,
                ColorGroup::Green,
                ColorGroup::Colorless,
            ][i];
            if n > 0 {
                colors = colors.child(
                    row()
                        .gap_1()
                        .child(crate::set_overview::group_dot(group))
                        .child(note(format!("{} {n}", "WUBRGC".as_bytes()[i] as char), cx)),
                );
            }
        }
        if facts.colors.iter().all(|&n| n == 0) {
            colors = colors.child(note("No spells yet", cx));
        }
        let size = if facts.main == decks_min() {
            heading(format!("{} cards", facts.main))
        } else {
            heading(format!("{} cards", facts.main)).text_color(c.text_muted)
        };
        let counts = stack().flex_none().min_w(pt(150.)).gap_0p5().child(size).child(note(
            format!(
                "Sideboard {} · {} · {}",
                facts.sideboard,
                ui::count(facts.lands, "land", "lands"),
                ui::count(facts.creatures, "creature", "creatures")
            ),
            cx,
        ));
        let mut panel = panel(cx).id("deck-facts").mx_4().mt_3().gap_2().child(
            row()
                .gap_6()
                .items_start()
                .child(counts)
                .child(stack().flex_none().gap_0p5().child(note("Mana curve · spells", cx)).child(bars))
                .child(
                    stack().flex_none().gap_1().child(note("Spells by color · multicolor in each", cx)).child(colors),
                ),
        );
        // Legality first: a card the format doesn't allow, in red.
        for (i, illegal) in facts.illegal.iter().enumerate().take(HINTS) {
            let line =
                div().text_size(theme::TEXT_UI_SM_SIZE).text_color(c.error).child(format!("⚠ {}", illegal.message));
            panel = panel.child(line.id(("illegal", i)));
        }
        if facts.illegal.len() > HINTS {
            panel =
                panel.child(note(format!("· and {} more not legal in this format", facts.illegal.len() - HINTS), cx));
        }
        for hint in facts.hints.iter().take(HINTS) {
            panel = panel.child(note(format!("· {hint}"), cx));
        }
        if facts.hints.len() > HINTS {
            panel = panel.child(note(format!("· and {} more", facts.hints.len() - HINTS), cx));
        }
        panel
    }

    fn hand_view(&self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        let gap = 6. * z;
        let width = ((available - gap * 6.) / 7.).floor().clamp(72. * z, 170. * z);
        let mut cards = row().gap(px(gap)).items_start().flex_nowrap();
        for (i, slot) in self.hand.iter().enumerate() {
            let Some((card, look)) = self.slot_card(slot) else { continue };
            let image =
                crate::card_image::view(&card, &look.meta, &look.root, px(width), format!("deck-hand-{i}"), window, cx);
            let shown = Shown::Stack(Part::Main, slot.clone());
            cards = cards.child(
                div()
                    .id(("hand-card", i))
                    .child(image)
                    .on_hover(cx.listener(move |v, over: &bool, _, cx| v.hovered(shown.clone(), *over, cx))),
            );
        }
        panel(cx)
            .child(
                row()
                    .child(heading(format!("Sample Hand · {}", self.hand.len())))
                    .child(button(cx, "hand-again", "Draw Again", false, |v, _| {
                        v.draw_seven();
                        Ok(())
                    }))
                    .child(button(cx, "hand-close", "Close", false, |v, _| {
                        v.hand.clear();
                        Ok(())
                    })),
            )
            .child(cards)
    }

    fn notes_box(&self, cx: &App) -> Div {
        let Some(inputs) = &self.inputs else { return div() };
        stack()
            .gap_1()
            .child(note("Notes · what this deck is trying to do (an LLM opponent playing it is told this)", cx))
            .child(crate::textarea_keys::textarea(&inputs.notes))
    }

    /// The card `shown`, `width` wide (both sides of a double-faced card),
    /// with its name and, unless `brief`, its text, set and copies.
    fn card_preview(&self, shown: &Shown, width: f32, brief: bool, window: &mut Window, cx: &mut App) -> Option<Div> {
        let slot = shown.slot();
        let (card, look) = self.slot_card(&slot)?;
        let sides = card.sides().clamp(1, 2);
        // Two sides side by side, or one above the other when that draws
        // them larger and both still fit the window's height with the text.
        let beside = ((width - 6. * (sides - 1) as f32) / sides as f32).floor();
        let room = f32::from(window.viewport_size().height) - if brief { 190. } else { 330. };
        let above = (room / 2. / 1.4).floor().min(width);
        let stacked = sides == 2 && above > beside + 12.;
        let each = if stacked { above } else { beside };
        let mut images = div().flex().gap(px(6.)).items_start().when(stacked, |el| el.flex_col().items_center());
        for side in 0..sides {
            let slot_name = format!("deck-preview-{side}");
            images = images.child(crate::card_image::view_side(
                &card,
                &look.meta,
                &look.root,
                px(each),
                side,
                slot_name,
                window,
                cx,
            ));
        }
        let names = crate::card_names::locale(&look.meta);
        let mut info = stack().gap_1().child(heading(names.full_name(&card)));
        if !brief {
            for (types, rules) in card_text(&card, &look.meta) {
                info = info.child(note(types, cx)).child(rules);
            }
            let set = match &slot {
                Slot::Card(key) => key
                    .split_once(':')
                    .and_then(|(code, _)| self.sets.get(code))
                    .map_or_else(|| "Not in the pool".to_owned(), |set| set.label()),
                Slot::Basic(_) => "Basic land, added".to_owned(),
            };
            info = info.child(note(set, cx));
            if let Some(open) = &self.open {
                let held: Vec<String> = Part::ALL
                    .into_iter()
                    .map(|part| (part, open.counts.stack(part, &slot)))
                    .filter(|(_, n)| *n > 0)
                    .map(|(part, n)| format!("{n} in {}", part.title()))
                    .collect();
                let held = if held.is_empty() { "Not in this deck".to_owned() } else { held.join(" · ") };
                info = info.child(note(held, cx));
            }
        }
        Some(stack().gap_3().child(images).child(info))
    }

    fn rail(&self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let inner = width - 2. * 12. * crate::zoom::get(cx) - 2.;
        let preview = match self.hover.as_ref().and_then(|shown| self.card_preview(shown, inner, false, window, cx)) {
            Some(preview) => panel(cx).child(preview),
            None => panel(cx).child(note("Hover over a card to see it here.", cx)),
        };
        div()
            .id("deck-rail")
            .w(px(width))
            .flex_none()
            .overflow_y_scroll()
            .p_3()
            .child(stack().gap_3().child(preview).child(self.notes_box(cx)))
    }

    /// Without a rail, the card under the pointer floats over the side of
    /// the pane away from it, while the pointer is on a card.
    fn floating_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.rail_width(window, cx).is_some() {
            return None;
        }
        let shown = self.over.as_ref()?;
        let pane = self.pane_width(window);
        let width = (pane * 0.3).clamp(170., 250.);
        let preview = self.card_preview(shown, width, true, window, cx)?;
        let left = f32::from(window.mouse_position().x) > f32::from(window.viewport_size().width) / 2.;
        let el = div().absolute().top(px(56.)).w(px(width + 26.)).shadow_lg().child(panel(cx).child(preview));
        Some(if left { el.left(px(16.)) } else { el.right(px(16.)) })
    }

    pub(super) fn builder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        let width = self.pane_width(window);
        let rail = self.rail_width(window, cx);
        let center = width - rail.unwrap_or(0.);
        // The deck area's padding and its panels'.
        let available = center - 2. * 16. * z - 2. * 12. * z - 4.;
        let mut scroll = stack().p_4().gap_3();
        if !self.hand.is_empty() {
            scroll = scroll.child(self.hand_view(available, window, cx));
        }
        scroll = scroll.child(self.areas(available, window, cx));
        if rail.is_none() {
            scroll = scroll.child(self.notes_box(cx));
        }
        // The facts stay in view, on a band of their own with a rule under
        // it: the sections scroll below, never under them.
        let c = theme::colors(cx);
        let facts = div()
            .flex_none()
            .pb_3()
            .border_b_1()
            .border_color(c.border)
            .bg(c.editor_background)
            .child(self.facts_panel(cx));
        let middle = div().flex().flex_col().flex_1().min_w_0().min_h_0().child(facts).child(
            div()
                .id("deck-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.deck_scroll)
                .child(scroll.child(div().h(pt(24.)))),
        );
        let mut body = div().flex().flex_row().flex_1().min_h_0().child(middle);
        if let Some(rail) = rail {
            body = body.child(self.rail(rail, window, cx));
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.header(cx).flex_none())
            .child(body)
            .children(self.floating_preview(window, cx))
    }
}

fn decks_min() -> usize {
    card::decks::MIN_MAIN
}
