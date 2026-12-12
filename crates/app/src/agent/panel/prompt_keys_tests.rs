//! The prompt's keys, as Zed's message editor ([`crate::textarea_keys`]):
//! ⌘→ and ⌘← stop where a long line wraps (gpui-base, from our fork), then
//! at the line's ends.

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::tests::{Gate, panel};

const MAC: bool = cfg!(target_os = "macos");
const LINE_END: &str = if MAC { "cmd-right" } else { "end" };
const LINE_START: &str = if MAC { "cmd-left" } else { "home" };
const SELECT_LINE_END: &str = if MAC { "shift-cmd-right" } else { "shift-end" };
const SELECT_LINE_START: &str = if MAC { "shift-cmd-left" } else { "shift-home" };
const TEXT_END: &str = if MAC { "cmd-down" } else { "ctrl-end" };
const TEXT_START: &str = if MAC { "cmd-up" } else { "ctrl-home" };
const SELECT_TEXT_END: &str = if MAC { "cmd-shift-down" } else { "ctrl-shift-end" };
const DELETE_WORD: &str = if MAC { "alt-backspace" } else { "ctrl-backspace" };

/// The panel with the app's text box keys, its prompt focused and holding
/// `text` with the caret at `at`.
fn prompt<'a>(
    text: &str,
    at: usize,
    dir: &tempfile::TempDir,
    cx: &'a mut TestAppContext,
) -> (Entity<AgentPanel>, &'a mut VisualTestContext) {
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    cx.update(|_, cx| crate::textarea_keys::bind_keys(cx));
    panel.update_in(cx, |panel, window, cx| {
        panel.focus(window, cx);
        panel.composer.update(cx, |composer, cx| {
            composer.set_value(text.to_string(), window, cx);
            composer.set_selected_range(at..at, cx);
        });
    });
    cx.update(|window, cx| window.render_frame(cx));
    (panel, cx)
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.press(keys, cx));
    cx.run_until_parked();
}

fn selected(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> std::ops::Range<usize> {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).selected_range())
}

fn cursor(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> usize {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).cursor())
}

fn value(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string())
}

/// How far down `offset` is drawn.
fn top(panel: &Entity<AgentPanel>, offset: usize, cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).range_to_bounds(&(offset..offset)).unwrap().top())
}

/// How far down the caret is drawn.
fn caret_top(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    panel.read_with(cx, |panel, cx| panel.composer.read(cx).cursor_layout().unwrap().0.top())
}

/// The caret is drawn a little below its row's top; rows are a line apart.
fn on_row(caret: gpui_kit::Pixels, row: gpui_kit::Pixels) -> bool {
    (caret - row).abs() < gpui_kit::px(5.)
}

#[gpui_kit::test]
fn line_end_and_start_stay_on_the_caret_s_line(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, cx) = prompt("one\ntwo\nthree", 5, &dir, cx);
    press(LINE_END, cx);
    assert_eq!(cursor(&panel, cx), 7, "the end of two, not of the text");
    press(LINE_START, cx);
    assert_eq!(cursor(&panel, cx), 4);
    press(TEXT_END, cx);
    assert_eq!(cursor(&panel, cx), 13);
    press(TEXT_START, cx);
    assert_eq!(cursor(&panel, cx), 0);
    press(SELECT_TEXT_END, cx);
    assert_eq!(selected(&panel, cx), 0..13);
}

