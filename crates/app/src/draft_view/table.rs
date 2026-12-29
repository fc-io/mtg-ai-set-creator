//! Pack sizing and live deck feedback.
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
        (f32::from(self.room(window).width)
            - self.rail(window, cx).unwrap_or_default()
            - 32. * crate::zoom::get(cx)
            - 4.)
            .max(if self.event_tab() { 120. } else { 200. })
    }
    pub(super) fn pack_width(&self, window: &Window, cx: &App, count: usize, arena: bool) -> f32 {
        let zoom = crate::zoom::get(cx);
        // The lines above the pack; in the window its title bar and row of
        // buttons, in an event's tab its views.
        let above = if self.event_tab() {
            152.
        } else if self.in_pane() {
            120.
        } else {
            200.
        };
        card_width(count, self.available(window, cx), f32::from(self.room(window).height) - above * zoom, zoom, arena)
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
            let own = c.colors();
            if own.is_empty() {
                colors[5] += 1;
            }
            for color in own {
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
