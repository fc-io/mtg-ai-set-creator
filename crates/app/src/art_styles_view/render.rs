//! Draws an art style file's Preview: the style's parts and actions, its
//! reference images when it lists any, and the cards drawn in it.

use crate::zoom::pt;
use card::art_styles::{Origin, StyleEntry};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{ArtStylesEvent, ArtStylesView};
use crate::art_progress;
use crate::set_overview::ProgressAction;
use crate::theme;

impl ArtStylesView {
    fn button(&self, id: &'static str, label: impl Into<SharedString>, primary: bool, cx: &App) -> Stateful<Div> {
        let colors = theme::colors(cx);
        div()
            .id(id)
            .px_2()
            .py_0p5()
            .rounded(px(4.))
            .border_1()
            .border_color(if primary { colors.border_focused } else { colors.border })
            .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(label.into())
    }

    fn field(label: &'static str, text: &str, cx: &App) -> Option<Div> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return None;
        }
        let colors = theme::colors(cx);
        Some(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(label))
                .child(div().w_full().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(text)),
        )
    }

    fn render_detail(&self, entry: &StyleEntry, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let style = &entry.style;
        let id = entry.id.clone();
        let is_default = self.default_id() == Some(entry.id.as_str());
        let origin = match entry.origin {
            Origin::BuiltIn if entry.path.is_some() => "Built in (the set has an unchanged copy)",
            Origin::BuiltIn => "Built in (no file in the set)",
            Origin::Edited => "Built in, edited in this set",
            Origin::Own => "This set's own",
        };
        let references: Vec<Div> = style
            .references
            .iter()
            .map(|rel| {
                let path = card::folders::art_styles_dir(&self.root).join(rel);
                let found = path.is_file();
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .when(found, |el| {
                        el.child(crate::live_image::file_img(path.clone(), cx).w(pt(64.)).h(pt(48.)).rounded(pt(3.)))
                    })
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(if found { colors.text_muted } else { colors.error })
                            .child(if found { rel.clone() } else { format!("{rel} (missing)") }),
                    )
            })
            .collect();
        let progress = self.art_progress(cx);
        let drawing = progress.as_ref().is_some_and(|art| art.draws_in(&id));
        let strip = progress.map(|art| {
            let title = art.title(Some(&id));
            let on = |action, cx: &mut Context<Self>| cx.emit(ArtStylesEvent::Progress(action));
            art_progress::strip(cx).child(art_progress::art_rows(&art, title, true, on, cx))
        });
        let apply_label = self.apply_label(cx);
        let (all_id, apply_id, copy_id, reset_id, default_id) = (id.clone(), id.clone(), id.clone(), id.clone(), id);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(rems(1.25)).text_color(colors.text).child(entry.label().to_string()))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child(format!("art styles/{}.toml · {origin}", entry.id)),
                    ),
            )
            .children(strip)
            .when_some(entry.error.clone(), |el, error| {
                el.child(
                    div()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.error)
                        .child(format!("The set's file doesn't load ({error}); the built-in is used.")),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.button("style-default", if is_default { "The set's default" } else { "Use as set default" }, !is_default, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.make_default(&default_id, cx))),
                    )
                    .child(
                        self.button("style-duplicate", "Duplicate", false, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.duplicate(&copy_id, cx))),
                    )
                    .when(entry.origin == Origin::Edited, |el| {
                        el.child(
                            self.button("style-reset", "Reset to built-in", false, cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.reset(&reset_id, cx))),
                        )
                    }),
            )
            .children(self.workspace.as_ref().and_then(|w| w.upgrade()).map(|workspace| {
                let filters = workspace.read(cx).card_filters();
                crate::filter_bar::inset("style-filter", &filters, filters.read(cx).counts(), cx)
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(match drawing {
                        true => art_progress::running_button("style-draw-all", "Drawing…", "Cancel", cx).on_click(
                            cx.listener(|_, _, _, cx| cx.emit(ArtStylesEvent::Progress(ProgressAction::CancelArt))),
                        ),
                        false => crate::ai_gate::gate(
                            self.button("style-draw-all", "Draw all art in this style…", false, cx),
                            crate::ai_gate::Need::Image,
                            cx,
                            cx.listener(move |_, _, _, cx| cx.emit(ArtStylesEvent::DrawAll(all_id.clone()))),
                        ),
                    }.test_support())
                    .when_some(apply_label, |el, label| {
                        el.child(self.button("style-apply-filtered", label, false, cx).on_click(cx.listener(
                            move |_, _, _, cx| cx.emit(ArtStylesEvent::ApplyToFiltered(apply_id.clone())),
                        )))
                    }),
            )
            .when_some(self.message.clone(), |el, message| {
                el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(message))
            })
            .children(Self::field("Description", &style.description, cx))
            .children(Self::field("Prompt", &style.prompt, cx))
            .children(Self::field("Palette", &style.palette, cx))
            .children(Self::field("Mood", &style.mood, cx))
            .children(Self::field("Composition", &style.composition, cx))
            .children(Self::field("Avoid", &style.avoid, cx))
            .when(!references.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("Reference images (art styles/references/)"),
                        )
                        .children(references)
                        .when(!self.takes_references, |el| {
                            el.child(
                                div()
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .text_color(colors.text_placeholder)
                                    .child("The art backend in use draws from the prompt alone; Codex and OpenAI are shown the images."),
                            )
                        }),
                )
            })
            .when_some(self.cards.clone(), |el, cards| {
                el.child(crate::card_list::render(
                    "style-card",
                    "Cards in this style",
                    &cards,
                    "No cards use this style yet.",
                    ArtStylesEvent::Open,
                    cx,
                ))
            })
            .into_any_element()
    }
}

impl Render for ArtStylesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let detail = self.selected_entry().cloned().map(|entry| self.render_detail(&entry, cx));
        div()
            .id("art-style-detail")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(colors.editor_background)
            .children(detail)
    }
}
