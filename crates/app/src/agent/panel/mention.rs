//! `@` in the composer: typing `@` opens a picker over the set's files
//! above the composer ([`crate::agent::refs`]); what follows the `@`
//! filters it, ↑/↓ choose, Enter or Tab insert the file as a token
//! (`@card/serra_angel.toml`, drawn as a pill, deleted as one unit, copied
//! as its text) and Escape closes it. The keys are taken before the
//! composer's own ([`AgentPanel::mention_key`], a keystroke interceptor:
//! the composer's bindings would move its cursor first). The files a
//! message references go with it ([`AgentPanel::send`]) and show as
//! chips under it. Other sets' cards follow the set's own files, under
//! "Other sets".

use gpui_kit::component::input::InlineToken;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::refs::{self, Candidate};
use crate::theme;

/// The picker while it shows.
pub(super) struct Mention {
    /// The `@`'s byte offset in the composer's text.
    pub(super) at: usize,
    pub(super) query: String,
    /// Indices into the candidates, best first.
    pub(super) rows: Vec<usize>,
    pub(super) selected: usize,
}

impl AgentPanel {
    /// The set's files the picker offers, then the other sets' cards
    /// ([`crate::agent::other_sets::refs`]), read once per picker.
    fn mention_candidates(&mut self) -> &[Candidate] {
        if self.candidates.is_none() {
            let read = |root: &std::path::Path| {
                let others = crate::agent::other_sets::discover(root);
                let mut candidates = refs::candidates(root);
                candidates.extend(crate::agent::other_sets::refs::candidates(&others));
                candidates
            };
            self.candidates = Some(self.root.as_deref().map(read).unwrap_or_default());
        }
        self.candidates.as_deref().unwrap_or_default()
    }

