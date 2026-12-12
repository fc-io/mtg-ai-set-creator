//! The keys of the app's text boxes ([`textarea`]: the agent prompt, the
//! review comment, set.toml's description, a keyword's reminder…) as
//! Zed's message editor has them (`docs/shortcuts.md`, "Agent prompt").
//!
//! gpui-component's own keys cover most of it (⌘↑/⌘↓, ⌥←/⌥→, ⌥⌫, ⌘⌫,
//! ⌘A), but its ⌘→/⌘← (End/Home elsewhere) go to the end and start of the
//! whole paragraph in a text box: only its code editor stops where a
//! wrapped line wraps. These keys stop there first, as Zed does: ⌘→ goes to
//! the end of the row the caret is drawn on, and pressed there, to the end
//! of the line. On macOS they add the Emacs keys Zed and Cocoa have (⌃K,
//! ⌃F, ⌃B, ⌃N, ⌃P, ⌃D, ⌃H).

#[cfg(test)]
mod tests;

use std::ops::Range;

use gpui_kit::base::actions::{SelectLeft, SelectRight};
use gpui_kit::component::input::{
    Backspace, Delete, DeleteToEndOfLine, MoveDown, MoveLeft, MoveRight, MoveUp, Textarea, TextareaState,
};
use gpui_kit::*;

actions!(textarea, [MoveToRowStart, MoveToRowEnd, SelectToRowStart, SelectToRowEnd, SelectStep]);

/// The key context around a text box; its keys take `Input` inside it.
const CONTEXT: &str = "Textarea";
const KEYS: &str = "Textarea > Input";

/// The text boxes' keys; bound after gpui-component's, so they win.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("home", MoveToRowStart, Some(KEYS)),
        KeyBinding::new("end", MoveToRowEnd, Some(KEYS)),
        KeyBinding::new("shift-home", SelectToRowStart, Some(KEYS)),
        KeyBinding::new("shift-end", SelectToRowEnd, Some(KEYS)),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-left", MoveToRowStart, Some(KEYS)),
            KeyBinding::new("cmd-right", MoveToRowEnd, Some(KEYS)),
            KeyBinding::new("shift-cmd-left", SelectToRowStart, Some(KEYS)),
            KeyBinding::new("shift-cmd-right", SelectToRowEnd, Some(KEYS)),
            KeyBinding::new("ctrl-shift-a", SelectToRowStart, Some(KEYS)),
            KeyBinding::new("ctrl-shift-e", SelectToRowEnd, Some(KEYS)),
            // ⌃A and ⌃E (the whole line, as in Zed) are gpui-component's.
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
    let element = on_move::<MoveToRowStart>(element, state, false);
    let element = on_move::<MoveToRowEnd>(element, state, true);
    let element = on_select::<SelectToRowStart>(element, state, false);
    let element = on_select::<SelectToRowEnd>(element, state, true);
    let state = state.clone();
    element.on_action(move |_: &SelectStep, window, cx| step(&state, window, cx))
}

fn on_move<A: Action>(element: Div, state: &Entity<TextareaState>, to_end: bool) -> Div {
    let state = state.clone();
    element.on_action(move |_: &A, _, cx| {
        state.update(cx, |state, cx| {
            let to = row_target(state, to_end);
            state.set_selected_range(to..to, cx);
        })
    })
}

fn on_select<A: Action>(element: Div, state: &Entity<TextareaState>, to_end: bool) -> Div {
    let state = state.clone();
    element.on_action(move |_: &A, window, cx| {
        let target = row_target(state.read(cx), to_end);
        cx.set_global(Stepping { input: state.entity_id(), target, last: None });
        window.dispatch_action(Box::new(SelectStep), cx);
    })
}

/// A selection on its way to `target`: gpui-component can't set one that
/// ends before it starts, so ⇧⌘← takes it there one ⇧← at a time.
struct Stepping {
    input: EntityId,
    target: usize,
    /// Where the caret was at the last step, to stop if it can't move.
    last: Option<usize>,
}

impl Global for Stepping {}

fn step(state: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    let cursor = state.read(cx).cursor();
    let Some(stepping) = cx.try_global::<Stepping>() else { return };
    let (input, target, last) = (stepping.input, stepping.target, stepping.last);
    if input != state.entity_id() || cursor == target || last == Some(cursor) {
        cx.remove_global::<Stepping>();
        return;
    }
    cx.set_global(Stepping { input, target, last: Some(cursor) });
    if cursor > target {
        window.dispatch_action(Box::new(SelectLeft), cx);
    } else {
        window.dispatch_action(Box::new(SelectRight), cx);
    }
    window.dispatch_action(Box::new(SelectStep), cx);
}

/// Where ⌘→ (`to_end`) or ⌘← takes the caret: the end or start of the row
/// it is drawn on, or of its line when it is already there.
fn row_target(state: &TextareaState, to_end: bool) -> usize {
    let text = state.value();
    let cursor = state.cursor();
    let line = line_at(&text, cursor);
    let row = row_at(state, &text, cursor, line.clone());
    match to_end {
        true if row.end != cursor => row.end,
        true => line.end,
        false if row.start != cursor => row.start,
        false => line.start,
    }
}

/// The logical line `offset` is on, without its newline.
fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |ix| ix + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |ix| offset + ix);
    start..end
}

/// The places in `line` drawn on the same row as `offset`: where its row
/// starts, and the last place before its row ends (before the space it
/// wrapped at; the place after it is drawn at the start of the next row).
/// The whole line when it isn't laid out.
fn row_at(state: &TextareaState, text: &str, offset: usize, line: Range<usize>) -> Range<usize> {
    let top = |offset: usize| state.range_to_bounds(&(offset..offset)).map(|bounds| bounds.top());
    let Some(row_top) = top(offset) else { return line };
    let on_row = |place: &usize| top(*place).is_some_and(|y| (y - row_top).abs() < px(1.));
    let places: Vec<usize> = (line.start..=line.end).filter(|ix| text.is_char_boundary(*ix)).collect();
    let at = places.partition_point(|place| *place < offset);
    // Rows go down as the offset grows: the row is a run of places.
    let first = places[..at].partition_point(|place| !on_row(place));
    let last = at + places[at..].partition_point(on_row);
    places[first]..places[last.max(at + 1) - 1]
}
