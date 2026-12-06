//! New Set… (a set made in the sets folder under the name typed in
//! [`crate::set_dialog`], with the default card template copied in, then
//! opened), the dialog it shares with New Set from Sample… and Duplicate
//! Set… ([`super::duplicate_set`]), and Copy Default Template (the
//! template copied into the open set, keeping what it has).

use super::*;
use crate::set_dialog::{Kind, Request, SetDialog, SetDialogEvent};

actions!(workspace, [NewSet, EjectTemplate]);

impl Workspace {
    /// Asks for the new set's name; it goes in the sets folder.
    pub(super) fn new_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_set_dialog(Kind::New, window, cx);
    }

    /// The new set dialog over the window, for `kind`.
    pub(super) fn show_set_dialog(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher = None;
        self.palette = None;
        let dialog = cx.new(|cx| SetDialog::new(kind.clone(), crate::project::sets_dir(), window, cx));
        self._subscriptions.push(cx.subscribe_in(&dialog, window, move |this, dialog, event, window, cx| {
            match event {
                SetDialogEvent::Dismiss => this.close_set_dialog(window, cx),
                SetDialogEvent::Create(request) => match &kind {
                    Kind::New => this.create_set(request.clone(), dialog.clone(), window, cx),
                    Kind::FromSample => {
                        this.close_set_dialog(window, cx);
                        this.new_set_from_sample_at(request.dir.clone(), request.name.clone(), window, cx);
                    }
                    Kind::Duplicate(_) => this.run_duplicate(request.clone(), dialog.clone(), window, cx),
                },
            }
            cx.notify();
        }));
        dialog.update(cx, |dialog, cx| dialog.focus_handle(cx).focus(window, cx));
        self.set_dialog = Some(dialog);
        cx.notify();
    }

    pub(super) fn close_set_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_dialog = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Makes the set the dialog asked for and opens it.
    fn create_set(&mut self, request: Request, dialog: Entity<SetDialog>, window: &mut Window, cx: &mut Context<Self>) {
        match project::init(&request.dir, Some(&request.name), None) {
            Ok(_) => {
                self.close_set_dialog(window, cx);
                self.open_project(request.dir, window, cx);
                self.notice = Some("New set, with the default card template in template/".into());
            }
            Err(err) => dialog.update(cx, |dialog, cx| dialog.failed(format!("Couldn't make the set: {err:#}"), cx)),
        }
    }

    pub(super) fn render_set_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.set_dialog.clone()?;
        Some(
            div()
                .id("set-dialog-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(48.))
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_set_dialog(window, cx)))
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }

    /// Copies the default card template into the set's `template/`,
    /// never over a file that is there.
    pub(super) fn eject_template(&mut self, _: &EjectTemplate, _: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        self.notice = Some(match project::eject_template(&root) {
            Ok(written) if written.is_empty() => "template/ already has every file of the default".into(),
            Ok(written) => format!("Copied {} files of the default card template into template/", written.len()).into(),
            Err(err) => format!("Couldn't copy the template: {err}").into(),
        });
        self.expanded.insert(root.join(card_render::template::DIR));
        self.refresh_entries_from(cx);
        cx.notify();
    }
}
