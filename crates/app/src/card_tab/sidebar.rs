//! The card tab's sidebar, right of the preview, as Zed's panels look: a
//! flagged card's note ([`super::flag`]), the card's lints with their fixes ([`super::lints`]), the view's rotation
//! and side, "Suggest text for missing fields", the agent's quick
//! actions, and the
//! versions of its art ([`super::art_versions`]) and its template part
//! overrides ([`super::card_parts`]), for the face picked under "Face" on
//! a card with more faces that have art. A click emits a
//! [`CardCommand`], which the workspace carries out. Whether it is open is
//! shared by every card tab ([`SidebarOpen`], `⌘⇧K`); the TOML view hides it.

use crate::zoom::pt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use card::fresh::FreshField;

use super::CardTab;
use crate::ai_gate::Need;
use crate::theme;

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
    /// Turns the preview a quarter clockwise.
    RotateClockwise,
    /// Turns the preview a quarter counterclockwise.
    RotateCounterclockwise,
    /// Shows the other side of a double-faced card.
    Flip,
    /// Asks the agent for text for the card's missing fields
    /// ([`card::missing::missing_fields`]), in one request.
    SuggestMissing,
    /// Asks the agent for a fresh value of one field on the sidebar's
    /// face, from the card's other fields ([`card::fresh`]).
    SuggestFresh(card::fresh::FreshField),
    /// The Review view's Send, Resolve and Reopen ([`super::review_view`]).
    Review(super::review_view::ReviewAction),
    /// Opens the Review view (the sidebar's "Open thread").
    OpenReview,
    Duplicate,
    Rename,
    Delete,
    ExportImage,
    /// Opens a card's file in its tab (from a print run).
    Open(std::path::PathBuf),
    /// A button of an art style file's Preview ([`super::style_preview`]).
    ArtStyle(crate::art_styles_view::ArtStylesEvent),
    /// A keyword file's Preview renaming the keyword on the set's cards
    /// ([`crate::keywords_view::KeywordsEvent::Rename`]).
    Keyword(crate::keywords_view::KeywordsEvent),
    /// Asks for a card to replace a copy of a print run with, or to add.
    PickCard(super::CardPick),
    /// Sends a prompt about the card to the agent.
    Ask(&'static str),
    /// Fix only this finding on this card, not all lints of its kind.
    FixLint {
        id: &'static str,
        message: String,
    },
    /// Compares the card (the sidebar's face) with similar real cards from
    /// Scryfall and asks the agent for a verdict
    /// ([`crate::agent::scryfall`]).
    BalanceCheck,
    /// Makes this version of the art (a path in the project) the one the
    /// card shows.
    UseArt(String),
    /// Prints this version of the card's art, or stops printing it.
    TogglePrintedArt(u32),
    /// Copies the card's art to its next version and uses that.
    AddArtVersion,
    /// Generates this many new versions of the card's art.
    GenerateArt,
    /// One new version that takes something from an image; asks for the
    /// image and what to use it for.
    GenerateWithReference,
    /// Sets the sidebar face's `art_style` (`None`: the set's default).
    SetArtStyle(Option<String>),
    /// Shows this version of a part override (`[parts]`).
    UsePart(String, u32),
    /// Copies a part as the card shows it to `template/cards/` to edit.
    OverridePart(String),
    /// Moves an art version or a part override (a path in the project) to
    /// the archive, fixing the cards that used it.
    DeleteFile(String),
    /// Shows an art version (a path in the project) in the system's file
    /// manager.
    RevealFile(String),
    /// Adds or removes a lore page's `Agent: always` line
    /// ([`card::lore::set_always`]).
    ToggleAlwaysForAgent,
    /// Cancels an art job, or dismisses its error.
    DropArtJob(usize),
    /// Sizes the booster file's print runs for this many boosters and
    /// collates the boosters from them (the booster tab's Size runs).
    SizeRuns(u32),
    /// Opens draft setup with this print run or booster file selected.
    SimulateDraft,
    /// Puts the file back as this history commit had it.
    RestoreVersion(String),
    /// Loads the file's text at this history commit, for the diff.
    LoadVersion(String),
    /// Lists more of the file's versions (the tab's limit went up).
    MoreHistory,
    /// The tab's text changed (typed, or set): other tabs on the file show
    /// it too.
    Edited,
    /// Flag for review…: asks for a note, the thread's first comment
    /// (`card::flags`).
    Flag,
    /// Clears the card's flag.
    ClearFlag,
}

