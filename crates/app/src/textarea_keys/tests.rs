use gpui_kit::base::input::InputBaseState;
use gpui_kit::component::input::{Editor, EditorState, InputModeKind, TextareaState};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};

use super::{delete_range, line_at};

#[test]
fn line_at_leaves_out_the_newlines() {
    let text = "one\ntwo\n\nthree";
    assert_eq!(line_at(text, 0), 0..3);
    assert_eq!(line_at(text, 3), 0..3);
    assert_eq!(line_at(text, 5), 4..7);
    assert_eq!(line_at(text, 8), 8..8);
    assert_eq!(line_at(text, text.len()), 9..14);
}

#[test]
fn delete_range_takes_the_line_or_the_newline_at_its_edge() {
    let text = "one\ntwö\nthree";
    assert_eq!(delete_range(text, 6..6, false), 4..6);
    assert_eq!(delete_range(text, 6..6, true), 6..8);
    assert_eq!(delete_range(text, 4..4, false), 3..4, "at the start: the newline before");
    assert_eq!(delete_range(text, 8..8, true), 8..9, "at the end: the newline after");
    assert_eq!(delete_range(text, 0..0, false), 0..0);
    assert_eq!(delete_range(text, text.len()..text.len(), true), text.len()..text.len());
    assert_eq!(delete_range(text, 1..5, false), 1..5, "a selection is deleted as it is");
}

/// A text box and the card tab's code editors (soft wrap on; Markdown is
/// plain), narrow enough for long lines to wrap.
struct Boxes {
    area: Entity<TextareaState>,
    markdown: Entity<EditorState>,
    toml: Entity<EditorState>,
}

impl Render for Boxes {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(300.))
            .flex()
            .flex_col()
            .child(super::textarea(&self.area))
            .child(div().h(px(300.)).child(Editor::new(&self.markdown)))
            .child(div().h(px(300.)).child(Editor::new(&self.toml)))
    }
}

fn boxes<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<Boxes>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
    let mut boxes = None;
    let window = cx.add_window(|window, cx| {
        let text = text.to_string();
        let editor = |language: &str, window: &mut Window, cx: &mut gpui_kit::App| {
            let text = text.clone();
            cx.new(|cx| {
                let editor = EditorState::new(window, cx).soft_wrap(true).line_number(true).default_value(text);
                if language.is_empty() { editor } else { editor.language(language) }
            })
        };
        let view = cx.new(|cx| Boxes {
            area: cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 20).default_value(text.clone())),
            markdown: editor("", window, cx),
            toml: editor("toml", window, cx),
        });
        boxes = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.update(|window, cx| window.render_frame(cx));
    (boxes.unwrap(), cx)
}

const MAC: bool = cfg!(target_os = "macos");
const LINE_END: &str = if MAC { "cmd-right" } else { "end" };
const LINE_START: &str = if MAC { "cmd-left" } else { "home" };
const SELECT_TO_LINE_END: &str = if MAC { "shift-cmd-right" } else { "shift-end" };

/// The selection after pressing `keys` with the caret at `from`.
fn press<M: InputModeKind>(
    state: &Entity<InputBaseState<M>>,
    from: usize,
    keys: &[&str],
    cx: &mut VisualTestContext,
) -> std::ops::Range<usize> {
    state.update_in(cx, |state, window, cx| {
        state.focus(window, cx);
        state.set_selected_range(from..from, cx);
    });
    for key in keys {
        cx.update(|window, cx| window.press(key, cx));
    }
    state.read_with(cx, |state, _| state.selected_range())
}

/// Where `offset` is drawn without the caret's affinity, and where the
/// caret is drawn.
fn top<M: InputModeKind>(state: &Entity<InputBaseState<M>>, offset: usize, cx: &mut VisualTestContext) -> Pixels {
    state.read_with(cx, |state, _| state.range_to_bounds(&(offset..offset)).expect("laid out").top())
}

/// The caret is drawn a little below its row's top; rows are a line apart.
fn same_row(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(5.)
}

fn caret_top<M: InputModeKind>(state: &Entity<InputBaseState<M>>, cx: &mut VisualTestContext) -> Pixels {
    state.read_with(cx, |state, _| state.cursor_layout().expect("a caret").0.top())
}

/// A wrapped paragraph between two short lines: its start, where its
/// first row wraps (the place after the space, drawn on the second row)
/// and its end.
fn wrapped<M: InputModeKind>(state: &Entity<InputBaseState<M>>, text: &str, cx: &mut VisualTestContext) -> [usize; 3] {
    let start = "one\n".len();
    let end = text.len() - "\nthree".len();
    let first_row = top(state, start, cx);
    let wrap = (start..end).find(|ix| top(state, *ix, cx) != first_row).expect("the paragraph wraps");
    assert_eq!(&text[wrap - 1..wrap], " ", "lines wrap at a space");
    [start, wrap, end]
}

