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
        let file = rel.clone().unwrap_or_else(|| "Default rarity gems".into());
        let head = ui::row().child(title(heading)).child(ui::note(file, cx));
        let mut panel = ui::panel(cx).gap_3().child(head);
        if shown.len() != symbol_preview::RARITIES.len() {
            return panel.child(
                div().text_color(c.error).child("This symbol is missing or can't be drawn. Choose another design."),
            );
        }
        let mut tiles = ui::row().gap_3();
        for ((_, name), image) in symbol_preview::RARITIES.iter().zip(shown) {
            let (w, h) = (image.size(0).width.0 as f32, image.size(0).height.0 as f32);
            let scale = (110. / w).min(88. / h);
            let large = img(image.clone()).w(pt(w * scale)).h(pt(h * scale));
            let small = img(image).w(pt(w / 8.)).h(pt(h / 8.));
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
        panel = panel.child(tiles);
        let mut actions = ui::row();
        if let Some(rel) = rel {
            let open = rel.clone();
            if !active {
                actions = actions.child(
                    ui::small_button("symbol-use", "Use on cards", cx)
                        .debug_selector(|| "symbol-use".into())
                        .border_color(c.border_focused)
                        .bg(c.ghost_element_selected)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Use(rel.clone())))),
                );
            }
            actions = actions.child(
                ui::small_button("symbol-open", "Open SVG", cx)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Open(open.clone())))),
            );
        }
        panel.child(
            actions.child(ui::note("The card’s rarity sets the color. Individual card overrides stay in place.", cx)),
        )
    }

    fn commands(&self, cx: &mut Context<Self>) -> Div {
        if card::magic_set::managed::is_original(&self.root) {
            return ui::panel(cx).child(ui::note(card::magic_set::managed::LOCKED, cx));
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
