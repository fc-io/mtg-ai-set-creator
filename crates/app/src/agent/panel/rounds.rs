//! Follow-up rounds. An answer to a request bigger than one answer can
//! make says how much is left (its `"remaining"`) and what (its
//! `"more"`). The panel then asks the model for the rest by itself, in
//! the same chat, without a message of the user's: the request that
//! started it in full, what is left and what was made for it so far
//! ([`prompt::follow_up_request`]). Each round's text, review items and
//! chips go under the first answer, so it is one list to review; while
//! one runs the pending status says "Round 2/5 · 18 cards so far", and
//! Stop ends the rounds. They stop when nothing is left, when a round
//! makes nothing, or after [`MAX_ROUNDS`], with a note of what is left.

use std::path::Path;

use super::{AgentPanel, Message};
use crate::agent::review::{ReviewAction, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::{AgentReply, Role, prompt};

/// The most rounds one request runs, the first answer included.
pub(crate) const MAX_ROUNDS: u32 = 5;

/// A follow-up round on its way.
#[derive(Clone, Debug, Default)]
pub(super) struct Round {
    /// The chat's message the rounds' answers go under: the first one.
    pub(super) anchor: usize,
    /// This round's number: 2 to [`MAX_ROUNDS`].
    pub(super) n: u32,
    /// The user's message that started the request, as sent.
    pub(super) request: String,
    /// The files it referenced, sent again with every round.
    pub(super) references: Vec<String>,
    /// The subfolder of `card/` its new cards go in, as the first answer's
    /// did ([`crate::agent::placement`]).
    pub(super) folder: Option<String>,
    /// When the request's first round started: the pending status's clock
    /// goes on through the rounds.
    pub(super) started: Option<std::time::Instant>,
}

/// Whether `reply` says something of its request is left.
pub(super) fn has_more(reply: &AgentReply) -> bool {
    match reply.remaining {
        Some(n) => n > 0,
        None => reply.more.is_some(),
    }
}

/// What the answer at `anchor` made so far: a line per item of its
/// review list, with its file and whether it waits, was accepted or
/// rejected, else per chip of what it changed directly.
pub(super) fn made_by(message: &Message, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if !message.review.is_empty() {
        for item in &message.review {
            let status = match item.status {
                ReviewStatus::Pending => "waiting for review",
                ReviewStatus::Accepted if message.undone => "accepted, then undone",
                ReviewStatus::Accepted => "accepted",
                ReviewStatus::Rejected => "rejected by the user",
            };
            if let Some((from, to)) = item.rename() {
                out.push(format!("{} ({from} → {to}): rename, {status}", item.title));
                continue;
            }
            let what = item.kind.label().to_lowercase();
            out.push(format!("{} ({}): {what}, {status}", item.title, item_file(item, root)));
        }
        return out;
    }
    for applied in &message.applied {
        let what = match applied.verb {
            "Created" => "created",
            "Updated" => "updated",
            "Generating art for" => "art asked for",
            "Renamed" => "renamed (its new name)",
            _ => continue,
        };
        let undone = if message.undone { ", then undone" } else { "" };
        let file = applied.path.strip_prefix(root).unwrap_or(&applied.path).to_string_lossy().replace('\\', "/");
        let card = std::fs::read_to_string(&applied.path).ok().and_then(|text| card::Card::from_toml(&text).ok());
        out.push(match card {
            Some(card) => format!("{} ({file}): {what}{undone}", card.full_name()),
            None => format!("{file}: {what}{undone}"),
        });
    }
    out
}

/// How many cards the answer at `anchor` made or changed so far, and
/// how many changes in all.
pub(super) fn counts(message: &Message) -> (usize, usize) {
    match message.review.is_empty() {
        false => {
            let cards =
                message.review.iter().filter(|item| matches!(item.kind, ReviewKind::Create | ReviewKind::Update));
            (cards.count(), message.review.len())
        }
        true => {
            let cards = message.applied.iter().filter(|applied| matches!(applied.verb, "Created" | "Updated"));
            let all = message.applied.iter().filter(|applied| applied.verb != "Opened");
            (cards.count(), all.count())
        }
    }
}

/// "Round 2/5 · 18 cards so far".
pub(super) fn status(n: u32, (cards, all): (usize, usize)) -> String {
    let so_far = match (cards, all) {
        (0, 0) => String::new(),
        (0, all) => format!(" · {all} change{} so far", if all == 1 { "" } else { "s" }),
        (cards, _) => format!(" · {cards} card{} so far", if cards == 1 { "" } else { "s" }),
    };
    format!("Round {n}/{MAX_ROUNDS}{so_far}")
}

/// The note after the last round when something is still left.
pub(super) fn left_note(reply: &AgentReply, rounds: u32) -> String {
    let what = match (reply.remaining, reply.more.as_deref()) {
        (_, Some(more)) => more.to_string(),
        (Some(n), None) => format!("{n} more"),
        (None, None) => "more".to_string(),
    };
    let why = match rounds >= MAX_ROUNDS {
        true => format!("Stopped after {rounds} rounds"),
        false => "The last round made nothing".to_string(),
    };
    format!("{why}; still left: {what}. Say “go on” to make the rest.")
}

/// A review item's file; for a new card, the one it gets after its name.
fn item_file(item: &ReviewItem, root: &Path) -> String {
    if !item.file.is_empty() || item.kind != ReviewKind::Create {
        return item.file.clone();
    }
    let name = item.actions.iter().find_map(|action| match action {
        ReviewAction::Create { toml, .. } => card::Card::from_toml(toml).ok().map(|card| card.name),
        _ => None,
    });
    let name = name.unwrap_or_else(|| item.title.clone());
    format!("{}/{}.toml", card::folders::cards_dir_name(root), card::project::slug(&name))
}

impl AgentPanel {
    /// The next round's request after the answer at `anchor` in chat `id`
    /// said something is left, or `None` when the rounds are over.
    pub(super) fn next_round(
        &self,
        id: &str,
        round: Option<&Round>,
        anchor: usize,
        reply: &AgentReply,
        made: bool,
    ) -> Result<Round, Option<String>> {
        let n = round.map_or(1, |round| round.n);
        if !has_more(reply) {
            return Err(None);
        }
        if !made || n >= MAX_ROUNDS {
            return Err(Some(left_note(reply, n)));
        }
        let chat = self.chat_ref(id).ok_or(None)?;
        let round = match round {
            Some(round) => Round { anchor, n: n + 1, ..round.clone() },
            None => {
                // The user's message that started it: the last before the answer.
                let user = chat.messages[..anchor.min(chat.messages.len())]
                    .iter()
                    .rposition(|message| message.role == Role::User)
                    .map(|ix| &chat.messages[ix]);
                let request = user.map(|user| user.sent.clone().unwrap_or_else(|| user.text.to_string()));
                let references = user.map(|user| user.references.clone()).unwrap_or_default();
                Round { anchor, n: 2, request: request.unwrap_or_default(), references, folder: None, started: None }
            }
        };
        Ok(round)
    }

    /// The message a follow-up `round` sends.
    pub(super) fn round_message(&self, id: &str, round: &Round, reply: &AgentReply) -> String {
        let root = self.root.clone().unwrap_or_default();
        let made = self
            .chat_ref(id)
            .and_then(|chat| chat.messages.get(round.anchor))
            .map(|anchor| made_by(anchor, &root))
            .unwrap_or_default();
        // AI prompt: agent-follow-up
        prompt::follow_up_request(&round.request, reply.remaining, reply.more.as_deref().unwrap_or(""), &made)
    }
}

/// Puts a round's answer under the first answer: its text after the
/// earlier rounds', its review items and chips after theirs.
pub(super) fn merge(anchor: &mut Message, round: Message) {
    if !round.text.is_empty() {
        anchor.text = match anchor.text.is_empty() {
            true => round.text,
            false => format!("{}\n\n{}", anchor.text, round.text).into(),
        };
    }
    anchor.review.extend(round.review);
    anchor.applied.extend(round.applied);
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui_kit's `test` would shadow `#[test]`.
    use super::{AgentReply, Message, ReviewAction, ReviewItem, ReviewKind, ReviewStatus, Role, has_more, made_by};
    use crate::agent::review::FieldChange;

    fn new_card(name: &str, status: ReviewStatus) -> ReviewItem {
        ReviewItem {
            kind: ReviewKind::Create,
            title: name.into(),
            file: String::new(),
            changes: vec![FieldChange { field: "name".into(), before: None, after: Some(name.into()) }],
            art: 0,
            actions: vec![ReviewAction::Create { toml: format!("name = \"{name}\"\n"), folder: String::new() }],
            status,
        }
    }

    #[test]
    fn remaining_says_whether_anything_is_left_else_more_does() {
        let reply = |remaining: Option<u32>, more: Option<&str>| AgentReply {
            remaining,
            more: more.map(String::from),
            ..Default::default()
        };
        assert!(has_more(&reply(Some(3), None)));
        assert!(!has_more(&reply(Some(0), Some("nothing really"))));
        assert!(has_more(&reply(None, Some("9 more cards"))));
        assert!(!has_more(&reply(None, None)));
    }

    #[test]
    fn what_was_made_lists_review_items_with_their_files_and_status() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::write(root.join("card/ember_hound.toml"), "name = \"Ember Hound\"\n").unwrap();
        let mut anchor = Message::new(Role::Agent, "Here are twelve.");
        anchor.review = vec![
            new_card("Card 1", ReviewStatus::Accepted),
            new_card("Card 2", ReviewStatus::Rejected),
            new_card("A Sip of Lampblack", ReviewStatus::Pending),
        ];
        assert_eq!(
            made_by(&anchor, root),
            [
                "Card 1 (card/card_1.toml): new card, accepted",
                "Card 2 (card/card_2.toml): new card, rejected by the user",
                "A Sip of Lampblack (card/a_sip_of_lampblack.toml): new card, waiting for review",
            ]
        );
        let mut direct = Message::new(Role::Agent, "Done.");
        direct.applied = vec![crate::agent::Applied::new("Created", root.join("card/ember_hound.toml"))];
        assert_eq!(made_by(&direct, root), ["Ember Hound (card/ember_hound.toml): created"]);
        assert_eq!(super::status(2, super::counts(&anchor)), "Round 2/5 · 3 cards so far");
        assert_eq!(super::status(3, (0, 1)), "Round 3/5 · 1 change so far");
        assert_eq!(super::status(2, (0, 0)), "Round 2/5");
    }
}
