//! Draws the Create New Art Style page: a name and Create for a blank
//! style, then every style with Duplicate (grouped: the set's own,
//! general, Magic's planes).

use crate::zoom::pt;
use card::art_styles::{Origin, StyleEntry};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{ArtStyleCreator, ArtStyleCreatorEvent, CREATE, DUPLICATE, FROM_LORE};
use crate::theme;

/// The built-ins before this index are general styles, the rest after
/// Magic's planes (`card::art_styles` lists them in that order).
const GENERAL: usize = 10;

impl ArtStyleCreator {
    fn button(&self, id: impl Into<ElementId>, label: &'static str, primary: bool, cx: &App) -> Stateful<Div> {
        let colors = theme::colors(cx);
        div()
            .id(id)
            .flex_none()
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
            .child(label)
    }

    fn heading(text: &'static str, cx: &App) -> Div {
        div().text_size(theme::TEXT_UI_SIZE).text_color(theme::colors(cx).text).child(text)
    }

    fn render_row(&self, entry: &StyleEntry, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let id = entry.id.clone();
        let file = entry.path.clone();
        let edited = entry.origin == Origin::Edited;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .child(
                div()
                    .id(SharedString::from(format!("art-style-{}", entry.id)))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    // A style with a file in the set opens it, to read or edit there.
                    .when_some(file, |el, file| {
                        el.cursor_pointer()
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ArtStyleCreatorEvent::Open(file.clone()))))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .text_size(theme::TEXT_UI_SIZE)
                            .text_color(colors.text)
                            .child(entry.label().to_string())
                            .child(
                                div()
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .text_color(colors.text_placeholder)
                                    .child(if edited { format!("{} · edited", entry.id) } else { entry.id.clone() }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .truncate()
                            .child(entry.style.description.trim().to_string()),
                    ),
            )
            .child(
                self.button(SharedString::from(format!("duplicate-{}", entry.id)), DUPLICATE, false, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.duplicate(&id, cx))),
            )
            .into_any_element()
    }

    fn group(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> Div {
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

    fn render_blank(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let typed = self.typed(cx);
        let preview = match typed.is_empty() {
            true => "Type a name; the file is art styles/<id>.toml".to_string(),
            false => format!("art styles/{}.toml", card::art_styles::free_id(&self.root, &typed)),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::heading("A blank style", cx))
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child("Every field, empty and explained, opened on its TOML to fill in."),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child("Name"))
                    .child(div().w(pt(260.)).children(self.name.as_ref().map(|name| Input::new(name).small())))
                    .child(
                        self.button("style-create", CREATE, !typed.is_empty(), cx)
                            .when(typed.is_empty(), |el| el.opacity(0.5).cursor_default())
                            .on_click(cx.listener(|this, _, _, cx| {
                                let name = this.typed(cx);
                                if !name.is_empty() {
                                    this.create(&name, cx);
                                }
                            })),
                    ),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(preview))
            .when_some(self.message.clone(), |el, message| {
                el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(message))
            })
    }
}

impl Render for ArtStyleCreator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_input(window, cx);
        let colors = theme::colors(cx);
        let builtin: Vec<StyleEntry> =
            self.styles.iter().filter(|entry| entry.origin != Origin::Own).cloned().collect();
        let own: Vec<StyleEntry> = self.styles.iter().filter(|entry| entry.origin == Origin::Own).cloned().collect();
        let own: Vec<AnyElement> = own.iter().map(|entry| self.render_row(entry, cx)).collect();
        let general: Vec<AnyElement> = builtin.iter().take(GENERAL).map(|entry| self.render_row(entry, cx)).collect();
        let planes: Vec<AnyElement> = builtin.iter().skip(GENERAL).map(|entry| self.render_row(entry, cx)).collect();
        let blank = self.render_blank(cx);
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
                    .child(Self::heading("Create New Art Style", cx))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child("New files only: edit a style by opening its file"),
                    )
                    .child(div().flex_1())
                    .child(
                        self.button("style-from-lore", FROM_LORE, false, cx)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ArtStyleCreatorEvent::WriteFromLore))),
                    ),
            )
            .child(
                div().id("art-style-creator").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.scroll).child(
                    div().max_w(pt(720.)).flex().flex_col().gap_4().p_4().child(blank).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Self::heading("A copy of a style", cx))
                            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(
                                "Duplicate writes a new file beside the style, named \"<Name> copy\"; \
                                             the style itself stays as it is.",
                            ))
                            .child(Self::group("This set's own", own, cx))
                            .child(Self::group("General", general, cx))
                            .child(Self::group("Inspired by Magic's planes", planes, cx)),
                    ),
                ),
            )
    }
}
