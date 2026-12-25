//! Pack sizing, comparisons and live deck feedback. Pins are per offer, never saved as picks.
use super::{pages::*, *};
use card::stats::{self, ColorGroup};

fn card_width(count: usize, available: f32, height: f32, zoom: f32, arena: bool) -> f32 {
    // Try all row counts; favor legible cards and scrolling over tiny thumbnails.
    let spacing = 12. * zoom + 3.;
    let cols = (available / (125. + spacing)).floor().max(1.) as usize;
    let count = count.max(1);
    let mut best = 0f32;
    for n in 1..=cols.min(count) {
        let across = available / n as f32 - spacing;
        let down = (height / count.div_ceil(n) as f32 - spacing) * 0.714;
        best = best.max(across.min(down));
    }
    let min = (available / cols.min(count) as f32 - spacing).min(135.);
    best.max(min).clamp(70., if arena { 360. } else { 295. }).floor()
}

impl DraftView {
    pub(super) fn available(&self, window: &Window, cx: &App) -> f32 {
        (f32::from(window.viewport_size().width)
            - self.rail(window).unwrap_or_default()
            - 32. * crate::zoom::get(cx)
            - 4.)
            .max(200.)
    }
    pub(super) fn pack_width(&self, window: &Window, cx: &App, count: usize, arena: bool) -> f32 {
        let zoom = crate::zoom::get(cx);
        card_width(
            count,
            self.available(window, cx),
            f32::from(window.viewport_size().height) - 200. * zoom,
            zoom,
            arena,
        )
    }
    pub(super) fn pin(&mut self, id: Id) {
        if self.page != Page::Table
            || !self.current.as_ref().and_then(|d| d.turn(0)).is_some_and(|t| t.offered.contains(&id))
        {
            return;
        }
        if self.pins.contains(&id) {
            self.pins.retain(|&x| x != id);
        } else {
            if self.pins.len() == 2 {
                self.pins.remove(0);
            }
            self.pins.push(id);
        }
        if self.pins.len() == 2 {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        self.focus = None;
        self.hover = None;
        self.back = false;
    }
    pub(super) fn comparison(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut area = stack();
        let mut tools = row().child(note("Pinned", cx));
        for &id in &self.pins {
            tools = tools.child(button(cx, ("unpin", id), format!("{}  ×", self.name(d, id)), true, move |v, _| {
                v.pin(id);
                Ok(())
            }));
        }
        if self.pins.len() == 1 {
            return area.child(tools.child(note("Pin one more card to compare.", cx)));
        }
        area = area.child(tools.child(button(cx, "clear-pins", "Clear both", false, |v, _| {
            v.pins.clear();
            Ok(())
        })));
        let width = (self.available(window, cx) / 2. - 16.)
            .min(f32::from(window.viewport_size().height) * 0.40)
            .clamp(90., 380.);
        let mut cards = row().justify_center().items_start();
        for &id in &self.pins {
            let image = crate::card_image::view(
                self.shown(d, id),
                &self.set,
                &self.root,
                px(width),
                format!("compare-{}-{id}", d.id),
                window,
                cx,
            );
            let actions = row()
                .justify_center()
                .child(button(cx, ("compare-main", id), "Pick → Main", true, move |v, cx| v.choose(id, true, cx)))
                .child(button(cx, ("compare-side", id), "Sideboard", false, move |v, cx| v.choose(id, false, cx)));
            cards = cards.child(stack().w(px(width)).child(image).child(actions));
        }
        area.child(cards)
    }
    pub(super) fn charts(&self, d: &Draft, cx: &App) -> Div {
        let b = &d.working;
        let mut curve = [0usize; 7];
        let mut colors = [0usize; 6];
        let mut lands = b.basics.iter().sum::<usize>();
        for &id in &b.main {
            let c = d.deal.card(id);
            if stats::is_land(c) {
                lands += 1;
                continue;
            }
            curve[c.mana_value().min(6) as usize] += 1;
            let cost = card::mana::colors(&c.colour_costs());
            if cost.is_empty() {
                colors[5] += 1;
            }
            for color in cost {
                colors[color as usize] += 1;
            }
        }
        let c = theme::colors(cx);
        let max = curve.into_iter().max().unwrap_or(0).max(1) as f32;
        let mut bars = div().flex().gap_1().items_end();
        for (i, n) in curve.into_iter().enumerate() {
            bars = bars.child(
                stack()
                    .flex_1()
                    .items_center()
                    .gap_1()
                    .child(note(n.to_string(), cx))
                    .child(div().w_full().h(pt((32. * n as f32 / max).max(2.))).rounded(pt(2.)).bg(if n == 0 {
                        c.border
                    } else {
                        c.text_accent
                    }))
                    .child(note(if i == 6 { "6+".into() } else { i.to_string() }, cx)),
            );
        }
        let mut distribution = row().gap_2();
        for ((key, n), group) in "WUBRGC".chars().zip(colors).zip([
            ColorGroup::White,
            ColorGroup::Blue,
            ColorGroup::Black,
            ColorGroup::Red,
            ColorGroup::Green,
            ColorGroup::Colorless,
        ]) {
            distribution = distribution.child(
                row().gap_1().child(crate::set_overview::group_dot(group)).child(note(format!("{key} {n}"), cx)),
            );
        }
        panel(cx)
            .gap_1()
            .child(
                row()
                    .justify_between()
                    .child(heading("Mana curve"))
                    .child(note(format!("{} spells · {lands} lands", curve.iter().sum::<usize>()), cx)),
            )
            .child(bars)
            .child(note("Spells by color · multicolor counts in each", cx))
            .child(distribution)
    }
}

#[cfg(test)]
mod tests {
    use super::card_width;
    #[test]
    fn offers_expand_into_space_and_never_require_horizontal_scrolling() {
        let w = |n, x| card_width(n, x, 740., 1., false);
        assert!(w(3, 990.) > w(15, 990.));
        assert!(w(15, 1680.) > w(15, 990.));
        assert!(w(15, 990.) >= 135.);
        assert!(w(1, 270.) + 15. <= 270.);
    }
}