impl EventEmitter<CardCommand> for CardTab {}

/// The agent's quick actions: a label and the prompt it sends.
/// AI prompt: card-quick-actions
pub const AGENT_PROMPTS: [(&str, &str); 5] = [
    (
        "Fix lint issues",
        "Fix this card's lint issues (listed in the prompt under the open card): rewrite its \
         fields in modern Oracle templating and the card format, keeping its design. Skip \
         lints that would change what the card does, and say which.",
    ),
    (
        "Write flavor text",
        "Write flavor text for this card: one or two evocative sentences that fit its name, \
         colors and abilities. Update the card's flavor_text.",
    ),
    (
        "Suggest art prompt",
        concat!(
            "Suggest an art prompt for this card: a vivid, specific scene that describes only the \
         content (who and what is in the picture, what is happening, where, the key moment), with a \
         framing that suits it (how close, from where, where the subject looks) and not a side \
         profile by default, written in English even in a set in another language. No medium, \
         technique, palette, lighting mood, rendering, artists or \"in the style of\": the card's \
         art style (shown under the open card) is the look, and the app adds it. \
         Replace the entire art_prompt with one string, not a list. History keeps the previous text. ",
            crate::agent::prompt::lore_art!(),
        ),
    ),
    (
        "Art prompt + art",
        concat!(
            "Write a vivid art prompt for this card that describes only the content (who and what is \
         in the picture, what is happening, where, the key moment), in English even in a set in \
         another language, with no medium, technique, palette, lighting mood, rendering, artists or \
         \"in the style of\": the card's art style (shown under the open card) is the look, and the \
         app adds it. Replace the entire art_prompt with one string, not a list, then generate one \
         version of its art (generate_art, n = 1). ",
            crate::agent::prompt::lore_art!(),
        ),
    ),
    (
        "Make a variant",
        "Make a variant of this card: a new card on the same idea with a twist (another \
         color, cost or rarity), as a new card file.",
    ),
];

