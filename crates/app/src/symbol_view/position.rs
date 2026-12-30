//! A regular type plate with the same placement and font fitting as
//! exports. The optional blue reference exists only in this preview.
use super::*;
use crate::{symbol_preview, theme, ui, zoom::pt};
use gpui_kit::prelude::FluentBuilder as _;

pub(super) fn sample(root: &Path) -> card::Card {
    let candidate = card::project::card_files(root).into_iter().take(32).find_map(|file| {
        let text = card::platform::read_text(&file).ok()?;
        let card = card::Card::from_toml(&text).ok()?;
        (card.type_line.as_ref().is_some_and(|t| !t.is_empty())
            && card.card_layout() == card::CardLayout::Normal
            && card.set_symbol.is_none())
        .then_some(card)
    });
    candidate.unwrap_or_else(|| {
        let mut card = card::Card::named("Example");
        card.type_line = Some("Artifact Creature — Construct".into());
        card.rarity = Some("rare".into());
        card
    })
}

#[derive(PartialEq)]
struct Key {
    rel: Option<String>,
    size: i64,
    position: appearance::Offset,
    compare: bool,
    template: blake3::Hash,
    file: Option<card::watch::FileStamp>,
}

pub(super) struct Preview {
    key: Key,
    pub(super) image: Arc<RenderImage>,
    limits: card_render::SymbolLimits,
}

impl SymbolView {
    pub fn refresh_sample(&mut self, cx: &mut Context<Self>) {
        let new = sample(&self.root);
        if self.sample != new {
            self.sample = new;
            if let Some(line) = self.line.take() {
                cx.drop_image(line.image, None);
            }
            cx.notify();
        }
    }

    pub(super) fn position(&self) -> appearance::Offset {
        self.preview_position.unwrap_or_else(|| appearance::offset(&self.set))
    }

    fn move_to(&mut self, position: appearance::Offset, cx: &mut Context<Self>) {
        if position == self.position() {
            return;
        }
        if self.selected.is_some() {
            self.preview_position = Some(position);
            self.message = None;
            cx.notify();
        } else {
            cx.emit(Event::Edit(Change::Position(position)));
        }
    }

    fn type_strip(
        &mut self,
        rel: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<RenderImage>, card_render::SymbolLimits)> {
        let key = Key {
            rel: rel.map(str::to_owned),
            size: self.size(),
            position: self.position(),
            compare: self.compare_original,
            template: card_render::Template::for_set(&self.root).fingerprint,
            file: rel.and_then(|path| card::watch::FileStamp::of(&self.root.join(path))),
        };
        if let Some(line) = &self.line
            && line.key == key
        {
            return Some((line.image.clone(), line.limits));
        }
        let set = appearance::preview(&self.set, rel, key.size, key.position);
        let (strip, limits) = card_render::symbol_type_line(&self.root, &set, &self.sample, key.compare)?;
        let image = symbol_preview::render_image(strip);
        if let Some(old) = self.line.replace(Preview { key, image: image.clone(), limits }) {
            cx.drop_image(old.image, None);
        }
        Some((image, limits))
    }

    pub(super) fn position_controls(&mut self, rel: Option<&str>, cx: &mut Context<Self>) -> Div {
        let Some((strip, limits)) = self.type_strip(rel, cx) else {
            return ui::stack().child(ui::note("The type line can't be previewed in this template.", cx));
        };
        let colors = theme::colors(cx);
        let [x, y] = limits.constrain(self.position());
        let arrow = |id: &'static str, label: &'static str, to: appearance::Offset| {
            let to = limits.constrain(to);
            let stop = to == [x, y];
            ui::small_button(id, label, cx)
                .min_w(pt(29.))
                .text_center()
                .debug_selector(move || id.into())
                .when(stop, |el| el.opacity(0.35))
                .when(!stop, |el| el.on_click(cx.listener(move |this, _, _, cx| this.move_to(to, cx))))
        };
        let coordinate = |axis: &str, n: i64| div().w(pt(48.)).text_center().child(format!("{axis} {n}"));
        let horizontal = ui::row()
            .gap_1()
            .child(arrow("symbol-left", "←", [x - 1, y]))
            .child(coordinate("X", x))
            .child(arrow("symbol-right", "→", [x + 1, y]));
        let vertical = ui::row()
            .gap_1()
            .child(arrow("symbol-up", "↑", [x, y - 1]))
            .child(coordinate("Y", y))
            .child(arrow("symbol-down", "↓", [x, y + 1]));
        let reset = ui::small_button("symbol-center", "Reset position", cx)
            .debug_selector(|| "symbol-center".into())
            .when(self.position() == [0, 0], |el| el.opacity(0.5))
            .on_click(cx.listener(|this, _, _, cx| this.move_to([0, 0], cx)));
        let caption = if self.compare_original { "✓ Original in blue" } else { "Show original" };
        let compare = ui::small_button("symbol-compare", caption, cx)
            .debug_selector(|| "symbol-compare".into())
            .when(self.compare_original, |el| el.text_color(colors.text_accent).border_color(colors.border_focused))
            .on_click(cx.listener(|this, _, _, cx| {
                this.compare_original = !this.compare_original;
                cx.notify();
            }));
        let controls = ui::row()
            .gap_3()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Position"))
            .child(horizontal)
            .child(vertical)
            .child(reset)
            .child(div().flex_1())
            .child(compare);
        ui::stack()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(colors.border)
            .child(img(strip).w_full().h(pt(70.)).object_fit(ObjectFit::Contain))
            .child(controls)
    }
}
