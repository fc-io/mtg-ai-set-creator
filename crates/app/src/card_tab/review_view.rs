//! A card tab's Review view: the card's review thread
//! ([`card::reviews`]) oldest first, each comment with its author
//! ("@fredrik") and when, a box to write one (Enter or ⌘Enter sends,
//! Shift+Enter starts a new line) and Resolve / Reopen, which clear or set
//! the card's flag and leave a comment saying so. The workspace writes
//! the comments ([`ReviewAction`], `workspace/reviews.rs`); the thread is
//! read again whenever a comment file changes (the watcher), so synced
//! comments show as they come. The label counts the comments ("Review 3").

use crate::zoom::pt;
use card::reviews::Comment;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::history_view::ago;
use super::sidebar::CardCommand;
use super::{CardTab, CardView};
use crate::{icons, theme};

/// What the Review view asks the workspace to do.
#[derive(Clone, Debug, PartialEq)]
pub enum ReviewAction {
    /// Write this comment (flagging the card if it isn't).
    Send(String),
    /// Clear the flag, with a "resolved" comment.
    Resolve,
    /// Flag the card again, with a "reopened" comment.
    Reopen,
}

#[derive(Default)]
pub struct ReviewState {
    /// The card's comments, oldest first.
    pub comments: Vec<Comment>,
    /// The comment box, made the first time the view shows.
    input: Option<Entity<TextareaState>>,
    _subscription: Option<Subscription>,
}

/// "Review 3", or "Review" with none.
pub fn label(comments: usize) -> SharedString {
    if comments == 0 { "Review".into() } else { format!("Review {comments}").into() }
}

impl CardTab {
    /// Reads the card's thread again (after a comment file changed, or the
    /// card moved).
    pub fn refresh_review(&mut self, cx: &mut Context<Self>) {
        if !self.is_card() {
            return;
        }
        let root = self.project.read(cx).root.clone();
        let comments = card::reviews::thread_of(&root, &self.path);
        if comments != self.review.comments {
            self.review.comments = comments;
            cx.notify();
        }
    }

    /// The card's comments, oldest first.
    pub fn comments(&self) -> &[Comment] {
        &self.review.comments
    }

    /// The comment box, made if it isn't yet.
    pub fn review_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some(input) = &self.review.input {
            return input.clone();
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write a comment… (Enter sends, Shift+Enter for a new line)")
                .submit_on_enter(true)
                .auto_grow(2, 8)
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.send_comment(window, cx);
            }
        });
        self.review.input = Some(input.clone());
        self.review._subscription = Some(subscription);
        input
    }

    /// Sends the box's text as a comment and empties it.
    pub fn send_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.review.input.clone() else { return };
        let text = input.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        input.update(cx, |input, cx| input.set_value("", window, cx));
        cx.emit(CardCommand::Review(ReviewAction::Send(text)));
    }

    /// Shows the Review view with the comment box focused.
    pub fn show_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view(CardView::Review, window, cx);
        let input = self.review_input(window, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn render_review_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let input = self.review_input(window, cx);
        let now = card::archive::now();
        let flagged = self.card.as_ref().is_some_and(|card| card.is_flagged());
        let note = self.card.as_ref().and_then(|card| card.flag_note()).map(str::to_string);
        let amber: Hsla = rgb(icons::FLAG_COLOR).into();
        let comments = &self.review.comments;
        let state = match (flagged, comments.is_empty()) {
            (true, _) => "Open",
            (false, false) => "Resolved",
            (false, true) => "No thread yet",
        };
        let rows: Vec<AnyElement> = comments
            .iter()
            .enumerate()
            .map(|(ix, comment)| {
                let system = comment.is_system();
                div()
                    .id(("review-comment", ix))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .px_3()
                    .py_2()
                    .rounded(pt(6.))
                    .when(!system, |el| el.bg(colors.element_background).border_1().border_color(colors.border_variant))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .child(
                                div().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(comment.author()),
                            )
                            .child(div().text_color(colors.text_placeholder).child(ago(comment.time, now))),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SIZE)
                            .text_color(if system { colors.text_muted } else { colors.text })
                            .when(system, |el| el.italic())
                            .children(comment.text.lines().map(|line| {
                                if line.trim().is_empty() {
                                    div().h(pt(8.))
                                } else {
                                    crate::agent::mana_text::line(line, px(13.))
                                }
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = comments.is_empty().then(|| {
            div().text_color(colors.text_placeholder).text_size(theme::TEXT_UI_SIZE).child(
                "No comments yet. The first one flags the card for review; everyone sharing the set sees the thread.",
            )
        });
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let toggle = if flagged {
            Some(button("review-resolve", "Resolve").on_click(cx.listener(|_, _, _, cx| {
                cx.emit(CardCommand::Review(ReviewAction::Resolve));
            })))
        } else if !comments.is_empty() {
            Some(button("review-reopen", "Reopen").on_click(cx.listener(|_, _, _, cx| {
                cx.emit(CardCommand::Review(ReviewAction::Reopen));
            })))
        } else {
            None
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(
                div()
                    .id("review-thread")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .child(icons::flag(px(12.)))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if flagged { amber } else { colors.text_muted })
                                    .child(format!("REVIEW · {}", state.to_uppercase())),
                            )
                            .child(div().text_color(colors.text_placeholder).child(match comments.len() {
                                1 => "1 comment".to_string(),
                                n => format!("{n} comments"),
                            })),
                    )
                    .when_some(note, |el, note| {
                        el.child(
                            div()
                                .px_3()
                                .py_1p5()
                                .rounded(pt(6.))
                                .border_1()
                                .border_color(Hsla { a: 0.5, ..amber })
                                .bg(Hsla { a: 0.1, ..amber })
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text)
                                .child(format!("Flag note: {note}")),
                        )
                    })
                    .children(rows)
                    .children(empty),
            )
            .child(
                div()
                    .p_2()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(Textarea::new(&input))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(colors.text_placeholder)
                                    .child(format!("Enter or {} sends", crate::keys::label("secondary-enter"))),
                            )
                            .children(toggle)
                            .child(
                                button("review-send", "Send")
                                    .on_click(cx.listener(|this, _, window, cx| this.send_comment(window, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }
}
