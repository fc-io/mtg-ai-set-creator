//! The panel's header: "Agent", Chats and + New chat at the left, the
//! model and its effort at the right. The panel gets narrow (its dock is
//! dragged down to `resize::MIN_WIDTH`) and model names get long, so the
//! row is laid out for the width it has: the model's name is cut first
//! (whole in its tooltip), down to [`MODEL_MIN`], then the rest gives way
//! one [`Level`] at a time.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::AgentPanel;
use super::chats::thinking;
use crate::theme;

/// How far the model's button is cut before "+ New chat" gives way.
const MODEL_MIN: Pixels = px(84.);
/// And how far before "Chats" does, and the carets.
const MODEL_MIN_NARROW: Pixels = px(56.);
/// Between the left and the right group, at the least.
const GROUP_GAP: Pixels = px(8.);
/// Between the parts at the right (`gap_1`, in rems, never more).
const GAP: Pixels = px(4.);
const DOT: Pixels = px(6.);

/// What has given way, each level with the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Level {
    /// Everything shows.
    Full,
    /// "+ New chat" is "+".
    ShortNewChat,
    /// "2 thinking…" is "2…".
    ShortNote,
    /// "Agent" and the dot are gone.
    NoTitle,
    /// "Chats ▾" is an icon.
    ChatsIcon,
    /// The model and effort have no carets, and share what is left.
    NoCarets,
}

const LEVELS: [Level; 6] =
    [Level::Full, Level::ShortNewChat, Level::ShortNote, Level::NoTitle, Level::ChatsIcon, Level::NoCarets];

/// A menu's button at the right, at most `max` wide (its text is cut).
pub(super) fn menu_button(id: &'static str, label: String, caret: bool, max: Option<Pixels>) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .label(label)
        .ghost()
        .xsmall()
        .dropdown_caret(caret)
        .when_some(max, |button, max| button.max_w(max))
}

/// The model's and the effort's widths in `room`, given what they'd take:
/// the effort stays whole while the model gets as much as it does.
fn share(room: Pixels, model: Pixels, effort: Pixels) -> (Pixels, Pixels) {
    let room = room.max(px(0.));
    let model = model.min((room - effort).max(room / 2.));
    (model, effort.min(room - model))
}