impl CardTab {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let flip = match (self.has_back(), self.shows_back()) {
            (true, _) if self.both_fit(cx) => {
                let label = match (self.sides_state.both, self.shows_back()) {
                    (true, _) => "Show front side only",
                    (false, false) => "Show back side",
                    (false, true) => "Show both sides",
                };
                Row::new(label, flip_keys(), CardCommand::Flip)
            }
            (true, false) => Row::new("Show back side", flip_keys(), CardCommand::Flip),
            (true, true) => Row::new("Show front side", flip_keys(), CardCommand::Flip),
            (false, _) if self.is_flip_layout() => {
                Row::disabled("Show back side", "No back side: rotate it to read the other half")
            }
            (false, _) => Row::disabled("Show back side", "No back side"),
        };
        let view = [
            Row::new("Rotate clockwise", crate::keys::label("alt-secondary-right"), CardCommand::RotateClockwise),
            Row::new(
                "Rotate counterclockwise",
                crate::keys::label("alt-secondary-left"),
                CardCommand::RotateCounterclockwise,
            ),
            flip,
        ];
        let missing = self.card.as_ref().map_or(0, |card| card::missing::missing_fields(card).len());
        let flag = self.flag_row();
        let card = [
            match missing {
                0 => Row::disabled("Suggest text for missing fields", "No missing fields").needs(Need::Text, cx),
                n => Row::new("Suggest text for missing fields", format!("({n})"), CardCommand::SuggestMissing)
                    .needs(Need::Text, cx),
            },
            self.fresh_row(FreshField::Name, cx),
            self.fresh_row(FreshField::TypeLine, cx),
            self.fresh_row(FreshField::RulesText, cx),
            self.fresh_row(FreshField::FlavorText, cx),
            self.fresh_row(FreshField::Rarity, cx),
            self.fresh_row(FreshField::ManaCost, cx),
            self.fresh_row(
                self.card
                    .as_ref()
                    .map_or(FreshField::PowerToughness, |card| FreshField::stats(card, self.sidebar_face())),
                cx,
            ),
        ];
        let [fix, flavor, art_prompt, art, variant] = AGENT_PROMPTS.map(|(label, prompt)| {
            Row::new(label, "", CardCommand::Ask(prompt))
                .needs(if prompt == AGENT_PROMPTS[3].1 { Need::Both } else { Need::Text }, cx)
        });
        let balance = Row::new("Balance check", "", CardCommand::BalanceCheck).needs(Need::Text, cx);
        let agent = [fix, flavor, art_prompt, art, balance, variant];
        frame("card-sidebar", cx)
            .track_scroll(&self.sidebar_scroll)
            .children(self.render_flag(cx))
            .child(self.render_lints(cx))
            .child(self.section("View", view, cx))
            .child(self.section_rows("Card", flag.into_iter().chain(card).collect(), cx))
            .child(self.section("Agent", agent, cx))
            .child(self.render_card_lore(cx))
            .children(self.render_face_switcher(cx))
            .child(self.render_art_versions(cx))
            .child(self.render_card_parts(cx))
            .when(!self.deleted, |el| {
                el.child(
                    archive_button(cx)
                        .tooltip(|window, cx| {
                            Tooltip::new("You can restore the card from Set ▸ Archive…").build(window, cx)
                        })
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Delete)))
                        .test_support(),
                )
            })
            .test_support()
    }

    /// "Face": a button per face with art of its own (Front / Back for a
    /// double-faced card, else the faces' names as the app lists them,
    /// [`crate::card_names`]), the one the art versions and card parts
    /// below are for selected; it follows the preview's Flip. `None` for a
    /// card with one such face.
    fn render_face_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = self.card.as_ref()?;
        let faces = self.art_faces();
        if faces.len() < 2 {
            return None;
        }
        let colors = theme::colors(cx);
        let current = self.sidebar_face();
        let sides = card.card_layout().double_faced() && faces.len() == 2;
        let names = crate::card_names::locale(&self.project.read(cx).set);
        let name = names.face_name(card, current);
        let faces: Vec<(usize, String)> = faces.into_iter().map(|ix| (ix, names.face_name(card, ix))).collect();
        let buttons = faces.into_iter().map(|(ix, name)| {
            // The English name in the tooltip too, when the button isn't.
            let english = card::face_edit::label(card, ix);
            let tip: SharedString =
                if english == name { name.clone().into() } else { format!("{name} · {english}").into() };
            let label: SharedString = match (sides, ix) {
                (true, 0) => "Front".into(),
                (true, _) => "Back".into(),
                _ => name.clone().into(),
            };
            let selected = ix == current;
            div()
                .id(("sidebar-face", ix))
                .flex_1()
                .min_w_0()
                .px_1()
                .py(pt(2.))
                .rounded(pt(4.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_center()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if selected { colors.text } else { colors.text_muted })
                .when(selected, |el| el.bg(colors.ghost_element_selected))
                .when(!selected, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.set_sidebar_face(ix, cx)))
                .child(label)
                .test_support()
        });
        Some(
            div()
                .flex()
                .flex_col()
                .px_1()
                .child(section_header("Face", cx))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(pt(2.))
                        .mx_1()
                        .p(pt(2.))
                        .rounded(pt(6.))
                        .bg(colors.element_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .children(buttons),
                )
                .child(
                    div()
                        .px_2()
                        .pt_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child(format!("Art and parts below: {name}")),
                )
                .into_any_element(),
        )
    }

    /// "Suggest name" and the like: a fresh value for `field` on the
    /// sidebar's face, grayed out where the face can't have one; a back
    /// face's name shows on the right.
    fn fresh_row(&self, field: FreshField, cx: &App) -> Row {
        let label = if field == FreshField::Counter
            && let Some(def) = self.card.as_ref().and_then(|card| card.definition(self.sidebar_face()))
            && let Some(name) = def.counter_label(&self.preview_set(cx).locale.code)
        {
            format!("Suggest {name}")
        } else {
            format!("Suggest {}", field.label())
        };
        let Some(card) = &self.card else {
            return Row::disabled(label, "The card doesn't parse").needs(Need::Text, cx);
        };
        let face = self.sidebar_face();
        if let Err(why) = field.state(card, face) {
            return Row::disabled(label, why).needs(Need::Text, cx);
        }
        let keys = match face {
            0 => String::new(),
            _ if field == FreshField::Rarity => String::new(),
            _ if card.card_layout().double_faced() => "Back".into(),
            face => format!("Face {}", face + 1),
        };
        Row::new(label, keys, CardCommand::SuggestFresh(field)).needs(Need::Text, cx)
    }

    fn section<const N: usize>(&self, title: &'static str, rows: [Row; N], cx: &mut Context<Self>) -> AnyElement {
        self.section_rows(title, Vec::from(rows), cx)
    }

    /// A section of rows under `title` (none when it is empty).
    pub(super) fn section_rows(&self, title: &'static str, rows: Vec<Row>, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let header = (!title.is_empty()).then(|| section_header(title, cx));
        div()
            .flex()
            .flex_col()
            .px_1()
            .children(header)
            .children(rows.into_iter().map(|row| {
                let Row { label, keys, command, tooltip, ai } = row;
                let enabled = command.is_some() && ai.is_none();
                command_row(label.clone(), enabled || ai.is_some(), cx)
                    .when_some(command.filter(|_| ai.is_none()), |el, command| {
                        el.hover(|el| el.bg(colors.ghost_element_hover))
                            .active(|el| el.bg(colors.ghost_element_active))
                            .cursor_pointer()
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                    })
                    .when_some(tooltip.filter(|_| ai.is_none()), |el, tooltip| {
                        el.tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                    })
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label))
                    .when_some(ai, |el, hint| crate::ai_gate::lock(el, hint).child(crate::ai_gate::mark(cx)))
                    .when(!keys.is_empty() && ai.is_none(), |el| {
                        el.child(
                            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(keys),
                        )
                    })
                    .test_support()
            }))
            .into_any_element()
    }
}

