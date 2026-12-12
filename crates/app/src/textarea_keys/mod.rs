//! The keys of the app's text boxes ([`textarea`]: the agent prompt, the
//! review comment, set.toml's description, a keyword's reminder…) as
//! Zed's message editor has them (`docs/shortcuts.md`, "Agent prompt").
//!
//! gpui-component's own keys cover most of it, and with our gpui-base fork
//! (`docs/development.md`, "Forked dependencies") its ⌘→/⌘← (End/Home
//! elsewhere) and their ⇧ forms stop where a wrapped line wraps, as Zed's
//! do: the first ⌘→ goes to the end of the row the caret is drawn on, and
//! pressed there, to the end of the line. That makes its ⌘⌫, ⌘⌦, ⌃A and
//! ⌃E stop at rows too, where Zed's take the whole line: these keys put
//! them back. On macOS they add the Emacs keys Zed and Cocoa have (⌃K, to
//! the end of the row as in Zed, ⌃F, ⌃B, ⌃N, ⌃P, ⌃D, ⌃H).

#[cfg(test)]
mod tests;

use std::ops::Range;

use gpui_kit::component::input::{
    Backspace, Delete, DeleteToEndOfLine, MoveDown, MoveLeft, MoveRight, MoveUp, Textarea, TextareaState,
};
use gpui_kit::*;

actions!(textarea, [MoveToLineStart, MoveToLineEnd, DeleteToLineStart, DeleteToLineEnd]);

/// The key context around a text box; its keys take `Input` inside it.
const CONTEXT: &str = "Textarea";
const KEYS: &str = "Textarea > Input";

/// The text boxes' keys; bound after gpui-component's, so they win.
pub fn bind_keys(cx: &mut App) {
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-backspace", DeleteToLineStart, Some(KEYS)),
            KeyBinding::new("cmd-delete", DeleteToLineEnd, Some(KEYS)),
            KeyBinding::new("ctrl-a", MoveToLineStart, Some(KEYS)),
            KeyBinding::new("ctrl-e", MoveToLineEnd, Some(KEYS)),
            KeyBinding::new("ctrl-k", DeleteToEndOfLine, Some(KEYS)),
            KeyBinding::new("ctrl-f", MoveRight, Some(KEYS)),
            KeyBinding::new("ctrl-b", MoveLeft, Some(KEYS)),
            KeyBinding::new("ctrl-n", MoveDown, Some(KEYS)),
            KeyBinding::new("ctrl-p", MoveUp, Some(KEYS)),
            KeyBinding::new("ctrl-d", Delete, Some(KEYS)),
            KeyBinding::new("ctrl-h", Backspace, Some(KEYS)),
        ]);
    }
}

/// `state`'s text box with these keys: use it in place of
/// `Textarea::new`.
pub fn textarea(state: &Entity<TextareaState>) -> Div {
    let element = div().key_context(CONTEXT).child(Textarea::new(state));
    let element = on_move::<MoveToLineStart>(element, state, false);
    let element = on_move::<MoveToLineEnd>(element, state, true);
    let element = on_delete::<DeleteToLineStart>(element, state, false);
    on_delete::<DeleteToLineEnd>(element, state, true)
}

fn on_move<A: Action>(element: Div, state: &Entity<TextareaState>, to_end: bool) -> Div {
    let state = state.clone();
    element.on_action(move |_: &A, _, cx| {
        state.update(cx, |state, cx| {
            let line = line_at(&state.value(), state.cursor());
            let to = if to_end { line.end } else { line.start };
            state.set_selected_range(to..to, cx);
        })
    })
}

fn on_delete<A: Action>(element: Div, state: &Entity<TextareaState>, to_end: bool) -> Div {
    let state = state.clone();
    element.on_action(move |_: &A, window, cx| {
        state.update(cx, |state, cx| {
            let range = delete_range(&state.value(), state.selected_range(), to_end);
            if !range.is_empty() {
                state.set_selected_range(range, cx);
                state.replace("", window, cx);
            }
        })
    })
}

/// What ⌘⌦ (`to_end`) or ⌘⌫ deletes, as in Zed: the selection, or from
/// the caret to the end or start of its line, or the newline there when it
/// is already at it.
fn delete_range(text: &str, selection: Range<usize>, to_end: bool) -> Range<usize> {
    if !selection.is_empty() {
        return selection;
    }
    let cursor = selection.start;
    let line = line_at(text, cursor);
    match to_end {
        true if line.end != cursor => cursor..line.end,
        true => cursor..text[cursor..].chars().next().map_or(cursor, |c| cursor + c.len_utf8()),
        false if line.start != cursor => line.start..cursor,
        false => text[..cursor].chars().next_back().map_or(cursor, |c| cursor - c.len_utf8())..cursor,
    }
}

/// The logical line `offset` is on, without its newline.
fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |ix| ix + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |ix| offset + ix);
    start..end
}
