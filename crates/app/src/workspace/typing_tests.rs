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

/// Send keys through the focused editor and its real popup, not the model.
#[gpui_kit::test]
fn card_completions_are_keyboard_accessible_and_saved(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    let path = card(&workspace, "alpha", cx);
    let tab = workspace.update_in(cx, |this, window, cx| {
        this.open_path(path.clone(), window, cx);
        let tab = this.active_card_tab().unwrap().clone();
        tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
        tab
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    };
    draw(cx);
    let press = |key: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.press(key, cx));
        draw(cx);
    };
    let end = if cfg!(target_os = "macos") { "cmd-down" } else { "ctrl-end" };
    let prefix = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    press(end, cx);
    for ch in ["r", "a", "r"] {
        cx.simulate_keystrokes(ch);
        draw(cx);
    }
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), format!("{prefix}rar"));
    press("enter", cx);
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), format!("{prefix}rarity = "));
    press("ctrl-space", cx);
    press("escape", cx);
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), format!("{prefix}rarity = "));
    press("ctrl-space", cx);
    press("down", cx);
    press("enter", cx);
    let expected = format!("{prefix}rarity = \"uncommon\"");
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), expected);
    assert_eq!(tab.read_with(cx, |tab, _| tab.card().unwrap().rarity.clone()).as_deref(), Some("uncommon"));
    tab.update(cx, |tab, cx| tab.write_now(cx));
    assert_eq!(std::fs::read_to_string(path).unwrap(), expected);

    // Typed values offer matches without the shortcut, with or without quotes.
    for (start, typed, result) in [
        ("rarity = ", "my", r#"rarity = "mythic""#),
        ("type_line = 'Legendary ", "Cr", "type_line = 'Legendary Creature'"),
        ("type_line = 'Creature — ", "Dra", "type_line = 'Creature — Dragon'"),
    ] {
        let name = "name = 'Björk'\n";
        tab.update_in(cx, |tab, window, cx| tab.set_text(&format!("{name}{start}"), window, cx));
        draw(cx);
        press(end, cx);
        for ch in typed.chars() {
            cx.update(|window, cx| window.input(&ch.to_string(), cx));
            draw(cx);
        }
        press("enter", cx);
        assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), format!("{name}{result}"));
    }
}

/// Keys typed in a deleted file's tab are kept, on closing it, as what the
/// person typed ([`Workspace::keep_unsaved_of_deleted`]; text set by the
/// agent is labelled otherwise).
#[gpui_kit::test]
fn keys_typed_in_a_deleted_files_tab_are_kept_as_typed(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    let path = card(&workspace, "alpha", cx);
    let tab = workspace.update_in(cx, |this, window, cx| {
        this.open_path(path.clone(), window, cx);
        let tab = this.active_card_tab().unwrap().clone();
        tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
        tab
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    };
    draw(cx);
    std::fs::remove_file(&path).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    let end = if cfg!(target_os = "macos") { "cmd-down" } else { "ctrl-end" };
    cx.update(|window, cx| window.press(end, cx));
    draw(cx);
    cx.simulate_keystrokes("x");
    draw(cx);
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).ends_with('x'));
    workspace.update_in(cx, |this, window, cx| {
        let ix = this.pane().active;
        this.close_tab(ix, window, cx);
    });
    cx.run_until_parked();
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().map(|notice| notice.to_string()));
    assert!(notice.as_deref().is_some_and(|notice| notice.contains("what you typed in it is kept")), "{notice:?}");
    let archive = card::archive::Archive::new(dir.path());
    assert!(archive.list().iter().any(|entry| entry.original == "card/alpha.toml"));
}
