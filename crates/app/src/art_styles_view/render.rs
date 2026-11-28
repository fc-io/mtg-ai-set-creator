//! Draws the Art Styles tab: a header with New style and Copy defaults,
//! the styles listed on the left (grouped: general, Magic's planes, the
//! set's own), and the selected style's parts and actions on the right.

use crate::zoom::pt;
use card::art_styles::{Origin, StyleEntry};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{ArtStylesEvent, ArtStylesView};
use crate::art_progress;
use crate::set_overview::ProgressAction;
use crate::theme;

/// The built-ins before this index are general styles, the rest after
/// Magic's planes (`card::art_styles` lists them in that order).
const GENERAL: usize = 10;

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

    fn badge(text: &'static str, color: Hsla) -> Div {
        div().px_1().rounded(px(3.)).border_1().border_color(color).text_color(color).child(text)
    }

    fn render_row(&self, entry: &StyleEntry, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let selected = entry.id == self.selected;
        let is_default = self.default_id() == Some(entry.id.as_str());
        let id = entry.id.clone();
        div()
            .id(SharedString::from(format!("art-style-{}", entry.id)))
            .flex()
            .flex_col()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .when(selected, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.select(&id, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(entry.label().to_string())
                    .when(is_default, |el| {
                        el.child(Self::badge("default", colors.border_focused).text_size(theme::TEXT_UI_SM_SIZE))
                    })
                    .when(entry.origin == Origin::Edited, |el| {
                        el.child(Self::badge("edited", colors.text_accent).text_size(theme::TEXT_UI_SM_SIZE))
                    })
                    .when(entry.error.is_some(), |el| {
                        el.child(Self::badge("error", colors.error).text_size(theme::TEXT_UI_SM_SIZE))
                    }),
            )
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child(entry.style.description.trim().to_string()),
            )
            .into_any_element()
    }

    fn group(&self, title: &'static str, rows: Vec<AnyElement>, cx: &App) -> Div {
        let colors = theme::colors(cx);
        div().flex().flex_col().gap_0p5().when(!rows.is_empty(), |el| {
            el.child(
                div()
                    .px_2()
                    .pt_2()
                    .pb_0p5()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(title),
            )
            .children(rows)
        })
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
            Origin::BuiltIn => "Built in (no file in the set: Edit writes one)",
            Origin::Edited => "Built in, edited in this set",
            Origin::Own => "This set's own",
        };
        let card_name = self.card.as_ref().and_then(|path| path.file_stem()).map(|s| s.to_string_lossy().into_owned());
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
        let (test_id, all_id, edit_id, copy_id, reset_id, default_id) =
            (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id);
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
                    // A style file's tab has its TOML a click away.
                    .when(!self.single, |el| {
                        el.child(
                            self.button("style-edit", "Edit TOML", false, cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.edit(&edit_id, cx))),
                        )
                    })
                    .child(
                        self.button("style-duplicate", "Duplicate", false, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.new_style(Some(&copy_id), cx))),
                    )
                    .when(entry.origin == Origin::Edited, |el| {
                        el.child(
                            self.button("style-reset", "Reset to built-in", false, cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.reset(&reset_id, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(match &card_name {
                        Some(name) => self
                            .button("style-test", format!("Draw a test image of {name}"), false, cx)
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ArtStylesEvent::DrawTest(test_id.clone()))))
                            .into_any_element(),
                        None => div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child("Open a card to draw a test image")
                            .into_any_element(),
                    })
                    .child(match drawing {
                        true => art_progress::running_button("style-draw-all", "Drawing…", "Cancel", cx).on_click(
                            cx.listener(|_, _, _, cx| cx.emit(ArtStylesEvent::Progress(ProgressAction::CancelArt))),
                        ),
                        false => self
                            .button("style-draw-all", "Draw all art in this style…", false, cx)
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ArtStylesEvent::DrawAll(all_id.clone())))),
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
            .child(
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
                    .when(references.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child("None. Add references = [\"references/x.jpg\"] to the file."),
                        )
                    })
                    .children(references)
                    .when(!style.references.is_empty() && !self.takes_references, |el| {
                        el.child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("The art backend in use draws from the prompt alone; Codex and OpenAI are shown the images."),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for ArtStylesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        if self.single {
            let detail = self.selected_entry().cloned().map(|entry| self.render_detail(&entry, cx));
            return div()
                .id("art-style-detail")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .bg(colors.editor_background)
                .children(detail)
                .into_any_element();
        }
        let builtin: Vec<&StyleEntry> = self.styles.iter().filter(|entry| entry.origin != Origin::Own).collect();
        let general: Vec<AnyElement> = builtin.iter().take(GENERAL).map(|entry| self.render_row(entry, cx)).collect();
        let planes: Vec<AnyElement> = builtin.iter().skip(GENERAL).map(|entry| self.render_row(entry, cx)).collect();
        let own: Vec<AnyElement> = self
            .styles
            .iter()
            .filter(|entry| entry.origin == Origin::Own)
            .map(|entry| self.render_row(entry, cx))
            .collect();
        let inline = self.default_id().is_none().then(|| self.set_style.trim().to_string());
        let detail = self.selected_entry().cloned().map(|entry| self.render_detail(&entry, cx));
        let edited = self.styles.iter().filter(|entry| entry.origin == Origin::Edited).count();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .h(pt(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Art Styles"))
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(format!(
                        "{} styles · {} of the set's own · {edited} edited",
                        self.styles.len(),
                        self.styles.iter().filter(|entry| entry.origin == Origin::Own).count()
                    )))
                    .child(div().flex_1())
                    .child(
                        self.button("style-from-lore", "Write one from the lore (Agent)", false, cx)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ArtStylesEvent::WriteFromLore))),
                    )
                    .child(
                        self.button("style-new", "New style", false, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.new_style(None, cx))),
                    )
                    .child(
                        self.button("style-copy-defaults", "Copy default styles into set", false, cx)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ArtStylesEvent::CopyDefaults))),
                    ),
            )
            .when_some(inline, |el, text| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_accent)
                        .child(format!("set.toml's art_style is text, not a style id, and is used as it is: “{text}”")),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .id("art-styles-list")
                            .w(pt(300.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .p_1()
                            .border_r_1()
                            .border_color(colors.border_variant)
                            .child(self.group("General", general, cx))
                            .child(self.group("Inspired by Magic's planes", planes, cx))
                            .child(self.group("This set's own", own, cx)),
                    )
                    .child(
                        div()
                            .id("art-style-detail")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(detail),
                    ),
            )
            .into_any_element()
    }
}
