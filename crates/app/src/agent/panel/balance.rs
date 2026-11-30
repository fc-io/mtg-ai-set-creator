//! The balance check in the panel: similar real cards from Scryfall
//! ([`crate::agent::scryfall`]), shown under a message (name, cost, type,
//! P/T, rarity, set, rules text, a link to Scryfall), then sent to the
//! agent with the card for a short verdict, whose suggested changes wait
//! in the review list whatever the setting.

use std::path::PathBuf;

use card::Card;
use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::Role;
use crate::agent::scryfall::{self, Found, RealCard};
use crate::theme;

/// A message's text as the model gets it in the thread: with a balance
/// check's real cards, so a follow-up can talk about them, and an
/// answer's changes with their values ([`crate::agent::threads::changes_note`]).
pub(super) fn thread_text(message: &Message) -> String {
    let mut text = message.text.to_string();
    for real in &message.similar {
        let stats = real.stats();
        text.push_str(&format!("\n- {} {} {} {stats} ({})", real.name, real.mana_cost, real.type_line, real.rarity));
    }
    let applied: Vec<(String, &[String])> = message
        .applied
        .iter()
        .filter(|applied| matches!(applied.verb, "Created" | "Updated"))
        .map(|applied| (crate::agent::prompt::file_name(&applied.path), applied.changes.as_slice()))
        .collect();
    text.push_str(&crate::agent::threads::changes_note(&message.review, &applied, message.undone));
    text
}

impl AgentPanel {
    /// Looks up real cards like `card` (from the file at `path`) on
    /// Scryfall, shows them and asks the agent for a verdict.
    pub fn balance_check(&mut self, path: PathBuf, card: Card, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.run.is_some() {
            return;
        }
        self.chat_list = None;
        self.chat.messages.push(Message::new(Role::User, format!("Balance check: {}", card.full_name())));
        let id = super::chats::save(self.root.as_deref(), &mut self.chat);
        let lookup = cx.background_spawn({
            let card = card.clone();
            async move { scryfall::find_similar(&card) }
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let found = lookup.await;
            this.update_in(cx, |this, window, cx| this.balance_found(&id, &path, &card, found, window, cx)).ok();
        });
        self.chat.run = Some(super::run::Run { searching: true, ..super::run::Run::new(task) });
        self.start_dots(cx);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn balance_found(
        &mut self,
        id: &str,
        path: &std::path::Path,
        card: &Card,
        found: anyhow::Result<Found>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        let Some(chat) = self.chat_mut(id) else { return };
        chat.run = None;
        let mut verdict = None;
        match found {
            Ok(found) if found.cards.is_empty() => chat.messages.push(Message::new(
                Role::Agent,
                format!("Scryfall has no real cards like {} ({}).", card.name, found.looked_for),
            )),
            Ok(found) => {
                let from = match (found.stale, found.cached) {
                    (true, _) => " (Scryfall unreachable: results from an earlier check)",
                    (false, true) => " (cached)",
                    _ => "",
                };
                let mut message = Message::new(
                    Role::Agent,
                    format!("{} similar real cards on Scryfall{from}: {}.", found.cards.len(), found.looked_for),
                );
                message.similar = found.cards.clone();
                chat.messages.push(message);
                let filename = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                verdict = Some(super::run::Request {
                    message: scryfall::verdict_request(&filename, card, &found),
                    shown: Some(format!("How does {} compare with these?", card.name)),
                    force_review: true,
                    ..Default::default()
                });
            }
            Err(err) => chat.messages.push(Message::new(
                Role::Error,
                format!("Scryfall unreachable, so no balance check ({err:#}). Results are kept for a day once found."),
            )),
        }
        super::chats::save(root.as_deref(), chat);
        match verdict {
            // AI prompt: balance-verdict
            Some(request) => self.start(Some(id.to_string()), request, window, cx),
            None => self.finished(id, window, cx),
        }
    }

    /// A balance check's real cards: one row each.
    pub(super) fn render_similar(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.similar.is_empty() {
            return None;
        }
        let rows: Vec<_> =
            message.similar.iter().enumerate().map(|(i, real)| similar_row(ix * 100 + i, real, cx)).collect();
        Some(div().flex().flex_col().gap_1().mt_1().w_full().children(rows).into_any_element())
    }
}

fn similar_row(id: usize, real: &RealCard, cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    let url = real.scryfall_uri.clone();
    let cost = if real.mana_cost.is_empty() { div() } else { crate::agent::mana_text::line(&real.mana_cost, px(12.)) };
    let details = [real.type_line.clone(), real.stats(), real.rarity.clone(), real.set_name.clone()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let rules = super::text::literal(("similar-rules", id), &real.oracle_text, colors.text, cx);
    div()
        .id(("similar", id))
        .flex()
        .flex_col()
        .gap_0p5()
        .px_1p5()
        .py_1()
        .rounded(px(4.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .id(("similar-link", id))
                        .text_color(colors.border_focused)
                        .cursor_pointer()
                        .hover(|el| el.underline())
                        .child(real.name.clone())
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
                .child(cost.flex_none()),
        )
        .child(super::text::literal(("similar-details", id), &details, colors.text_muted, cx))
        .child(rules)
        .into_any_element()
}
