//! Typing into text fields with the app's keys bound: no global binding
//! takes a character typed through Option on macOS (Option+[ is å on
//! Swedish-on-US layouts), and dead keys compose.

use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, EntityInputHandler as _, KeyBinding, TestAppContext, VisualTestContext};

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