impl AgentPanel {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let panel = cx.entity();
        div()
            .debug_selector(|| "agent-header".into())
            .flex_none()
            .h(px(32.))
            .px_3()
            .border_b_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(
                // Drawn once the width is known, so no frame shows it wrong.
                canvas(
                    move |bounds, window, cx| {
                        let mut row = panel.update(cx, |this, cx| this.fit_header(bounds.size.width, window, cx));
                        row.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
                        row
                    },
                    |_, mut row, window, cx| row.paint(window, cx),
                )
                .size_full(),
            )
    }

    /// The header's row, `width` wide.
    fn fit_header(&self, width: Pixels, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let natural = |element: AnyElement, window: &mut Window, cx: &mut Context<Self>| {
            let mut element = element;
            element
                .layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx)
                .width
                .ceil()
        };
        let (model_label, effort_label) = (self.model_label(), self.effort_label());
        let mut level = Level::Full;
        let (mut model, mut effort) = (px(0.), px(0.));
        let (mut model_max, mut effort_max) = (px(0.), px(0.));
        for next in LEVELS {
            level = next;
            let caret = level < Level::NoCarets;
            let left = natural(self.header_left(level, cx).into_any_element(), window, cx);
            let button = menu_button("agent-model", model_label.clone(), caret, None);
            model = natural(button.into_any_element(), window, cx);
            let mut room = width - left - GROUP_GAP;
            if level < Level::NoTitle {
                room -= DOT + GAP;
            }
            if let Some(label) = &effort_label {
                let button = menu_button("agent-effort", label.clone(), caret, None);
                effort = natural(button.into_any_element(), window, cx);
                room -= GAP;
            }
            (model_max, effort_max) = share(room, model, effort);
            let min = if level < Level::NoTitle { MODEL_MIN } else { MODEL_MIN_NARROW };
            if model.min(min) + effort <= room {
                break;
            }
        }
        let caret = level < Level::NoCarets;
        let cut = |max: Pixels, whole: Pixels| (max < whole).then_some(max);
        let colors = theme::colors(cx);
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(self.header_left(level, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .text_color(colors.text_placeholder)
                    .when(level < Level::NoTitle, |el| {
                        el.child(div().flex_none().size(DOT).rounded_full().bg(colors.border_focused))
                    })
                    .child(self.render_model_menu(model_label, caret, cut(model_max, model), cx))
                    .children(
                        effort_label
                            .and_then(|label| self.render_effort_menu(label, caret, cut(effort_max, effort), cx)),
                    ),
            )
            .into_any_element()
    }

    /// "Agent", Chats and New chat.
    fn header_left(&self, level: Level, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let row = || div().flex().flex_row().flex_none().items_center().whitespace_nowrap();
        row()
            .gap_1()
            .when(level < Level::NoTitle, |el| {
                el.child(div().debug_selector(|| "agent-title".into()).text_color(colors.text).child("Agent"))
            })
            .child(row().gap_0p5().child(self.chats_button(level, cx)).child(self.new_chat_button(level, cx)))
    }

    fn chats_button(&self, level: Level, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let open = self.chat_list.is_some();
        // Other chats waiting for an answer, or with one not read yet.
        let running = self.background.iter().filter(|chat| chat.run.is_some()).count();
        let note = match (running, self.unread.len()) {
            (0, 0) => None,
            (0, _) => Some(div().text_color(colors.border_focused).child("●")),
            _ if self.background.iter().any(|chat| chat.needs_approval()) => {
                Some(div().debug_selector(|| "agent-chats-approval".into()).text_color(colors.text_accent).child("!"))
            }
            (n, _) if level >= Level::ShortNote => {
                Some(div().text_color(colors.text_placeholder).child(format!("{n}…")))
            }
            (n, _) => Some(thinking(Some(n), self.dots).text_color(colors.text_placeholder)),
        };
        header_button("agent-chats", cx)
            .map(|el| {
                if level < Level::ChatsIcon {
                    return el.child(if open { "Chats ▴" } else { "Chats ▾" });
                }
                let icon = svg().path(gpui_kit::assets::IconName::MessagesSquare.path());
                el.child(icon.flex_none().size(px(13.)).text_color(colors.text_muted))
                    .when(open, |el| el.bg(colors.ghost_element_selected))
                    .tooltip(|window, cx| Tooltip::new("Chats").build(window, cx))
            })
            .children(note)
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .on_click(cx.listener(|this, _, _, cx| this.toggle_chat_list(cx)))
    }

    fn new_chat_button(&self, level: Level, cx: &mut Context<Self>) -> Stateful<Div> {
        let short = level >= Level::ShortNewChat;
        header_button("agent-new-chat", cx)
            .child(if short { "+" } else { "+ New chat" })
            .when(short, |el| el.tooltip(|window, cx| Tooltip::new("New chat").build(window, cx)))
            .on_click(cx.listener(|this, _, _, cx| this.new_chat(cx)))
    }
}

fn header_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .text_color(colors.text_muted)
        .cursor_pointer()
        .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
}

#[cfg(test)]
mod tests {
    use super::share;
    use gpui_kit::px;

    #[test]
    fn the_model_is_cut_before_the_effort() {
        assert_eq!(share(px(200.), px(120.), px(50.)), (px(120.), px(50.)));
        assert_eq!(share(px(130.), px(120.), px(50.)), (px(80.), px(50.)));
        assert_eq!(share(px(60.), px(120.), px(50.)), (px(30.), px(30.)));
        assert_eq!(share(px(60.), px(20.), px(50.)), (px(20.), px(40.)));
        assert_eq!(share(px(-5.), px(20.), px(50.)), (px(0.), px(0.)));
    }
}
