//! The preview uses the same SVG and template paints as the cards.
use super::*;
use crate::zoom::pt;
use crate::{ai_gate, symbol_preview, theme, ui};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

fn title(label: &'static str) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(label)
}

impl SymbolView {
    fn size_controls(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let n = self.size();
        let step = |id: &'static str, label: &'static str, to: i64| {
            let to = to.clamp(appearance::MIN, appearance::MAX);
            ui::small_button(id, label, cx)
                .debug_selector(move || id.into())
                .min_w(pt(28.))
                .text_center()
                .when(to == n, |el| el.opacity(0.5))
                .on_click(cx.listener(move |this, _, _, cx| this.resize(to, cx)))
        };
        let size = ui::row()
            .gap_1()
            .child(step("symbol-smaller", "−", n - appearance::STEP))
            .child(div().w(pt(48.)).text_center().font_weight(FontWeight::SEMIBOLD).child(format!("{n}%")))
            .child(step("symbol-larger", "+", n + appearance::STEP));
        let shortcuts = ui::row()
            .gap_1()
            .child(step("symbol-size-75", "75%", 75))
            .child(step("symbol-size-85", "85%", 85))
            .child(step("symbol-size-100", "100%", appearance::DEFAULT));
        let reset = ui::small_button("symbol-reset", "Reset set symbol", cx)
            .debug_selector(|| "symbol-reset".into())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Edit(Change::Reset))));
        let controls = ui::row()
            .gap_3()
            .child(title(if self.selected.is_some() { "Preview size" } else { "Size on cards" }))
            .child(size)
            .child(shortcuts)
            .child(div().flex_1())
            .child(reset);
        let what = if self.root.join(set_symbol::TEMPLATE_SYMBOL).is_file() {
            if card::magic_set::scryfall_code(&self.set).is_some() {
                "the downloaded symbol"
            } else if self.set.extra.contains_key("mse") {
                "the original MSE symbol"
            } else {
                "the original symbol"
            }
        } else {
            "the default diamond"
        };
        let hint = format!("Reset restores {what} at 100%. Saved designs are kept.");
        ui::stack().gap_1().pt_2().border_t_1().border_color(c.border).child(controls).child(ui::note(hint, cx))
    }

    fn previews(&mut self, rel: Option<&str>, cx: &mut App) -> Vec<Arc<RenderImage>> {
        if let Some(rel) = rel {
            return symbol_preview::images(&self.root, &self.root.join(rel), cx);
        }
        let stamp = card_render::Template::for_set(&self.root).fingerprint;
        if let Some((old, images)) = &self.gems
            && *old == stamp
        {
            return images.clone();
        }
        let images: Vec<_> = symbol_preview::RARITIES
            .iter()
            .filter_map(|(rarity, _)| {
                card_render::set_symbol_gem_preview(&self.root, *rarity, 4.).map(symbol_preview::render_image)
            })
            .collect();
        self.gems = Some((stamp, images.clone()));
        images
    }

    fn preview(&mut self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let rel = self.selected.clone().or_else(|| self.active.clone());
        let shown = self.previews(rel.as_deref(), cx);
        let active = rel == self.active;
        let heading = if active { "On cards" } else { "Preview" };
        let file = rel.clone().unwrap_or_else(|| "Default diamond".into());
        let head = ui::row().child(title(heading)).child(ui::note(file, cx));
        let mut panel = ui::panel(cx).gap_3().child(head);
        if shown.len() != symbol_preview::RARITIES.len() {
            return panel
                .child(
                    div().text_color(c.error).child("This symbol is missing or can't be drawn. Choose another design."),
                )
                .child(self.size_controls(cx));
        }
        let factor = self.size() as f32 / 100.;
        let mut tiles = ui::row().gap_3();
        for ((_, name), image) in symbol_preview::RARITIES.iter().zip(shown) {
            let (w, h) = (image.size(0).width.0 as f32, image.size(0).height.0 as f32);
            let scale = (98. / w).min(86. / h) * factor;
            let large = img(image.clone()).w(pt(w * scale)).h(pt(h * scale));
            let small = img(image).w(pt(w * factor / 8.)).h(pt(h * factor / 8.));
            let field = div()
                .w_full()
                .h(pt(104.))
                .rounded(pt(6.))
                .bg(rgb(0xe4e5e3))
                .flex()
                .items_center()
                .justify_center()
                .child(large);
            let label = ui::row()
                .justify_center()
                .gap_1()
                .h(pt(30.))
                .child(small)
                .child(div().text_size(theme::TEXT_UI_SM_SIZE).child(*name));
            tiles = tiles.child(ui::stack().flex_1().min_w(pt(118.)).gap_1().child(field).child(label));
        }
        panel = panel.child(tiles).child(self.size_controls(cx));
        let mut actions = ui::row();
        if let Some(rel) = rel {
            let open = rel.clone();
            if !active {
                let size = self.preview_size;
                actions =
                    actions.child(
                        ui::small_button("symbol-use", "Use on cards", cx)
                            .debug_selector(|| "symbol-use".into())
                            .border_color(c.border_focused)
                            .bg(c.ghost_element_selected)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(Event::Edit(Change::Use { rel: rel.clone(), size }))
                            })),
                    );
            }
            actions = actions.child(
                ui::small_button("symbol-open", "Open SVG", cx)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Open(open.clone())))),
            );
        }
        panel = panel.child(
            actions.child(ui::note("The card’s rarity sets the color. Individual card overrides stay in place.", cx)),
        );
        if let Some((message, error)) = &self.message {
            panel = panel.child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if *error { c.error } else { c.text_accent })
                    .child(message.clone()),
            );
        }
        panel
    }

    fn commands(&self, cx: &mut Context<Self>) -> Div {
        if card::magic_set::managed::is_original(&self.root) {
            return ui::panel(cx).child(ui::note(
                "Size and reset apply only on this computer. Duplicate the set to create or import designs.",
                cx,
            ));
        }
        let c = theme::colors(cx);
        let mut panel = ui::panel(cx).gap_3().child(title("Commands"));
        if self.pending.is_some() {
            return panel.child(ui::row().child("Preparing symbol…").child(
                ui::small_button("symbol-cancel", "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.pending = None;
                    this.message = Some(("Canceled. No symbol was changed.".into(), false));
                    cx.notify();
                })),
            ));
        }
        let generate = ui::small_button("symbol-generate", "✦ Generate symbol", cx)
            .debug_selector(|| "symbol-generate".into())
            .border_color(c.border_focused);
        let generate =
            ai_gate::gate(generate, ai_gate::Need::Image, cx, cx.listener(|this, _, _, cx| this.request(cx)));
        let local = ui::small_button("symbol-local", "New geometric design", cx)
            .debug_selector(|| "symbol-local".into())
            .on_click(cx.listener(|this, _, _, cx| this.local(cx)));
        let import = ui::small_button("symbol-import", "Import symbol…", cx)
            .debug_selector(|| "symbol-import".into())
            .on_click(cx.listener(|this, _, _, cx| this.import(cx)));
        let magic = ui::small_button("symbol-magic", "Get Magic symbol", cx)
            .debug_selector(|| "symbol-magic".into())
            .on_click(cx.listener(|this, _, _, cx| this.magic(cx)));
        let backend = cx.try_global::<crate::card_tab::ArtBackendName>().map(|n| n.0.to_string());
        let hint = match backend.filter(|s| s != crate::art::placeholder::NAME) {
            Some(name) => format!("Generate one image with {name}, or make a geometric design offline."),
            None => "Connect an image generator for custom designs, or make a geometric design offline.".into(),
        };
        panel = panel
            .child(
                ui::row()
                    .child(div().flex_1().min_w(pt(185.)).child(Input::new(&self.idea)))
                    .child(generate)
                    .child(local),
            )
            .child(ui::note(hint, cx))
            .child(
                ui::row()
                    .pt_2()
                    .border_t_1()
                    .border_color(c.border)
                    .child(div().w(pt(90.)).child(Input::new(&self.code)))
                    .child(magic)
                    .child(ui::note("Look up the set code on Scryfall.", cx)),
            )
            .child(
                ui::row()
                    .child(import)
                    .child(ui::note("SVG, MSE symbol or set, or a dark image on white or transparent.", cx)),
            );
        panel
    }

    fn versions(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let mut panel = ui::panel(cx).child(title("Saved designs"));
        let mut choices = ui::row();
        let mut files = self.files.clone();
        if let Some(active) = &self.active
            && !files.contains(active)
        {
            files.insert(0, active.clone());
        }
        if files.is_empty() {
            return panel.child(ui::note(
                "New designs appear here. They won't replace the symbol on your cards until you choose one.",
                cx,
            ));
        }
        if self.active.is_none() {
            choices = choices.child(ui::small_button("symbol-default", "✓ Default gems", cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.selected = None;
                    this.preview_size = None;
                    this.message = None;
                    cx.notify();
                },
            )));
        }
        for (ix, rel) in files.into_iter().enumerate() {
            let active = self.active.as_ref() == Some(&rel);
            let selected = self.selected.as_ref().or(self.active.as_ref()) == Some(&rel);
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            let label = if active { format!("✓ {name}") } else { name.to_owned() };
            let selector = format!("symbol-version {name}");
            let button = ui::small_button(("symbol-version", ix), label, cx)
                .debug_selector(move || selector.clone())
                .when(selected, |el| el.border_color(c.border_focused).text_color(c.text_accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = (!active).then(|| rel.clone());
                    this.preview_size = None;
                    this.message = None;
                    cx.notify();
                }));
            choices = choices.child(button);
        }
        panel = panel.child(choices);
        panel.child(ui::note("Select a file to preview it. ✓ marks the symbol in use.", cx))
    }
}

impl Render for SymbolView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let content = ui::stack()
            .gap_4()
            .max_w(pt(1000.))
            .p_6()
            .child(ui::page_heading("Set symbol overview", self.set.name.clone(), cx))
            .child(self.preview(cx))
            .child(self.commands(cx))
            .when(!card::magic_set::managed::is_original(&self.root), |el| el.child(self.versions(cx)));
        div()
            .id("set-symbol-page")
            .debug_selector(|| "set-symbol-page".into())
            .size_full()
            .overflow_y_scroll()
            .bg(c.editor_background)
            .text_color(c.text)
            .text_size(theme::TEXT_UI_SIZE)
            .child(content)
    }
}
