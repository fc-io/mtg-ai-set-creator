//! The TOML view: gpui-component's code editor in One Dark.

use gpui_kit::base::input::{DiagnosticColors, InputEditorStyle};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Editor as CodeEditor, EditorState};
use gpui_kit::*;

use crate::theme;

/// `state` in gpui-component's code editor, in the buffer font and One
/// Dark's editor colours, as forska's editor tabs draw it; `read_only`
/// takes no edits (a read-only tab).
pub(super) fn render_code_editor(state: &Entity<EditorState>, read_only: bool, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let style_state = state.clone();
    div()
        .id("toml-editor")
        .key_context("TomlEditor")
        .relative()
        .size_full()
        .bg(colors.editor_background)
        // gpui-component sets its style as it lays the editor out; this
        // replaces it before the editor prepaints, when it reads it.
        .child(
            canvas(
                move |_, _, cx| {
                    let style = one_dark_editor_style(cx);
                    style_state.update(cx, |state, _| state.set_editor_style(style));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0(),
        )
        .child(
            CodeEditor::new(state)
                .appearance(false)
                .bordered(false)
                .readonly(read_only)
                .size_full()
                .font_family(theme::BUFFER_FONT_FAMILY)
                .text_size(theme::BUFFER_FONT_SIZE)
                .line_height(relative(theme::BUFFER_LINE_HEIGHT)),
        )
}

fn one_dark_editor_style(cx: &App) -> InputEditorStyle {
    let theme = cx.theme();
    let status = &theme.highlight_theme.style.status;
    InputEditorStyle {
        foreground: rgb(0xacb2be).into(),
        muted_foreground: rgb(0x4e5a5f).into(),
        background: theme::colors(cx).editor_background,
        border: theme.border,
        selection: theme.selection,
        caret: theme.caret,
        diagnostics: DiagnosticColors {
            error: status.error(cx),
            warning: status.warning(cx),
            info: status.info(cx),
            hint: status.hint(cx),
        },
        highlight_styles: theme.highlight_theme.clone(),
        editor_invisible: theme.highlight_theme.style.editor_invisible,
        editor_active_line: theme.highlight_theme.style.editor_active_line,
        editor_gutter_background: theme.highlight_theme.style.editor_gutter_background,
        fold_icon_renderer: None,
    }
}
