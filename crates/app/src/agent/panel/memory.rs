//! The panel's part of the agent's memory ([`crate::agent::memory`]):
//! the rule a repeated rejection suggests for the Agent Instructions
//! (`notes.md`), above the composer with why, what Agent Instructions are
//! ([`EXPLAIN`]), **Add to Agent Instructions** and **Not now** (nothing
//! is added by itself) and, once the file exists, **Open notes.md**; and
//! the chat's **Save this chat's decisions as Agent Instructions** link
//! ([`SAVE_TIP`]), which asks the agent to draft them as an
//! `update_notes` change.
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
/// What Agent Instructions are and where they live, under a suggestion.
pub(super) const EXPLAIN: &str = "Agent Instructions are standing instructions sent with every AI request for this \
     set, so the agent follows them from now on. They're kept in notes.md in the set's folder, where you can view \
     and edit them.";
/// The suggestion's buttons.
pub(super) const ACCEPT: &str = "Add to Agent Instructions";
const DISMISS: &str = "Not now";
const OPEN: &str = "Open notes.md";
/// The chat's link to save its decisions, and its tooltip.
pub(super) const SAVE_LINK: &str = "✎ Save this chat's decisions as Agent Instructions";
pub(super) const SAVE_TIP: &str = "Asks the agent to turn what you decided in this chat into Agent Instructions: \
     standing instructions sent with every AI request for this set (kept in notes.md). You see the change and \
     can undo it.";

/// The suggestion's text, line by line.
#[derive(Debug, PartialEq)]
pub(super) struct StripLines {
    /// Why it suggests: "You shortened the agent's flavor text 3 times."
    pub why: String,
    /// The instruction it would add, quoted.
    pub rule: String,
    /// [`EXPLAIN`].
    pub explain: String,
}

pub(super) fn strip_lines(suggestion: &rejected::Suggestion) -> StripLines {
    StripLines {
        why: suggestion.why.clone(),
        rule: format!("Suggested instruction: \u{201c}{}\u{201d}", suggestion.rule),
        explain: EXPLAIN.to_string(),
    }
}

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

    /// Adds the suggested rule to the Agent Instructions (or not), and
    /// records it so it isn't suggested again.
    pub(super) fn decide_suggestion(&mut self, accepted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(root), Some(suggestion)) = (self.root.clone(), self.suggestion.take()) else { return };
        if let Err(err) = rejected::decide(&root, &suggestion.key, accepted) {
            eprintln!("couldn't record the suggestion: {err:#}");
        }
        if accepted {
            let rule = suggestion.rule.clone();
            let added = self.workspace.update(cx, |workspace, cx| workspace.add_agent_instruction(&rule, window, cx));
            let note = match added {
                Ok(Err(err)) => format!("Not added to the Agent Instructions: {err:#}"),
                _ => format!("Added to the Agent Instructions ({}): {rule}", notes::NOTES_FILE),
            };
            self.chat.messages.push(super::Message::new(Role::Agent, note));
            self.save_chat();
            self.scroll_to_bottom();
        }
        cx.notify();
    }

    /// Opens the Agent Instructions' file in a tab.
    pub(super) fn open_instructions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.update(cx, |workspace, cx| workspace.open_set_file(notes::NOTES_FILE, window, cx)).ok();
    }

    /// Whether the shown chat offers to save its decisions: it has a few
    /// messages of the user's and waits for nothing.
    pub(crate) fn offers_save(&self) -> bool {
        let mut users = self.chat.messages.iter().filter(|message| message.role == Role::User);
        let last = users.clone().next_back();
        self.root.is_some()
            // They are a set's: Play Mode's agents, greeted for it, have none.
            && self.greeting.is_none()
            && !self.chat.answering()
            && users.by_ref().count() >= SAVE_AFTER
            // Not again right after it was asked.
            && last.is_none_or(|message| message.text.as_ref() != notes::SAVE_DECISIONS_SHOWN)
    }

    /// The suggestion's strip, and the save link, above the composer. Each
    /// line of it is as wide as the panel and wraps there: the rule over as
    /// many lines as it takes (a long word in it too), the buttons onto the
    /// next line when they don't fit beside each other, a button's label
    /// when it doesn't fit on its own.
    pub(super) fn render_memory(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = theme::colors(cx);
        // Wrapping text: in a box of the strip's width, as the panel's other
        // wrapping text is (`min_w_0`), never wider than the panel.
        let wrapped = |selector: &'static str, color: Hsla, text: String| {
            div()
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_color(color)
                .debug_selector(move || selector.into())
                .child(text)
        };
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                // Its label wraps rather than reach past the narrowest panel.
                .max_w_full()
                .min_w_0()
                .whitespace_normal()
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
        let has_file = self.root.as_deref().is_some_and(|root| notes::path(root).is_file());
        let suggestion = self.suggestion.as_ref().map(|suggestion| {
            let lines = strip_lines(suggestion);
            div()
                .id("agent-rule-suggestion")
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .min_w_0()
                .child(wrapped("agent-rule-why", colors.text_muted, lines.why))
                .child(wrapped("agent-rule-text", colors.text, lines.rule))
                .child(wrapped("agent-rule-explain", colors.text_placeholder, lines.explain))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            button("agent-rule-accept", ACCEPT, true)
                                .on_click(cx.listener(|this, _, window, cx| this.decide_suggestion(true, window, cx))),
                        )
                        .child(
                            button("agent-rule-dismiss", DISMISS, false)
                                .on_click(cx.listener(|this, _, window, cx| this.decide_suggestion(false, window, cx))),
                        )
                        .children(has_file.then(|| {
                            button("agent-rule-open", OPEN, false)
                                .on_click(cx.listener(|this, _, window, cx| this.open_instructions(window, cx)))
                        })),
                )
                .test_support()
        });
        let save = self.offers_save().then(|| {
            div()
                .id("agent-save-decisions")
                .self_start()
                .max_w_full()
                .min_w_0()
                .whitespace_normal()
                .text_color(colors.text_placeholder)
                .cursor_pointer()
                .hover(|el| el.text_color(colors.text))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(SAVE_TIP).build(window, cx))
                .child(SAVE_LINK)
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
                .w_full()
                .min_w_0()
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