fn text() -> String {
    format!("one\n{}end\nthree", "word ".repeat(40))
}

#[gpui_kit::test]
fn line_end_stops_after_the_wrap_space_on_the_upper_row(cx: &mut TestAppContext) {
    let text = text();
    let (boxes, cx) = boxes(&text, cx);
    let area = boxes.read_with(cx, |boxes, _| boxes.area.clone());
    let [start, wrap, end] = wrapped(&area, &text, cx);
    let first_row = top(&area, start, cx);

    assert_eq!(press(&area, start + 2, &[LINE_END], cx), wrap..wrap, "after the space it wrapped at");
    assert!(same_row(caret_top(&area, cx), first_row), "drawn at the end of the upper row");
    assert_ne!(top(&area, wrap, cx), first_row, "the same place starts the next row");

    assert_eq!(press(&area, start + 2, &[LINE_END, LINE_END], cx), end..end, "pressed again: the line's end");
    assert_eq!(press(&area, start + 2, &[SELECT_TO_LINE_END], cx), start + 2..wrap);

    press(&area, start + 2, &[LINE_END], cx);
    cx.update(|window, cx| window.input("X", cx));
    let typed = area.read_with(cx, |area, _| area.value().to_string());
    assert_eq!(typed, format!("{}X{}", &text[..wrap], &text[wrap..]), "typing inserts there");
}

#[gpui_kit::test]
fn line_start_stops_at_the_start_of_the_row(cx: &mut TestAppContext) {
    let text = text();
    let (boxes, cx) = boxes(&text, cx);
    let area = boxes.read_with(cx, |boxes, _| boxes.area.clone());
    let [start, wrap, _] = wrapped(&area, &text, cx);
    let second_row = top(&area, wrap, cx);

    assert_eq!(press(&area, wrap + 3, &[LINE_START], cx), wrap..wrap, "the second row's start");
    assert!(same_row(caret_top(&area, cx), second_row), "drawn at the start of the lower row");
    assert_eq!(press(&area, wrap + 3, &[LINE_START, LINE_START], cx), start..start, "pressed again: the line's");
    // From the end of the first row, its start: the line's.
    assert_eq!(press(&area, start + 2, &[LINE_END, LINE_START], cx), start..start);
}

#[gpui_kit::test]
fn the_code_editors_stop_where_a_line_wraps_as_before(cx: &mut TestAppContext) {
    let text = text();
    let (boxes, cx) = boxes(&text, cx);
    let editors = boxes.read_with(cx, |boxes, _| [("Markdown", boxes.markdown.clone()), ("TOML", boxes.toml.clone())]);
    for (name, editor) in editors {
        let [start, wrap, end] = wrapped(&editor, &text, cx);
        let first = press(&editor, start, &[LINE_END], cx).start;
        assert!(start < first && first < end && first <= wrap, "{name}: the first row's end, not {first}");
        assert_eq!(press(&editor, start, &[LINE_END, LINE_END], cx), end..end, "{name}");
        assert_eq!(press(&editor, wrap + 3, &[LINE_START, LINE_START], cx), start..start, "{name}");
    }
}

/// Zed's ⌘⌫, ⌘⌦, ⌃A and ⌃E take the whole line; its ⌃K cuts to the end
/// of the row.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn whole_line_keys_ignore_the_wrapping(cx: &mut TestAppContext) {
    let text = text();
    let (boxes, cx) = boxes(&text, cx);
    let area = boxes.read_with(cx, |boxes, _| boxes.area.clone());
    let [start, wrap, end] = wrapped(&area, &text, cx);
    let value = |cx: &mut VisualTestContext| area.read_with(cx, |area, _| area.value().to_string());
    let reset = |cx: &mut VisualTestContext| area.update(cx, |area, cx| area.set_selected_range(0..text.len(), cx));

    assert_eq!(press(&area, wrap + 3, &["ctrl-a"], cx), start..start);
    assert_eq!(press(&area, start + 2, &["ctrl-e"], cx), end..end);

    press(&area, wrap + 3, &["cmd-backspace"], cx);
    assert_eq!(value(cx), format!("{}{}", &text[..start], &text[wrap + 3..]));
    cx.update(|window, cx| window.press("cmd-z", cx));
    assert_eq!(value(cx), text);

    reset(cx);
    press(&area, start + 2, &["cmd-delete"], cx);
    assert_eq!(value(cx), format!("{}{}", &text[..start + 2], &text[end..]));
    cx.update(|window, cx| window.press("cmd-z", cx));

    reset(cx);
    press(&area, start + 2, &["ctrl-k"], cx);
    assert_eq!(value(cx), format!("{}{}", &text[..start + 2], &text[wrap..]));
}
