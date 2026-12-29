//! What Generate with Reference asks once a photo is picked
//! (`docs/art.md`): who gets the photo, that the app doesn't save it, and
//! the box to tick before it can be sent. Asked for every photo; no answer
//! is stored. The dialog holds the photo, so closing it drops it. The
//! workspace (`workspace/photo_art.rs`) carries out what it emits.

use std::sync::Arc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::*;

use crate::art::photo::Photo;
use crate::theme;

/// The command's name, everywhere.
pub const LABEL: &str = "Generate with Reference";

/// What has to be ticked before the photo is sent.
pub const CONSENT: &str = "This is me, or I have the person's permission, and they're an adult.";

pub enum PhotoEvent {
    Generate,
    Cancel,
}

pub struct PhotoDialog {
    photo: Arc<Photo>,
    /// The picked file's name, to see it is the right one.
    file: SharedString,
    card: SharedString,
    /// The art backend's name when it was asked ([`recipient`]).
    backend: String,
    consent: bool,
    focus: FocusHandle,
}

impl EventEmitter<PhotoEvent> for PhotoDialog {}

impl Focusable for PhotoDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Why the art backend `name`, which takes no images, can't do this: the
/// grayed-out row's tooltip.
pub fn refusal(name: &str) -> String {
    format!("{name} can't use a photo. Switch to Codex or OpenAI in Settings ▸ AI.")
}

/// Who gets the photo with the art backend `name`: Codex's images are
/// drawn by OpenAI too.
pub fn recipient(name: &str) -> String {
    if name.starts_with("Codex") { format!("OpenAI, through {name},") } else { name.to_string() }
}

impl PhotoDialog {
    pub fn new(photo: Photo, file: SharedString, card: SharedString, backend: String, cx: &mut Context<Self>) -> Self {
        Self { photo: Arc::new(photo), file, card, backend, consent: false, focus: cx.focus_handle() }
    }

    /// The photo, if the box is ticked and `backend` is the one the person
    /// was told of; with another, they are told of that and asked again.
    pub fn agreed(&mut self, backend: &str, cx: &mut Context<Self>) -> Option<Arc<Photo>> {
        if self.backend != backend {
            self.backend = backend.to_string();
            self.consent = false;
            cx.notify();
        }
        self.consent.then(|| self.photo.clone())
    }

    #[cfg(test)]
    pub fn held(&self) -> std::sync::Weak<Photo> {
        Arc::downgrade(&self.photo)
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(PhotoEvent::Cancel),
            "enter" if self.consent => cx.emit(PhotoEvent::Generate),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for PhotoDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let note = |text: String| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text);
        div()
            .id("photo-dialog")
            .key_context("PhotoDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(480.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(LABEL))
                    .child(
                        Button::new("photo-close")
                            .label("×")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PhotoEvent::Cancel))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .child(format!("The person in this photo will be the main character of {}'s art.", self.card))
                    .child(note(format!("{} · {} × {}", self.file, self.photo.width, self.photo.height)))
                    .child(format!(
                        "The photo is sent to {} to make this image. This app doesn't save it: next time, you \
                         pick it again.",
                        recipient(&self.backend)
                    ))
                    .child(note("The finished art is saved in the set, like any other art.".into()))
                    .child(div().pt_1().child(
                        Checkbox::new("photo-consent").label(CONSENT).checked(self.consent).on_click(cx.listener(
                            |this, on: &bool, _, cx| {
                                this.consent = *on;
                                cx.notify();
                            },
                        )),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .px_4()
                    .pb_3()
                    .child(
                        Button::new("photo-cancel")
                            .label("Cancel")
                            .ghost()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PhotoEvent::Cancel))),
                    )
                    .child(
                        Button::new("photo-generate")
                            .label("Generate")
                            .primary()
                            .disabled(!self.consent)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PhotoEvent::Generate))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_who_gets_the_photo() {
        assert_eq!(super::recipient("Codex (ChatGPT)"), "OpenAI, through Codex (ChatGPT),");
        assert_eq!(super::recipient("OpenAI gpt-image-2.6-sunburst"), "OpenAI gpt-image-2.6-sunburst");
    }
}
