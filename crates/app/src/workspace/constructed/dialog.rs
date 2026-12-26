//! New Format… and Edit Sets…: picking the sets a format's decks are built
//! from, over the window as the editor's own questions are. A new format is
//! named after its sets ("SWE + NOR"), renamable from then on.

use gpui_kit::prelude::FluentBuilder as _;

use super::*;
use crate::constructed_view::set_toggle;
use crate::theme;

/// The sets picked for a new format, or a format's new sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::workspace) struct SetsDialog {
    /// The format whose sets change; `None` for a new format.
    pub editing: Option<String>,
    pub codes: Vec<String>,
}

impl Workspace {
    /// New Format…: asks for its sets.
    pub(in crate::workspace) fn ask_new_format(&mut self, cx: &mut Context<Self>) {
        self.show_sets_dialog(Some(SetsDialog::default()), cx);
    }

    /// Edit Sets…: the format's, to change.
    pub(in crate::workspace) fn ask_format_sets(&mut self, folder: &str, cx: &mut Context<Self>) {
        let codes = self.format(folder).map(|format| format.sets.clone()).unwrap_or_default();
        self.show_sets_dialog(Some(SetsDialog { editing: Some(folder.to_owned()), codes }), cx);
    }

    pub(super) fn show_sets_dialog(&mut self, dialog: Option<SetsDialog>, cx: &mut Context<Self>) {
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.dialog = dialog;
        }
        cx.notify();
    }

    /// The dialog's button: makes the format, or gives it its new sets.
    fn finish_sets_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.constructed.as_mut().and_then(|c| c.dialog.take()) else { return };
        let result = match &dialog.editing {
            Some(folder) => self.set_format_sets(folder, &dialog.codes, window, cx),
            None => self.new_format(&dialog.codes, None, window, cx).map(drop),
        };
        if result.is_err() {
            // Still there, to try again.
            self.show_sets_dialog(Some(dialog), cx);
        }
        self.say_error(result, cx);
    }

    /// The dialog's keys, on the workspace's root: whether it took the key.
    pub(in crate::workspace) fn sets_dialog_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.constructed.as_ref().is_none_or(|c| c.dialog.is_none()) {
            return false;
        }
        match key {
            "enter" => self.finish_sets_dialog(window, cx),
            "escape" => self.show_sets_dialog(None, cx),
            _ => return false,
        }
        true
    }

    pub(in crate::workspace) fn render_sets_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let constructed = self.constructed.as_ref()?;
        let dialog = constructed.dialog.as_ref()?;
        let colors = theme::colors(cx);
        let title = match &dialog.editing {
            Some(folder) => {
                format!("Edit Sets of {}", self.format(folder).map_or(folder.as_str(), |f| f.name.as_str()))
            }
            None => "New Format".to_owned(),
        };
        let mut toggles = div().flex().flex_row().flex_wrap().gap_2();
        for (ix, set) in constructed.sets.list().iter().enumerate() {
            let on = dialog.codes.contains(&set.code);
            let (code, missing) = (set.code.clone(), set.is_missing());
            toggles = toggles.child(set_toggle(("dialog-set", ix), set, on, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(dialog) = this.constructed.as_mut().and_then(|c| c.dialog.as_mut()) {
                        if on {
                            dialog.codes.retain(|c| *c != code);
                        } else if !missing {
                            dialog.codes.push(code.clone());
                        }
                    }
                    cx.notify();
                },
            )));
        }
        if constructed.sets.list().is_empty() {
            toggles = toggles
                .child(div().text_color(colors.text_placeholder).child("No sets yet: open one in an editor window."));
        }
        let say = match &dialog.editing {
            Some(_) => "A format still named after its sets is named after its new ones.".to_owned(),
            None => format!(
                "It is called {}; rename it from its right-click menu or its format.toml.",
                card::play::auto_name(&dialog.codes)
            ),
        };
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let ok = if dialog.editing.is_some() { "Save" } else { "Create Format" };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_color(colors.text_muted).child("Pick the sets whose cards its decks are built from."))
            .child(toggles)
            .child(div().text_color(colors.text_muted).child(say))
            // What went wrong, where the person is looking.
            .when_some(self.notice.clone(), |el, notice| el.child(div().text_color(colors.text_accent).child(notice)));
        let buttons = div()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(colors.border_variant)
            .child(
                button("dialog-cancel", "Cancel", false)
                    .on_click(cx.listener(|this, _, _, cx| this.show_sets_dialog(None, cx))),
            )
            .child(
                button("dialog-ok", ok, true)
                    .on_click(cx.listener(|this, _, window, cx| this.finish_sets_dialog(window, cx))),
            );
        Some(
            div()
                .id("sets-dialog-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(80.))
                .bg(hsla(0., 0., 0., 0.35))
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.show_sets_dialog(None, cx)))
                .child(
                    div()
                        .debug_selector(|| "sets-dialog".into())
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(520.))
                        .flex()
                        .flex_col()
                        .bg(colors.panel_background)
                        .border_1()
                        .border_color(colors.border)
                        .rounded(px(8.))
                        .shadow_lg()
                        .text_size(theme::TEXT_UI_SIZE)
                        .text_color(colors.text)
                        .child(body)
                        .child(buttons),
                ),
        )
    }
}