    /// Opens, filters or closes the picker after the composer changed.
    pub(super) fn update_mention(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) =
            self.composer.read_with(cx, |composer, _| (composer.value().to_string(), composer.cursor()));
        let in_token =
            self.composer.read(cx).tokens().iter().any(|span| span.range().contains(&cursor.saturating_sub(1)));
        let found = refs::query_at(&text, cursor).filter(|_| !in_token).map(|(at, query)| (at, query.to_string()));
        let Some((at, query)) = found else {
            if self.mention.take().is_some() {
                self.candidates = None;
                cx.notify();
            }
            return;
        };
        if self.mention.as_ref().is_some_and(|mention| mention.at == at && mention.query == query) {
            return;
        }
        let rows = refs::rank(self.mention_candidates(), &query);
        self.mention = Some(Mention { at, query, rows, selected: 0 });
        cx.notify();
    }

    /// A key while the picker shows: ↑/↓ (and ⌃P/⌃N) choose, Enter and
    /// Tab insert, Escape closes. Whether it was the picker's.
    pub(super) fn mention_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mention) = self.mention.as_mut() else { return false };
        if !self.composer.read(cx).focus_handle(cx).is_focused(window) {
            return false;
        }
        let (rows, plain) = (mention.rows.len(), keystroke.modifiers.number_of_modifiers() == 0);
        let control = keystroke.modifiers.control && keystroke.modifiers.number_of_modifiers() == 1;
        match keystroke.key.as_str() {
            "up" if plain => mention.selected = (mention.selected + rows.max(1) - 1) % rows.max(1),
            "p" if control => mention.selected = (mention.selected + rows.max(1) - 1) % rows.max(1),
            "down" if plain => mention.selected = (mention.selected + 1) % rows.max(1),
            "n" if control => mention.selected = (mention.selected + 1) % rows.max(1),
            "enter" | "tab" if plain && rows > 0 => {
                let ix = mention.selected;
                self.insert_mention(ix, window, cx);
            }
            "escape" if plain => {
                self.mention = None;
                self.candidates = None;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Puts row `row`'s file in place of the `@` and its query, as a
    /// token, and a space after it.
    pub(super) fn insert_mention(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mention) = self.mention.take() else { return };
        let candidate = mention.rows.get(row).and_then(|&ix| self.candidates.as_ref()?.get(ix).cloned());
        self.candidates = None;
        let Some(candidate) = candidate else { return };
        let text = refs::token_text(&candidate.rel);
        let token = InlineToken::new(candidate.rel.clone(), text);
        self.composer.update(cx, |composer, cx| {
            let end = composer.cursor();
            let range = mention.at..end.max(mention.at);
            if composer.replace_range_with_token(range, token, window, cx).is_ok() {
                composer.insert(" ", window, cx);
            }
        });
        self.mention = None;
        cx.notify();
    }

    /// The files the composer's text references: its tokens and any
    /// `@path` typed out whole.
    pub(super) fn composer_references(&mut self, text: &str, cx: &mut Context<Self>) -> Vec<String> {
        let tokens: Vec<String> =
            self.composer.read(cx).tokens().iter().map(|span| span.token().id().to_string()).collect();
        let typed = match text.contains('@') {
            true => refs::referenced(text, self.mention_candidates()),
            false => Vec::new(),
        };
        self.candidates = None;
        let mut out: Vec<String> = Vec::new();
        for rel in tokens.into_iter().chain(typed) {
            if !out.contains(&rel) {
                out.push(rel);
            }
        }
        out.truncate(refs::MAX_FILES);
        out
    }

    /// The picker above the composer.
    pub(super) fn render_mention(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mention = self.mention.as_ref()?;
        let candidates = self.candidates.as_ref()?;
        let colors = theme::colors(cx);
        let rows: Vec<AnyElement> = mention
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, &ix)| Some((row, candidates.get(ix)?)))
            .flat_map(|(row, candidate)| {
                let selected = row == mention.selected;
                let detail = match candidate.kind {
                    refs::RefKind::Card if candidate.set.is_none() => candidate.rel.clone(),
                    _ => candidate.detail.clone(),
                };
                // Other sets' cards in a section of their own, below.
                let first_other = candidate.set.is_some()
                    && (row == 0 || mention.rows.get(row - 1).is_some_and(|&ix| candidates[ix].set.is_none()));
                let header = first_other.then(|| {
                    div().px_2().pt_1().text_color(colors.text_placeholder).child("Other sets").into_any_element()
                });
                let el = div()
                    .id(("mention-row", row))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_0p5()
                    .rounded(px(4.))
                    .when(selected, |el| el.bg(colors.ghost_element_selected))
                    .cursor_pointer()
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .child(div().flex_none().text_color(colors.text).child(candidate.label.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(colors.text_placeholder)
                            .child(detail),
                    )
                    .child(div().flex_none().text_color(colors.text_muted).child(candidate.kind.label()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.insert_mention(row, window, cx);
                        }),
                    )
                    .into_any_element();
                header.into_iter().chain(std::iter::once(el))
            })
            .collect();
        let empty = rows.is_empty().then(|| {
            div()
                .px_2()
                .py_0p5()
                .text_color(colors.text_placeholder)
                .child(format!("No file matches “{}”", mention.query))
        });
        Some(
            div()
                .id("agent-mention")
                .test_support()
                .flex()
                .flex_col()
                .gap_0p5()
                .p_1()
                .mb_1()
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.panel_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .children(rows)
                .children(empty)
                .child(
                    div()
                        .px_2()
                        .pt_0p5()
                        .text_color(colors.text_placeholder)
                        .child(format!("↑↓ choose · {} or tab insert · esc close", crate::keys::label("enter"))),
                )
                .into_any_element(),
        )
    }

    /// A user message's referenced files, as chips that open them.
    pub(super) fn render_references(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.references.is_empty() {
            return None;
        }
        let colors = theme::colors(cx);
        let chips = message.references.iter().enumerate().map(|(n, rel)| {
            // Another set's card (`SWE:card/x.toml`) opens nothing; one
            // since archived, its Archive entry.
            let rel = rel.clone();
            div()
                .id(("reference", ix * 100 + n))
                .px_1p5()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .child(refs::token_text(&rel))
                .test_support()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let Some(root) = &this.root else { return };
                    let archived =
                        || card::archive::Archive::new(root).list().iter().any(|entry| entry.original == rel);
                    if root.join(&rel).exists() || archived() {
                        this.workspace.update(cx, |workspace, cx| workspace.open_set_file(&rel, window, cx)).ok();
                    }
                }))
        });
        Some(div().flex().flex_row().flex_wrap().justify_end().gap_1().mt_1().children(chips).into_any_element())
    }
}
