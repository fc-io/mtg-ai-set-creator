//! The sidebar's "Card parts": the card's template part overrides
//! (`template/cards/<part>-<Card Name>[-N].<ext>`, `card::card_parts`),
//! one row per part with a thumbnail of each version, the one the card
//! shows highlighted. A click on a version shows it (the card's
//! `[parts]`); "+ Override part…" lists the parts the card draws that have
//! no override yet, and a click on one copies the part as the card shows
//! it into `template/cards/` to edit. A tile's × deletes that version,
//! after the same question as an art version's.

use card::card_parts::{self, PartIndex};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::sidebar::{CardCommand, section_header};
use crate::theme;

const THUMB: Pixels = px(44.);

/// One overridden part of the card, for the sidebar.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    pub part: String,
    /// Each version's number and path (relative to the project).
    pub versions: Vec<(u32, String)>,
    pub shown: Option<u32>,
}

/// The card's overridden parts and the parts it could override.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartsState {
    pub rows: Vec<PartRow>,
    pub available: Vec<String>,
    /// Whether "+ Override part…" is open.
    pub menu_open: bool,
}

impl CardTab {
    /// Reads the card's part overrides from disk again (with its art
    /// versions).
    pub(super) fn refresh_parts(&mut self, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        let (rows, available) = match &self.card {
            Some(card) => {
                let index = PartIndex::scan(&root);
                let rows: Vec<PartRow> = index
                    .for_card(card)
                    .into_iter()
                    .map(|(part, versions)| PartRow {
                        shown: card_parts::shown_number(card, &part, &versions),
                        versions: versions.iter().map(|file| (file.number, file.path.clone())).collect(),
                        part,
                    })
                    .collect();
                let available = card_render::parts::available(card, &root)
                    .into_iter()
                    .filter(|part| rows.iter().all(|row| &row.part != part))
                    .collect();
                (rows, available)
            }
            None => (Vec::new(), Vec::new()),
        };
        if rows != self.parts.rows || available != self.parts.available {
            self.parts.rows = rows;
            self.parts.available = available;
            cx.notify();
        }
    }

    fn render_part_row(&self, row: &PartRow, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let root = self.project.read(cx).root.clone();
        let confirm = self.delete_confirm(row.versions.iter().map(|(_, path)| path.as_str()), cx);
        let tiles = row.versions.iter().map(|(number, path)| {
            let (number, active) = (*number, row.shown == Some(*number));
            let command = CardCommand::UsePart(row.part.clone(), number);
            let file: SharedString = path.rsplit('/').next().unwrap_or(path).to_string().into();
            let label: SharedString = format!("{} v{number}", row.part).into();
            div()
                .id(SharedString::from(format!("part-{path}")))
                .group("part-tile")
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(1.))
                .p(px(2.))
                .rounded(px(4.))
                .border_1()
                .border_color(if active { colors.border_focused } else { transparent_black() })
                .when(active, |el| el.bg(colors.ghost_element_selected))
                .when(!active, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                .child(
                    crate::live_image::file_img(root.join(path), cx)
                        .size(THUMB)
                        .rounded(px(3.))
                        .bg(colors.element_background)
                        .object_fit(ObjectFit::Contain),
                )
                .child(
                    div()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if active { colors.text } else { colors.text_muted })
                        .child(format!("v{number}")),
                )
                .child(self.delete_button("part-tile", path, label, cx))
                .tooltip(move |window, cx| Tooltip::new(file.clone()).build(window, cx))
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .px_1()
            .pb_1()
            .child(
                div()
                    .px_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(row.part.clone()),
            )
            .child(div().flex().flex_row().flex_wrap().gap(px(2.)).children(tiles))
            .children(confirm)
            .into_any_element()
    }

    pub(super) fn render_card_parts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let rows: Vec<AnyElement> = self.parts.rows.iter().map(|row| self.render_part_row(row, cx)).collect();
        let open = self.parts.menu_open;
        let menu = open.then(|| {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(2.))
                .px_2()
                .pb_1()
                .children(self.parts.available.iter().map(|part| {
                    let command = CardCommand::OverridePart(part.clone());
                    let hint = part_hint(part);
                    div()
                        .id(SharedString::from(format!("override-{part}")))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(colors.border)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |tab, _, _, cx| {
                            tab.parts.menu_open = false;
                            cx.emit(command.clone());
                        }))
                        .child(part.clone())
                        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                }))
        });
        div()
            .flex()
            .flex_col()
            .px_1()
            .child(section_header("Card parts", cx))
            .when(self.parts.rows.is_empty(), |el| {
                el.child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("The set's template, no overrides"),
                )
            })
            .children(rows)
            .child(
                div()
                    .id("override-part")
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px_2()
                    .rounded(px(4.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text_muted)
                    .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|tab, _, _, cx| {
                        tab.parts.menu_open = !tab.parts.menu_open;
                        cx.notify();
                    }))
                    .child(if open { "− Override part…" } else { "+ Override part…" }),
            )
            .children(menu)
    }
}

/// What `part` is, for its tooltip.
fn part_hint(part: &str) -> SharedString {
    if let Some(code) = part.strip_prefix("mana-") {
        return format!("the {{{}}} symbol on this card", code.to_uppercase()).into();
    }
    card_parts::PART_KEYWORDS
        .iter()
        .find(|(keyword, _)| *keyword == part)
        .map_or_else(|| part.to_string(), |(_, hint)| hint.to_string())
        .into()
}
