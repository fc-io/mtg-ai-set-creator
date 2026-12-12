use gpui_kit::base::input::InputBaseState;
use gpui_kit::component::input::{Editor, EditorState, InputModeKind, TextareaState};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};

use super::line_at;

#[test]
fn line_at_leaves_out_the_newlines() {
    let text = "one\ntwo\n\nthree";
    assert_eq!(line_at(text, 0), 0..3);
    assert_eq!(line_at(text, 3), 0..3);
    assert_eq!(line_at(text, 5), 4..7);
    assert_eq!(line_at(text, 8), 8..8);
    assert_eq!(line_at(text, text.len()), 9..14);
}

/// A text box and a code editor as the card tab has it (soft wrap on),
/// narrow enough for long lines to wrap.
struct Boxes {
    area: Entity<TextareaState>,
    editor: Entity<EditorState>,
}

impl Render for Boxes {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(300.))
            .flex()
            .flex_col()
            .child(super::textarea(&self.area))
            .child(div().h(px(300.)).child(Editor::new(&self.editor)))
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
        let view = cx.new(|cx| Boxes {
            area: cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 20).default_value(text.clone())),
            editor: cx.new(|cx| EditorState::new(window, cx).soft_wrap(true).line_number(true).default_value(text)),
        });
        boxes = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.update(|window, cx| window.render_frame(cx));
    (boxes.unwrap(), cx)
}

const LINE_END: &str = if cfg!(target_os = "macos") { "cmd-right" } else { "end" };

/// Where `LINE_END` takes the caret from `from`, pressed `times`.
fn line_end_from<M: InputModeKind>(
    state: &Entity<InputBaseState<M>>,
    from: usize,
    times: usize,
    cx: &mut VisualTestContext,
) -> usize {
    state.update_in(cx, |state, window, cx| {
        state.focus(window, cx);
        state.set_selected_range(from..from, cx);
    });
    for _ in 0..times {
        cx.update(|window, cx| window.press(LINE_END, cx));
    }
    state.read_with(cx, |state, _| state.cursor())
}

#[gpui_kit::test]
fn the_text_box_and_the_code_editor_stop_where_a_line_wraps(cx: &mut TestAppContext) {
    let text = format!("one\n{}end\nthree", "word ".repeat(40));
    let line_end = text.len() - "\nthree".len();
    let (boxes, cx) = boxes(&text, cx);
    let (area, editor) = boxes.read_with(cx, |boxes, _| (boxes.area.clone(), boxes.editor.clone()));
    for (name, first, second) in [
        ("text box", line_end_from(&area, 4, 1, cx), line_end_from(&area, 4, 2, cx)),
        ("code editor", line_end_from(&editor, 4, 1, cx), line_end_from(&editor, 4, 2, cx)),
    ] {
        assert!(4 < first && first < line_end, "{name}: the first row's end, not {first}");
        assert_eq!(second, line_end, "{name}: pressed again, the line's end");
    }
}
