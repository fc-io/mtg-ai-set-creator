//! Continue. An answer to a request bigger than one answer may make (more
//! than [`actions::MAX_WRITES`] cards, …) says what is left in its
//! `"more"`, or asks for more than a reply's caps let through (its
//! overflow, [`actions::batch`]). Either way it shows what is left and a
//! **Continue** button. Continue brings the next batch of the overflow in
//! without asking the model again; when only the note is left, it asks the
//! model for the next batch, sending the request that started it in full,
//! the note and what was made for it so far, waiting for review too
//! ([`prompt::continue_request`]). The chat shows that as "Continue". It
//! goes on until nothing is left; a message the user writes ends it.

use std::path::Path;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message, run};
use crate::agent::review::{self, ReviewAction, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::{Role, actions, prompt, threads};
use crate::theme;

/// What Continue's message shows in the chat.
const SHOWN: &str = "Continue";

/// The message whose Continue shows: the latest answer with something
/// left that Continue hasn't carried on, as long as the user wrote
/// nothing since (only Continues follow it).
pub(super) fn continue_target(messages: &[Message]) -> Option<usize> {
    for (ix, message) in messages.iter().enumerate().rev() {
        match message.role {
            Role::User if !message.continuing => return None,
            Role::Agent => {
                if let Some(rest) = &message.rest {
                    return (!rest.continued).then_some(ix);
                }
            }
            _ => {}
        }
    }
    None
}

/// The user's message that started the request answer `ix` is part of:
/// the last one before it that isn't a Continue.
fn request_start(messages: &[Message], ix: usize) -> Option<usize> {
    let before = &messages[..ix.min(messages.len())];
    before.iter().rposition(|message| message.role == Role::User && !message.continuing)
}

/// The message Continue under answer `ix` sends to the model: the
/// request that started it, as it was sent, the answer's note of what is
/// left and what was made for it so far.
pub(super) fn continue_message(messages: &[Message], ix: usize, root: &Path) -> String {
    let start = request_start(messages, ix);
    let request = start.map(|start| &messages[start]);
    let request = request.map(|request| request.sent.clone().unwrap_or_else(|| request.text.to_string()));
    let more = messages.get(ix).and_then(|message| message.rest.as_ref()).map_or("", |rest| rest.more.as_str());
    let made = made_for(messages, start.unwrap_or(0), ix, root);
    prompt::continue_request(&request.unwrap_or_default(), more, &made)
}

/// What the answers after message `start` (the request), up to `ix`,
/// made for it: a line per item of their review lists, with its file and
/// whether it waits, was accepted or rejected, else per chip of what they
/// changed directly.
pub(super) fn made_for(messages: &[Message], start: usize, ix: usize, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let answers = messages.iter().take(ix + 1).skip(start + 1).filter(|message| message.role == Role::Agent);
    for message in answers {
        if !message.review.is_empty() {
            for item in &message.review {
                let status = match item.status {
                    ReviewStatus::Pending => "waiting for review",
                    ReviewStatus::Accepted if message.undone => "accepted, then undone",
                    ReviewStatus::Accepted => "accepted",
                    ReviewStatus::Rejected => "rejected by the user",
                };
                let what = item.kind.label().to_lowercase();
                out.push(format!("{} ({}): {what}, {status}", item.title, item_file(item, root)));
            }
            continue;
        }
        for applied in &message.applied {
            let what = match applied.verb {
                "Created" => "created",
                "Updated" => "updated",
                "Generating art for" => "art asked for",
                _ => continue,
            };
            let undone = if message.undone { ", then undone" } else { "" };
            let file = applied.path.strip_prefix(root).unwrap_or(&applied.path).to_string_lossy();
            let card = std::fs::read_to_string(&applied.path).ok().and_then(|text| card::Card::from_toml(&text).ok());
            out.push(match card {
                Some(card) => format!("{} ({file}): {what}{undone}", card.full_name()),
                None => format!("{file}: {what}{undone}"),
            });
        }
    }
    out
}

/// A review item's file; for a new card, the one it gets after its name.
fn item_file(item: &ReviewItem, root: &Path) -> String {
    if !item.file.is_empty() || item.kind != ReviewKind::Create {
        return item.file.clone();
    }
    let name = item.actions.iter().find_map(|action| match action {
        ReviewAction::Create { toml } => card::Card::from_toml(toml).ok().map(|card| card.name),
        _ => None,
    });
    let name = name.unwrap_or_else(|| item.title.clone());
    format!("{}/{}.toml", card::folders::cards_dir_name(root), card::project::slug(&name))
}

/// "3 cards, 4 images": what stored actions make.
fn summary(actions: &[ReviewAction]) -> String {
    let (mut cards, mut images, mut lore, mut prints) = (0, 0, 0, 0);
    for action in actions {
        match action {
            ReviewAction::Create { .. } | ReviewAction::Update { .. } => cards += 1,
            ReviewAction::Art { n, .. } => images += *n as usize,
            ReviewAction::Lore { .. } => lore += 1,
            ReviewAction::Print { .. } => prints += 1,
        }
    }
    [(cards, "card"), (images, "image"), (lore, "lore page"), (prints, "print change")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}{}", if n == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What is left, as the note beside Continue says it.
pub(super) fn rest_note(rest: &threads::Rest) -> String {
    let mut lines = Vec::new();
    if !rest.queued.is_empty() {
        lines.push(format!("Still to come from this answer: {}.", summary(&rest.queued)));
    }
    if !rest.more.is_empty() {
        lines.push(format!("Left to do: {}", rest.more));
    }
    lines.join("\n")
}

impl AgentPanel {
    /// Continue under message `ix` of the shown chat: the next batch of
    /// its overflow, else the model asked for what its note says is left.
    pub(super) fn continue_from(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.run.is_some() || continue_target(&self.chat.messages) != Some(ix) {
            return;
        }
        let root = self.root.clone().unwrap_or_default();
        let Some(rest) = self.chat.messages[ix].rest.clone() else { return };
        // The batch goes where the answer's went: to review when it had a list.
        let force_review = !self.chat.messages[ix].review.is_empty();
        if rest.queued.is_empty() {
            // AI prompt: agent-continue
            let message = continue_message(&self.chat.messages, ix, &root);
            let request = run::Request {
                message,
                shown: Some(SHOWN.into()),
                force_review,
                continues: Some(ix),
                ..Default::default()
            };
            self.start(None, request, window, cx);
            return;
        }
        // The answer's own actions over the caps, without asking again.
        let (now, later) = actions::batch(review::stored_actions(&rest.queued, &root));
        let what = summary(&review::store(&now, &root));
        let later = review::store(&later, &root);
        let text = match later.is_empty() && rest.more.is_empty() {
            true => format!("The rest of my answer above: {what}."),
            false => format!("The next batch of my answer above: {what}."),
        };
        let backend = self.chat.messages[ix].backend.clone();
        if let Some(rest) = self.chat.messages[ix].rest.as_mut() {
            rest.continued = true;
        }
        let mut user = Message::new(Role::User, SHOWN);
        user.continuing = true;
        self.chat.messages.push(user);
        let mut answer = Message::new(Role::Agent, text);
        answer.backend = backend;
        answer.rest = threads::Rest::new(Some(rest.more), later);
        let new = self.deliver(answer, now, Vec::new(), force_review, window, cx);
        self.chat.messages.extend(new);
        self.save_chat();
        self.focus(window, cx);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// What is left after answer `ix`, with Continue when `here`; muted
    /// once a message the user wrote ended the request.
    pub(super) fn render_rest(
        &self,
        ix: usize,
        message: &Message,
        here: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rest = message.rest.as_ref().filter(|rest| !rest.continued)?;
        let colors = theme::colors(cx);
        let note = match here {
            true => rest_note(rest),
            false => format!("Not continued. {}", rest_note(rest)),
        };
        let busy = self.chat.run.is_some();
        let button = here.then(|| {
            div()
                .id(("agent-continue", ix))
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border_focused)
                .text_color(if busy { colors.text_placeholder } else { colors.text })
                .child("Continue ▸")
                .test_support()
                .when(!busy, |el| {
                    el.cursor_pointer()
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(move |this, _, window, cx| this.continue_from(ix, window, cx)))
                })
        });
        let color = if here { colors.text } else { colors.text_placeholder };
        Some(
            div()
                .id(("agent-rest", ix))
                .test_support()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap_2()
                .mt_1()
                .p_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if here { colors.border_focused } else { colors.border })
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(div().flex_1().min_w_0().child(super::text::literal(("rest-note", ix), &note, color, cx)))
                .children(button)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui_kit's `test` would shadow `#[test]`.
    use super::{
        Message, ReviewAction, ReviewItem, ReviewKind, ReviewStatus, Role, SHOWN, continue_message, continue_target,
        prompt, rest_note, threads,
    };
    use crate::agent::review::FieldChange;

    fn user(text: &str) -> Message {
        Message::new(Role::User, text.to_string())
    }

    fn continuing() -> Message {
        Message { continuing: true, ..user(SHOWN) }
    }

    fn answer(more: &str) -> Message {
        let mut message = Message::new(Role::Agent, "Here are twelve.");
        message.rest = threads::Rest::new(Some(more.into()), Vec::new());
        message
    }

    fn new_card(name: &str, status: ReviewStatus) -> ReviewItem {
        ReviewItem {
            kind: ReviewKind::Create,
            title: name.into(),
            file: String::new(),
            changes: vec![FieldChange { field: "name".into(), before: None, after: Some(name.into()) }],
            art: 0,
            actions: vec![ReviewAction::Create { toml: format!("name = \"{name}\"\n") }],
            status,
        }
    }

    #[test]
    fn continue_shows_on_the_latest_answer_until_the_user_writes() {
        let greeting = Message::new(Role::Agent, "Hi!");
        let mut messages = vec![greeting, user("Add 21 cards"), answer("9 more cards")];
        assert_eq!(continue_target(&messages), Some(2));
        // An error after it (the caps' note) keeps it.
        messages.push(Message::new(Role::Error, "The agent asked for more than 12 card changes…"));
        assert_eq!(continue_target(&messages), Some(2));
        // While Continue's answer is on its way, and after a Stop, it stays.
        messages.push(continuing());
        messages.push(Message::new(Role::Error, "Stopped."));
        assert_eq!(continue_target(&messages), Some(2));
        // Once carried on, the next answer has it, and with nothing left none.
        messages[2].rest.as_mut().unwrap().continued = true;
        messages.push(answer("3 more cards"));
        assert_eq!(continue_target(&messages), Some(6));
        messages[6].rest.as_mut().unwrap().continued = true;
        messages.push(continuing());
        messages.push(Message::new(Role::Agent, "The last three."));
        assert_eq!(continue_target(&messages), None);
        // A message the user writes ends a request with something left.
        let mut messages = vec![user("Add 21 cards"), answer("9 more"), user("Actually, make them blue")];
        assert_eq!(continue_target(&messages), None);
        messages.push(Message::new(Role::Agent, "Done."));
        assert_eq!(continue_target(&messages), None);
    }

    #[test]
    fn the_continue_message_has_the_whole_request_the_note_and_what_was_made() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::write(root.join("card/ember_hound.toml"), "name = \"Ember Hound\"\n").unwrap();
        let notes: String = (1..=21).map(|i| format!("{i}. Card {i}: {}\n", "a long design note ".repeat(4))).collect();
        let request = format!("Add these 21 cards:\n{notes}");

        let mut first = answer("12 more cards from the notes: Card 10 to Card 21");
        first.review = vec![
            new_card("Card 1", ReviewStatus::Accepted),
            new_card("Card 2", ReviewStatus::Rejected),
            new_card("A Sip of Lampblack", ReviewStatus::Pending),
        ];
        let mut second = answer("9 more cards from the notes: Card 13 to Card 21");
        second.applied = vec![crate::agent::Applied::new("Created", root.join("card/ember_hound.toml"))];
        first.rest.as_mut().unwrap().continued = true;
        let messages = vec![
            Message::new(Role::Agent, "Hi!"),
            user("An earlier request"),
            Message::new(Role::Agent, "Done."),
            user(&request),
            first,
            continuing(),
            second,
        ];
        let message = continue_message(&messages, 6, root);
        assert!(message.starts_with(prompt::CONTINUE_REQUEST), "{message}");
        assert!(message.ends_with(&format!("The user's request, in full:\n{}\n", request.trim())), "{message}");
        assert!(
            message
                .contains("What is left, as your last answer said: 9 more cards from the notes: Card 13 to Card 21\n")
        );
        assert!(!message.contains("An earlier request"), "{message}");
        let made: Vec<&str> = message.lines().filter(|line| line.starts_with("- ")).collect();
        assert_eq!(
            made,
            [
                "- Card 1 (card/card_1.toml): new card, accepted",
                "- Card 2 (card/card_2.toml): new card, rejected by the user",
                "- A Sip of Lampblack (card/a_sip_of_lampblack.toml): new card, waiting for review",
                "- Ember Hound (card/ember_hound.toml): created",
            ]
        );

        // The request's text as sent, when the chat shows a shorter one.
        let mut messages = messages;
        messages[3].sent = Some("Review these flagged cards: (the list)".into());
        let message = continue_message(&messages, 6, root);
        assert!(
            message.ends_with("The user's request, in full:\nReview these flagged cards: (the list)\n"),
            "{message}"
        );
    }

    #[test]
    fn the_note_says_what_is_left() {
        let rest = threads::Rest::new(
            Some("9 more cards".into()),
            vec![
                ReviewAction::Create { toml: "name = \"A\"\n".into() },
                ReviewAction::Update { file: "card/b.toml".into(), text: "name = \"B\"\n".into() },
                ReviewAction::Art { file: "card/b.toml".into(), n: 3 },
            ],
        )
        .unwrap();
        assert_eq!(rest_note(&rest), "Still to come from this answer: 2 cards, 3 images.\nLeft to do: 9 more cards");
    }
}