#[gpui_kit::test]
fn line_end_stops_where_a_long_line_wraps_then_at_its_end(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("one\n{}end\nthree", "word ".repeat(100));
    let line_end = text.len() - "\nthree".len();
    let (panel, cx) = prompt(&text, 4, &dir, cx);
    press(LINE_END, cx);
    let row_end = cursor(&panel, cx);
    assert!(4 < row_end && row_end < line_end, "the end of the first row, not {row_end}");
    assert_eq!(&text[row_end - 1..row_end], " ", "after the space it wrapped at");
    assert!(top(&panel, row_end, cx) > top(&panel, 4, cx), "the place that starts the next row");
    assert!(on_row(caret_top(&panel, cx), top(&panel, 4, cx)), "with the caret drawn on the first");
    press(LINE_END, cx);
    assert_eq!(cursor(&panel, cx), line_end, "pressed again: the end of the line");

    press(LINE_START, cx);
    let row_start = cursor(&panel, cx);
    assert!(4 < row_start && row_start < line_end, "the start of the last row, not {row_start}");
    assert_eq!(top(&panel, row_start, cx), top(&panel, line_end, cx));
    press(LINE_START, cx);
    assert_eq!(cursor(&panel, cx), 4, "pressed again: the start of the line");
}

#[gpui_kit::test]
fn select_to_line_end_and_start(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, cx) = prompt("one\ntwo\nthree", 5, &dir, cx);
    press(SELECT_LINE_END, cx);
    assert_eq!(selected(&panel, cx), 5..7);
    press(LINE_START, cx);
    press("right", cx);
    press("right", cx);
    // Backwards from 6: the caret at the start, so ⇧→ makes it smaller.
    press(SELECT_LINE_START, cx);
    assert_eq!(selected(&panel, cx), 4..6);
    assert_eq!(cursor(&panel, cx), 4);
    press("shift-right", cx);
    assert_eq!(selected(&panel, cx), 5..6);
}

#[gpui_kit::test]
fn select_to_line_end_stops_where_a_long_line_wraps(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("one\n{}end\nthree", "word ".repeat(100));
    let (panel, cx) = prompt(&text, 4, &dir, cx);
    press(SELECT_LINE_END, cx);
    let row_end = selected(&panel, cx).end;
    assert!(4 < row_end && row_end < text.len() - "end\nthree".len(), "the end of the first row, not {row_end}");
    assert_eq!(&text[row_end - 1..row_end], " ", "the space it wrapped at too");
    assert!(on_row(caret_top(&panel, cx), top(&panel, 4, cx)));
    assert_eq!(selected(&panel, cx).start, 4);
}

#[gpui_kit::test]
fn option_backspace_deletes_the_word_before(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, cx) = prompt("one\nmake two cards\nthree", 12, &dir, cx);
    press(DELETE_WORD, cx);
    assert_eq!(value(&panel, cx), "one\nmake  cards\nthree");
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn the_emacs_keys_move_and_delete(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, cx) = prompt("one\ntwo\nthree", 5, &dir, cx);
    press("ctrl-f", cx);
    assert_eq!(cursor(&panel, cx), 6);
    press("ctrl-b", cx);
    assert_eq!(cursor(&panel, cx), 5);
    press("ctrl-n", cx);
    assert_eq!(cursor(&panel, cx), 9);
    press("ctrl-p", cx);
    assert_eq!(cursor(&panel, cx), 5);
    press("ctrl-e", cx);
    assert_eq!(cursor(&panel, cx), 7);
    press("ctrl-a", cx);
    assert_eq!(cursor(&panel, cx), 4);
    press("ctrl-k", cx);
    assert_eq!(value(&panel, cx), "one\n\nthree", "ctrl-k deletes to the line's end");
    press("ctrl-k", cx);
    assert_eq!(value(&panel, cx), "one\nthree", "at its end, the newline");
    press("ctrl-d", cx);
    assert_eq!(value(&panel, cx), "one\nhree");
    press("ctrl-h", cx);
    assert_eq!(value(&panel, cx), "onehree");
}

#[gpui_kit::test]
fn enter_still_sends_and_shift_enter_breaks_the_line(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, cx) = prompt("hello", 5, &dir, cx);
    press("shift-enter", cx);
    assert_eq!(value(&panel, cx), "hello\n");
    press("enter", cx);
    assert_eq!(value(&panel, cx), "", "sent");
}
