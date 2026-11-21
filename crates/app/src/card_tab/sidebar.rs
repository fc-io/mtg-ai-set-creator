//! The card tab's sidebar, right of the preview, as Zed's panels look: the
//! card's lints with their fixes ([`super::lints`]), the commands that
//! work on the card, each with its shortcut, and the
//! versions of its art ([`super::art_versions`]) and its template part
//! overrides ([`super::card_parts`]). A click emits a
//! [`CardCommand`], which the workspace carries out. Whether it is open is
//! shared by every card tab ([`SidebarOpen`], `⌘⇧K`); the TOML view hides it.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use crate::theme;

pub const WIDTH: Pixels = px(232.);

/// Whether card tabs show the sidebar; open by default.
pub struct SidebarOpen(pub bool);

impl Global for SidebarOpen {}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<SidebarOpen>().is_none_or(|open| open.0)
}

pub fn toggle(cx: &mut App) {
    let open = !is_open(cx);
    cx.set_global(SidebarOpen(open));
}

/// What the sidebar asks the workspace to do with the tab's card.
#[derive(Clone, Debug, PartialEq)]
pub enum CardCommand {
    ToggleView,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    ToggleSidebar,
    Duplicate,
    Rename,
    Delete,
    ExportImage,
    OpenOverview,
    /// Opens a card's file in its tab (the pick order's print preview).
    Open(std::path::PathBuf),
    /// Sends a prompt about the card to the agent.
    Ask(&'static str),
    /// Makes this version of the art (a path in the project) the one the
    /// card shows.
    UseArt(String),
    /// Prints this version of the card's art, or stops printing it.
    TogglePrintedArt(u32),
    /// Copies the card's art to its next version and uses that.
    AddArtVersion,
    /// Generates this many new versions of the card's art.
    GenerateArt(u32),
    /// Shows this version of a part override (`[parts]`).
    UsePart(String, u32),
    /// Copies a part as the card shows it to `template/cards/` to edit.
    OverridePart(String),
    /// Moves an art version or a part override (a path in the project) to
    /// the archive, fixing the cards that used it.
    DeleteFile(String),
    /// Cancels an art job, or dismisses its error.
    DropArtJob(usize),
    /// Writes the print PDF (the Pick Order tab's Print…).
    Print,
    /// Puts the file back as this history commit had it.
    RestoreVersion(String),
    /// Loads the file's text at this history commit, for the diff.
    LoadVersion(String),
    /// Lists more of the file's versions (the tab's limit went up).
    MoreHistory,
}

impl EventEmitter<CardCommand> for CardTab {}

/// The agent's quick actions: a label and the prompt it sends.
const AGENT_PROMPTS: [(&str, &str); 6] = [
    (
        "Fix lint issues",
        "Fix this card's lint issues (listed in the prompt under the open card): rewrite its \
         fields in modern Oracle templating and the card format, keeping its design. Skip \
         lints that would change what the card does, and say which.",
    ),
    (
        "Write flavor text",
        "Write flavor text for this card: one or two evocative sentences that fit its name, \
         colours and abilities. Update the card's flavor_text.",
    ),
    (
        "Suggest art prompt",
        "Suggest an art prompt for this card: a vivid, specific scene an illustrator could \
         paint, in the style of Magic art. Update the card's art_prompt.",
    ),
    (
        "Art prompt + art",
        "Write a vivid art prompt for this card that fits the set's art style, update its \
         art_prompt, then generate one version of its art (generate_art, n = 1).",
    ),
    (
        "Balance check",
        "Check this card's balance: compare its cost, stats and abilities with similar Magic \
         cards at its rarity, say whether it is too weak or too strong, and suggest a fix. \
         Don't change the file.",
    ),
    (
        "Make a variant",
        "Make a variant of this card: a new card on the same idea with a twist (another \
         colour, cost or rarity), as a new card file.",
    ),
];

impl CardTab {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let view = [
            ("Show TOML", "⌘E", CardCommand::ToggleView),
            ("Zoom in", "⌘+", CardCommand::ZoomIn),
            ("Zoom out", "⌘−", CardCommand::ZoomOut),
            ("Reset zoom", "⌘0", CardCommand::ResetZoom),
            ("Hide sidebar", "⌘⇧K", CardCommand::ToggleSidebar),
        ];
        let card = [
            ("Duplicate card", "", CardCommand::Duplicate),
            ("Rename file…", "", CardCommand::Rename),
            ("Move to Archive", "", CardCommand::Delete),
            ("Export as PNG", "", CardCommand::ExportImage),
            ("Open set overview", "⌘⇧O", CardCommand::OpenOverview),
        ];
        let agent = AGENT_PROMPTS.map(|(label, prompt)| (label, "", CardCommand::Ask(prompt)));
        div()
            .id("card-sidebar")
            .w(WIDTH)
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .pb_2()
            .bg(colors.panel_background)
            .border_l_1()
            .border_color(colors.border)
            .child(self.render_lints(cx))
            .child(self.section("View", view, cx))
            .child(self.section("Card", card, cx))
            .child(self.section("Agent", agent, cx))
            .child(self.render_art_versions(cx))
            .child(self.render_card_parts(cx))
            .child(self.render_history(cx))
    }

    fn section<const N: usize>(
        &self,
        title: &'static str,
        rows: [(&'static str, &'static str, CardCommand); N],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<N> {
        let colors = theme::colors(cx);
        div()
            .flex()
            .flex_col()
            .px_1()
            .child(section_header(title, cx))
            .children(rows.into_iter().map(|(label, keys, command)| {
                div()
                    .id(label)
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(24.))
                    .px_2()
                    .gap_2()
                    .rounded(px(4.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .active(|el| el.bg(colors.ghost_element_active))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(label))
                    .when(!keys.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child(keys),
                        )
                    })
            }))
    }
}

/// A section's title, small and muted, as Zed's panels have.
pub(super) fn section_header(title: &'static str, cx: &App) -> impl IntoElement {
    let colors = theme::colors(cx);
    div()
        .px_2()
        .pt_3()
        .pb_1()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text_muted)
        .child(title.to_uppercase())
}
