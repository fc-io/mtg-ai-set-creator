//! Typing into text fields with the app's keys bound: no global binding
//! takes a character typed through Option on macOS (Option+[ is å on
//! Swedish-on-US layouts), and dead keys compose.

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, EntityInputHandler as _, KeyBinding, TestAppContext, VisualTestContext};

use super::tests::{card, workspace};

/// A set with alpha, the app's keys bound, and the flag note prompt
/// open for alpha; returns its text field (and the set's folder, to keep).
fn flag_note(cx: &mut TestAppContext) -> (&mut VisualTestContext, Entity<InputState>, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.flag_for_review(vec![alpha], window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let input = workspace
        .read_with(cx, |this, cx| this.palette.as_ref().expect("the flag note prompt").view.read(cx).query().clone());
    (cx, input, dir)
}

fn value(input: &Entity<InputState>, cx: &mut VisualTestContext) -> String {
    input.read_with(cx, |input, _| input.value().to_string())
}

#[gpui_kit::test]
fn option_bracket_types_a_ring_into_the_flag_note(cx: &mut TestAppContext) {
    let (cx, input, _dir) = flag_note(cx);
    cx.simulate_keystrokes("alt-[->å alt-]->Å");
    assert_eq!(value(&input, cx), "åÅ");
}

#[gpui_kit::test]
fn a_dead_key_composes_in_the_flag_note(cx: &mut TestAppContext) {
    let (cx, input, _dir) = flag_note(cx);
    // Option+u marks ¨, then u replaces it with ü, as macOS's IME does.
    input.update_in(cx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "¨", Some(1..1), window, cx);
        input.replace_text_in_range(None, "ü", window, cx);
    });
    assert_eq!(value(&input, cx), "ü");
}

/// A set with alpha, the app's keys bound, and alpha open on its Review
/// view; returns its comment box focused.
fn review_box(cx: &mut TestAppContext) -> (&mut VisualTestContext, Entity<TextareaState>, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_review(alpha.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&alpha, cx).unwrap());
    let input = tab.update_in(cx, |tab, window, cx| tab.review_input(window, cx));
    (cx, input, dir)
}

#[gpui_kit::test]
fn option_bracket_and_dead_keys_type_into_a_review_comment(cx: &mut TestAppContext) {
    let (cx, input, _dir) = review_box(cx);
    cx.simulate_keystrokes("alt-[->å alt-\'->æ");
    input.update_in(cx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "¨", None, window, cx);
        input.replace_text_in_range(None, "ö", window, cx);
    });
    assert_eq!(input.read_with(cx, |input, _| input.value().to_string()), "åæö");
    // Shift+Enter is a new line; Enter sends (and empties the box).
    cx.simulate_keystrokes("shift-enter x");
    assert_eq!(input.read_with(cx, |input, _| input.value().to_string()), "åæö\nx");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(input.read_with(cx, |input, _| input.value().to_string()), "");
}

#[gpui_kit::test]
fn no_global_binding_is_option_with_a_printable_key(cx: &mut TestAppContext) {
    cx.update(super::bind_keys);
    let bindings: Vec<KeyBinding> = cx.update(|cx| cx.key_bindings().borrow().bindings().cloned().collect());
    for binding in bindings.iter().filter(|binding| binding.predicate().is_none()) {
        // A chord's later keys only count once its first was pressed.
        if let Some(keys) = binding.keystrokes().first() {
            let printable = keys.inner().key.chars().count() == 1;
            let (control, platform) = (keys.inner().modifiers.control, keys.inner().modifiers.platform);
            assert!(!printable || control || platform, "{keys} would take a character typed in a text field");
        }
    }
}

#[gpui_kit::test]
fn quotes_and_brackets_type_alone_in_the_toml_and_markdown_editors(cx: &mut TestAppContext) {
    use gpui_kit::component::input::EditorState;
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    for language in ["toml", "markdown", ""] {
        let editor = workspace.update_in(cx, |_, window, cx| {
            cx.new(|cx| {
                let editor = EditorState::new(window, cx);
                if language.is_empty() { editor } else { editor.language(language) }
            })
        });
        for typed in ["\"", "(", "[", "{", "'"] {
            editor.update_in(cx, |editor, window, cx| editor.replace_text_in_range(None, typed, window, cx));
        }
        let text = editor.read_with(cx, |editor, _| editor.value().to_string());
        assert_eq!(text, "\"([{'", "{language}: no closing pairs added");
    }
}
