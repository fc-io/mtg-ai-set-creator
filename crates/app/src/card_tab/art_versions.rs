//! The sidebar's "Art versions": a thumbnail of every version of the
//! card's art (`card::art_versions`), the one the card uses highlighted. A
//! click makes a version the card's art; "+ Add version" makes a new one.

use card::art_versions::{self, ArtVersion};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::sidebar::{CardCommand, section_header};
use super::CardTab;
use crate::theme;

const THUMB_WIDTH: Pixels = px(96.);
/// The art box's proportions.
const THUMB_HEIGHT: Pixels = px(70.);

impl CardTab {
    /// Reads the versions of the card's art from disk again, after the card
    /// changed or files appeared in its folder.
    pub fn refresh_art_versions(&mut self, cx: &mut Context<Self>) {
        let versions = match &self.card {
            Some(card) => {
                let root = self.project.read(cx).root.clone();
                art_versions::art_versions(&root, &art_versions::card_art_path(card))
            }
            None => Vec::new(),
        };
        if versions != self.art_versions {
            self.art_versions = versions;
            cx.notify();
        }
    }

    pub(super) fn render_art_versions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let root = self.project.read(cx).root.clone();
        let current = self.card.as_ref().and_then(|card| card.art.clone());
        let thumbs = self.art_versions.iter().map(|ArtVersion { number, path }| {
            let active = current.as_deref() == Some(path.as_str());
            let command = CardCommand::UseArt(path.clone());
            let file = path.rsplit('/').next().unwrap_or(path).to_string();
            div()
                .id(SharedString::from(format!("art-version-{path}")))
                .flex()
                .flex_col()
                .gap(px(2.))
                .p(px(3.))
                .rounded(px(5.))
                .border_1()
                .border_color(if active { colors.border_focused } else { transparent_black() })
                .when(active, |el| el.bg(colors.ghost_element_selected))
                .when(!active, |el| {
                    el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer()
                })
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                .child(
                    crate::live_image::file_img(root.join(path), cx)
                        .w(THUMB_WIDTH)
                        .h(THUMB_HEIGHT)
                        .rounded(px(3.))
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .w(THUMB_WIDTH)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if active { colors.text } else { colors.text_muted })
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("v{number}")))
                        .when(active, |el| {
                            el.child(div().text_color(colors.text_placeholder).child("in use"))
                        }),
                )
                .tooltip(move |window, cx| Tooltip::new(file.clone()).build(window, cx))
        });
        div()
            .flex()
            .flex_col()
            .px_1()
            .child(section_header("Art versions", cx))
            .when(self.art_versions.is_empty(), |el| {
                el.child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No art yet"),
                )
            })
            .child(div().flex().flex_row().flex_wrap().gap(px(2.)).px_1().children(thumbs))
            .child(
                div()
                    .id("add-art-version")
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .mt_1()
                    .px_2()
                    .rounded(px(4.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text_muted)
                    .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::AddArtVersion)))
                    .child("+ Add version"),
            )
    }
}
