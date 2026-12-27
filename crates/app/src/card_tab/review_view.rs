//! A card tab's Review view, and a constructed deck's: its review thread
//! ([`card::reviews`]) oldest first, each comment with its author
//! ("@fredrik") and when, a box to write one (Enter or ⌘Enter sends,
//! Shift+Enter starts a new line) and Resolve / Reopen, which clear or set
//! the card's flag and leave a comment saying so. The workspace writes
//! the comments ([`ReviewAction`], `workspace/reviews.rs`); the thread is
//! read again whenever a comment file changes (the watcher), so synced
//! comments show as they come. The label counts the comments ("Review 3").

use crate::zoom::pt;
use card::reviews::{Author, Comment};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::history_view::ago;
use super::sidebar::CardCommand;
use super::{CardTab, CardView};
use crate::workspace::reviews::{author_or, git_user_name, home, is_own};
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
    /// The set's git user.name, who "own" comments are by when not signed
    /// in ([`author_or`]); asked again when the view opens.
    git_name: Option<Option<String>>,
    /// The thread, scrolled to the newest comment on opening and when one
    /// comes.
    scroll: ScrollHandle,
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
        if !self.has_review() {
            return;
        }
        let root = self.project.read(cx).root.clone();
        let comments = card::reviews::thread_of(&root, &self.path);
        if comments != self.review.comments {
            if comments.len() > self.review.comments.len() {
                self.review.scroll.scroll_to_bottom();
            }
            self.review.comments = comments;
            cx.notify();
        }
    }

    /// Whether the tab has a Review view: a card's, a deck's.
    pub fn has_review(&self) -> bool {
        self.is_card() || self.deck().is_some()
    }

    /// Whether its card or deck is flagged for review.
    pub fn is_flagged(&self, cx: &App) -> bool {
        match self.deck() {
            Some(deck) => deck.read(cx).is_flagged(),
            None => self.is_card() && self.card().is_some_and(card::Card::is_flagged),
        }
    }

    /// The card's comments, oldest first.
    pub fn comments(&self) -> &[Comment] {
        &self.review.comments
    }

    /// The view shows: at the newest comment, and git's user.name asked
    /// again.
    pub(super) fn review_opened(&mut self) {
        self.review.scroll.scroll_to_bottom();
        self.review.git_name = None;
    }

    /// Who the user is to the thread: the account as it is now, else the
    /// kept git user.name.
    fn review_me(&mut self, cx: &App) -> Author {
        let root = home(&self.project.read(cx).root, &self.path);
        let git_name = &mut self.review.git_name;
        author_or(cx, || git_name.get_or_insert_with(|| git_user_name(&root)).clone())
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
        let me = self.review_me(cx);
        let now = card::archive::now();
        let flagged = self.is_flagged(cx);
        let is_deck = self.deck().is_some();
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
                let first = ix == 0;
                if comment.is_system() {
                    return notice(("review-comment", ix), colors.text_muted)
                        .when(!first, |el| el.mt_3())
                        .child(format!("{} · {}", comment.text, ago(comment.time, now)))
                        .into_any_element();
                }
                let own = is_own(comment, &me);
                // A run of one author's comments: the name on the first only.
                let continues = ix > 0 && same_author(&comments[ix - 1], comment);
                let who = if own { "You".to_string() } else { comment.author() };
                div()
                    .id(("review-comment", ix))
                    // A definite width, so a bubble's 75% is of the thread's
                    // and its words wrap within it.
                    .w_full()
                    .flex()
                    .flex_col()
                    .when(own, |el| el.items_end())
                    .when(!own, |el| el.items_start())
                    .when(!first, |el| if continues { el.mt_1() } else { el.mt_3() })
                    .when(!continues, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_1p5()
                                .mb_0p5()
                                .px_1()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(colors.text_muted).child(who))
                                .child(div().text_color(colors.text_placeholder).child(ago(comment.time, now))),
                        )
                    })
                    .child(
                        div()
                            .id(("review-bubble", ix))
                            .max_w(relative(0.75))
                            .min_w_0()
                            .flex_shrink(1.)
                            .px_3()
                            .py_1p5()
                            .rounded(pt(10.))
                            .border_1()
                            .text_size(theme::TEXT_UI_SIZE)
                            .text_color(colors.text)
                            .map(|el| {
                                // Own: the agent panel's message style, edged in the accent.
                                if own {
                                    el.bg(colors.ghost_element_selected)
                                        .border_color(Hsla { a: 0.45, ..colors.border_focused })
                                } else {
                                    el.bg(colors.element_background).border_color(colors.border_variant)
                                }
                            })
                            .children(comment.text.lines().map(|line| {
                                if line.trim().is_empty() {
                                    div().h(pt(8.))
                                } else {
                                    crate::agent::mana_text::line(line, px(13.))
                                }
                            }))
                            .test_support(),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = comments.is_empty().then(|| {
            div().text_color(colors.text_placeholder).text_size(theme::TEXT_UI_SIZE).child(match is_deck {
                false => {
                    "No comments yet. The first one flags the card for review; everyone sharing the set sees the thread."
                }
                true => {
                    "No comments yet. The first one flags the deck for review; everyone sharing the collection sees the \
                     thread."
                }
            })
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
            Some(
                button("review-resolve", "Resolve")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Review(ReviewAction::Resolve))))
                    .test_support(),
            )
        } else if !comments.is_empty() {
            Some(
                button("review-reopen", "Reopen")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Review(ReviewAction::Reopen))))
                    .test_support(),
            )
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
                    .track_scroll(&self.review.scroll)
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
                    .child(div().w_full().flex().flex_col().children(rows))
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
                    .child(crate::textarea_keys::textarea(&input))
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

/// The same author, for running comments together.
fn same_author(a: &Comment, b: &Comment) -> bool {
    !a.is_system() && a.author().eq_ignore_ascii_case(&b.author())
}

/// A centered, muted line across the thread: Resolve and Reopen comments.
fn notice(id: impl Into<ElementId>, color: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .justify_center()
        .px_3()
        .py_1()
        .rounded(pt(6.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(color)
        .italic()
        .text_center()
}