/// A row of a sidebar section: its label and keys, and the command a click
/// emits; without one it is grayed out, with `tooltip` saying why.
/// Flip's shortcut, as the sidebar's rows show it.
fn flip_keys() -> String {
    crate::keys::label("secondary-shift-f")
}

pub(super) struct Row {
    label: SharedString,
    /// Its shortcut, or the count of what it works on.
    keys: SharedString,
    command: Option<CardCommand>,
    tooltip: Option<&'static str>,
    /// Its AI is off: dimmed, marked ✦ AI, and a click opens Set Up AI
    /// ([`crate::ai_gate`]); this is the tooltip.
    ai: Option<&'static str>,
}

impl Row {
    pub(super) fn new(label: impl Into<SharedString>, keys: impl Into<SharedString>, command: CardCommand) -> Row {
        Row { label: label.into(), keys: keys.into(), command: Some(command), tooltip: None, ai: None }
    }

    pub(super) fn disabled(label: impl Into<SharedString>, tooltip: &'static str) -> Row {
        Row { label: label.into(), keys: "".into(), command: None, tooltip: Some(tooltip), ai: None }
    }

    /// Locked while the AI `need`s is off, marked ✦ AI in place of its
    /// keys or count, grayed out for another reason or not: every AI row
    /// looks the same without an AI.
    pub(super) fn needs(mut self, need: Need, cx: &App) -> Row {
        self.ai = crate::ai_gate::hint(need, cx);
        self
    }
}

/// The sidebar's column: a card's, a deck's in Constructed and an event's in
/// Limited.
pub(crate) fn frame(id: &'static str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .w(crate::workspace::resize::sidebar_width(cx))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .pb_2()
        .bg(colors.panel_background)
        .border_l_1()
        .border_color(colors.border)
}

/// The button at a sidebar's end, Move to Archive.
pub(crate) fn archive_button(cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id("archive-card")
        .flex_none()
        .mx_2()
        .mt_3()
        .py_1()
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.element_background)
        .text_center()
        .text_size(theme::TEXT_UI_SIZE)
        .text_color(colors.text)
        .cursor_pointer()
        .hover(|el| el.bg(colors.ghost_element_hover))
        .active(|el| el.bg(colors.ghost_element_active))
        .child("Move to Archive")
}

/// A row of a sidebar's section: its label, and its keys on the right.
pub(crate) fn command_row(label: SharedString, enabled: bool, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(label)
        .flex()
        .flex_row()
        .items_center()
        .h(pt(24.))
        .px_2()
        .gap_2()
        .rounded(pt(4.))
        .text_size(theme::TEXT_UI_SIZE)
        .text_color(if enabled { colors.text } else { colors.text_placeholder })
}

/// A section's title, small and muted, as Zed's panels have.
pub(crate) fn section_header(title: &'static str, cx: &App) -> impl IntoElement {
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
