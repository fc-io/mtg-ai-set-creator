//! Each stack exposes its cards' title strips. The last card stays fully visible.
use super::*;

fn slot(c: &card::Card) -> usize {
    if card::stats::is_land(c) { 7 } else { c.mana_value().min(6) as usize }
}
fn status(n: usize) -> String {
    match n.cmp(&40) {
        std::cmp::Ordering::Less => format!("{} to reach 40", 40 - n),
        std::cmp::Ordering::Equal => "Ready at 40".into(),
        std::cmp::Ordering::Greater => format!("{} {} to reach 40", n - 40, if n == 41 { "cut" } else { "cuts" }),
    }
}
impl DraftView {
    fn pile(&self, d: &Draft, main: bool, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut ids = d.pool(0);
        ids.retain(|id| d.working.main.contains(id) == main);
        let total = ids.len();
        if !main && let Some(filter) = self.pool_filter {
            ids.retain(|&id| {
                let c = d.deal.card(id);
                let colors = card::mana::colors(&c.colour_costs());
                match filter {
                    'L' => card::stats::is_land(c),
                    'C' => colors.is_empty() && !card::stats::is_land(c),
                    _ => colors.into_iter().any(|color| color.letter() == filter),
                }
            });
        }
        let name = if main { "Main deck" } else { "Sideboard" };
        let mut header = row().child(heading(if ids.len() == total {
            format!("{name} · {total} drafted")
        } else {
            format!("{name} · {} of {total}", ids.len())
        }));
        if !main && d.complete() {
            for (i, label) in ["All", "W", "U", "B", "R", "G", "C", "Lands"].into_iter().enumerate() {
                let filter = if i == 0 { None } else { label.chars().next() };
                header = header.child(
                    button(cx, ("pool-filter", i), label, self.pool_filter == filter, move |v, _| {
                        v.pool_filter = filter;
                        Ok(())
                    })
                    .px_2(),
                );
            }
        }
        let board = panel(cx).id(name).flex_none().child(header).on_drop(cx.listener(move |v, drag: &Drag, _, cx| {
            if v.current.as_ref().is_some_and(|d| d.id == drag.draft && d.working.main.contains(&drag.id) != main)
                && let Err(e) = v.move_card(drag.id, main, cx)
            {
                v.error = Some(e.to_string());
            }
            cx.notify();
        }));
        if ids.is_empty() {
            return board.child(note(
                if total == 0 { "Drop cards here" } else { "No matches · choose All to see the full sideboard." },
                cx,
            ));
        }
        let mut columns: [Vec<Id>; 8] = Default::default();
        for id in ids {
            columns[slot(d.deal.card(id))].push(id);
        }
        let visible = columns.iter().filter(|col| !col.is_empty()).count();
        let z = crate::zoom::get(cx);
        let width = ((self.available(window, cx) - 26. * z - 4.) / visible as f32 - 8. * z).floor().clamp(88., 165.);
        let mut board_row = row().items_start();
        let theme = theme::colors(cx);
        for (i, col) in columns.iter().enumerate().filter(|(_, col)| !col.is_empty()) {
            let label = match i {
                7 => "Lands".into(),
                6 => "6+".into(),
                _ => i.to_string(),
            };
            let mut cards =
                stack().gap_0().flex_none().w(px(width)).child(note(format!("{label}  ·  {}", col.len()), cx).mb_1());
            for (index, &id) in col.iter().enumerate() {
                let drag = Drag { draft: d.id.clone(), id, name: self.name(d, id) };
                let image = crate::card_image::view(
                    self.shown(d, id),
                    &self.set,
                    &self.root,
                    px(width),
                    format!("draft-stack-{}-{id}", d.id),
                    window,
                    cx,
                );
                let tile = div()
                    .id(("in-pool", id))
                    .w(px(width))
                    .flex_none()
                    .overflow_hidden()
                    .rounded(pt(4.))
                    .cursor_pointer()
                    .when(index + 1 < col.len(), |el| el.h(px((width * 0.17).max(21.))))
                    .when(self.focus == Some(id), |el| el.bg(theme.ghost_element_selected))
                    .child(image)
                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                    .on_hover(cx.listener(move |v, over: &bool, _, cx| v.preview_hover(id, *over, cx)))
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        if e.click_count() == 2 && v.focus == Some(id) {
                            if let Err(e) = v.move_card(id, !main, cx) {
                                v.error = Some(e.to_string());
                            }
                        } else {
                            v.focus = Some(id);
                            v.back = false;
                        }
                        cx.notify();
                    }));
                cards = cards.child(tile);
            }
            board_row = board_row.child(cards);
        }
        board.child(board_row)
    }
    fn hand_view(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        let width = ((self.available(window, cx) - 26. * z - 4.) / 7. - 8. * z).floor().clamp(78., 200.);
        let mut cards = row().items_start();
        for (i, &draw) in self.hand.iter().enumerate() {
            let basic;
            let card = match draw {
                Draw::Pick(id) => self.shown(d, id),
                Draw::Basic(index) => {
                    let name = deck::BASICS[index];
                    if let Some((stem, _)) =
                        d.deal.cards.iter().find(|(_, c)| c.name == name && card::stats::is_basic_land(c))
                    {
                        self.legacy.card(&d.deal, stem)
                    } else {
                        basic = card::Card {
                            name: self.basics()[index].clone(),
                            type_line: Some(format!("Basic Land — {name}")),
                            rules_text: Some(format!("{{T}}: Add {{{}}}.", "WUBRG".as_bytes()[index] as char)),
                            ..Default::default()
                        };
                        &basic
                    }
                }
            };
            cards = cards.child(crate::card_image::view(
                card,
                &self.set,
                &self.root,
                px(width),
                format!("hand-{}-{i}", d.id),
                window,
                cx,
            ));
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
    pub(super) fn builder(
        &self,
        d: &Draft,
        controls: Div,
        lands: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let b = &d.working;
        let added = b.basics.iter().sum::<usize>();
        let n = b.main.len() + added;
        let bodies = b.main.iter().filter(|&&id| card::stats::is_creature(d.deal.card(id))).count();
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
                        self.basics()[index].clone(),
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
        let mut area = stack().gap_3().child(summary);
        if !self.hand.is_empty() {
            area = area.child(self.hand_view(d, window, cx));
        }
        area.child(note(
            "Click to inspect · Double-click or drag between the deck and sideboard · Added basics are counted above",
            cx,
        ))
        .child(self.pile(d, true, window, cx))
        .child(self.pile(d, false, window, cx))
    }
}
