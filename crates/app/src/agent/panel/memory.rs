//! The panel's part of the agent's memory ([`crate::agent::memory`]):
//! the rule a repeated rejection suggests for the set notes, above the
//! composer with **Add to set notes** and **Not now** (nothing is added
//! by itself), and the chat's **Save decisions to the set notes** link,
//! which asks the agent to draft them as an `update_notes` change.
//!
//! The suggestion is looked for again after each history commit (the
//! workspace calls [`AgentPanel::refresh_memory`]): an Undo, an edit of
//! the user's, an answer written.

use gpui_kit::*;

use super::{AgentPanel, Role};
use crate::agent::memory::{notes, rejected};
use crate::theme;

/// A chat with this many messages of the user's offers to save its
/// decisions.
pub(super) const SAVE_AFTER: usize = 3;

impl AgentPanel {
    /// Reads the history for rejected changes in the background and shows
    /// the rule they suggest, if any.
    pub fn refresh_memory(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        let task = cx.background_spawn(async move {
            crate::agent::memory::history_of(&root).and_then(|history| rejected::scan(&history).suggestion)
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                if this.suggestion != found {
                    this.suggestion = found;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Adds the suggested rule to the set notes (or not), and records it
    /// so it isn't suggested again.
    pub(super) fn decide_suggestion(&mut self, accepted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(root), Some(suggestion)) = (self.root.clone(), self.suggestion.take()) else { return };
        if let Err(err) = rejected::decide(&root, &suggestion.key, accepted) {
            eprintln!("couldn't record the suggestion: {err:#}");
        }
        if accepted {
            let rule = suggestion.rule.clone();
            self.workspace.update(cx, |workspace, cx| workspace.add_set_note(&rule, window, cx)).ok();
            let note = format!("Added to the set notes ({}): {rule}", notes::NOTES_FILE);
            self.chat.messages.push(super::Message::new(Role::Agent, note));
            self.save_chat();
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    /// Whether the shown chat offers to save its decisions: it has a few
    /// messages of the user's and waits for nothing.
    pub(super) fn offers_save(&self) -> bool {
        let mut users = self.chat.messages.iter().filter(|message| message.role == Role::User);
        let last = users.clone().next_back();
        self.root.is_some()
            && !self.chat.answering()
            && users.by_ref().count() >= SAVE_AFTER
            // Not again right after it was asked.
            && last.is_none_or(|message| message.text.as_ref() != notes::SAVE_DECISIONS_SHOWN)
    }

    /// The suggestion's strip, and the save link, above the composer.
    pub(super) fn render_memory(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .text_color(if primary { colors.text } else { colors.text_muted })
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .child(label)
                .test_support()
        };
        let suggestion = self.suggestion.as_ref().map(|suggestion| {
            div()
                .id("agent-rule-suggestion")
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(colors.text_muted).child(suggestion.why.clone()))
                .child(
                    div()
                        .text_color(colors.text)
                        .child(format!("Add to the set notes: \u{201c}{}\u{201d}", suggestion.rule)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            button("agent-rule-accept", "Add to set notes", true)
                                .on_click(cx.listener(|this, _, window, cx| this.decide_suggestion(true, window, cx))),
                        )
                        .child(
                            button("agent-rule-dismiss", "Not now", false)
                                .on_click(cx.listener(|this, _, window, cx| this.decide_suggestion(false, window, cx))),
                        ),
                )
                .test_support()
        });
        let save = self.offers_save().then(|| {
            div()
                .id("agent-save-decisions")
                .flex_none()
                .self_start()
                .text_color(colors.text_placeholder)
                .cursor_pointer()
                .hover(|el| el.text_color(colors.text))
                .child("✎ Save decisions to the set notes")
                .test_support()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.ask_shown(notes::SAVE_DECISIONS, notes::SAVE_DECISIONS_SHOWN.into(), window, cx)
                }))
        });
        if suggestion.is_none() && save.is_none() {
            return None;
        }
        Some(
            div()
                .id("agent-memory")
                .flex()
                .flex_col()
                .gap_1p5()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(colors.border_variant)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .children(suggestion)
                .children(save)
                .into_any_element(),
        )
    }
}
