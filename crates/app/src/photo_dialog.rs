//! What Generate with Reference asks once an image is picked
//! (`docs/art.md`): what to use it for ([`Role`]), what to take from it,
//! who gets it, that the app doesn't save it and, for a person, the box to
//! tick before it can be sent. Asked for every image; no answer is stored.
//! The dialog holds the image, so closing it drops it. The workspace
//! (`workspace/photo_art.rs`) carries out what it emits.

use std::sync::Arc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::art::photo::Photo;
use crate::art::role::{Role, RoleImage};
use crate::{dropdown, theme};

/// The command's name, everywhere.
pub const LABEL: &str = "Generate with Reference";

/// What has to be ticked before a person's photo is sent.
pub const CONSENT: &str = "This is me, or I have the person's permission, and they're an adult.";

pub enum PhotoEvent {
    Generate,
    Cancel,
}

pub struct PhotoDialog {
    image: Arc<Photo>,
    /// The picked file's name, to see it is the right one.
    file: SharedString,
    card: SharedString,
    /// The art backend's name when it was asked ([`recipient`]).
    backend: String,
    role: Role,
    take: Entity<InputState>,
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
    format!("{name} can't use a reference image. Switch to Codex or OpenAI in Settings ▸ AI.")
}

/// Who gets the image with the art backend `name`: Codex's images are
/// drawn by OpenAI too.
pub fn recipient(name: &str) -> String {
    if name.starts_with("Codex") { format!("OpenAI, through {name},") } else { name.to_string() }
}

/// The selector of `role`'s item in the menu, for tests.
pub fn role_selector(role: Role) -> String {
    format!("reference-role-{role:?}")
}

impl PhotoDialog {
    pub fn new(
        image: Photo,
        file: SharedString,
        card: SharedString,
        backend: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let take = cx.new(|cx| InputState::new(window, cx).placeholder("Such as: only the sword"));
        Self {
            image: Arc::new(image),
            file,
            card,
            backend,
            role: Role::default(),
            take,
            consent: false,
            focus: cx.focus_handle(),
        }
    }

    /// Picks what the image is for. A tick given for another role is gone.
    pub fn set_role(&mut self, role: Role, cx: &mut Context<Self>) {
        if self.role != role {
            self.role = role;
            self.consent = false;
            cx.notify();
        }
    }

    /// Whether Generate can be pressed.
    fn ready(&self) -> bool {
        self.consent || !self.role.needs_consent()
    }

    /// The image and what it is for, if it can be sent and `backend` is
    /// the one the person was told of; with another, they are told of that
    /// and asked again.
    pub fn agreed(&mut self, backend: &str, cx: &mut Context<Self>) -> Option<RoleImage> {
        if self.backend != backend {
            self.backend = backend.to_string();
            self.consent = false;
            cx.notify();
            return None;
        }
        let take = self.take.read(cx).value();
        self.ready().then(|| RoleImage::new(self.image.clone(), self.role, &take))
    }

    #[cfg(test)]
    pub fn held(&self) -> std::sync::Weak<Photo> {
        Arc::downgrade(&self.image)
    }

    #[cfg(test)]
    pub fn take_input(&self) -> Entity<InputState> {
        self.take.clone()
    }

    #[cfg(test)]
    pub fn role(&self) -> Role {
        self.role
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(PhotoEvent::Cancel),
            "enter" if self.ready() => cx.emit(PhotoEvent::Generate),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn role_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (this, current) = (cx.entity().downgrade(), self.role);
        Button::new("reference-role").label(current.label()).outline().small().dropdown_caret(true).dropdown_menu(
            move |mut menu, _, _| {
                for role in Role::ALL {
                    let this = this.clone();
                    let item = dropdown::tagged_choice(role.label(), role == current, move || role_selector(role));
                    menu = menu.item(item.on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |dialog, cx| dialog.set_role(role, cx)).ok();
                    }));
                }
                menu
            },
        )
    }
}

impl Render for PhotoDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let note = |text: String| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text);
        let field = |label: &'static str| div().w(px(150.)).flex_none().child(label);
        let person = self.role.needs_consent();
        div()
            .id("photo-dialog")
            .key_context("PhotoDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(520.))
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
                    .child(format!("New art for {}", self.card))
                    .child(note(format!("{} · {} × {}", self.file, self.image.width, self.image.height)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .pt_1()
                            .child(field("Use it for"))
                            .child(self.role_menu(cx)),
                    )
                    .child(note(self.role.hint().into()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .pt_1()
                            .child(field("What to take from it"))
                            .child(div().flex_1().child(Input::new(&self.take).small())),
                    )
                    .child(note("Optional. The card's art prompt and art style decide the rest.".into()))
                    .child(div().pt_1().child(format!(
                        "The image is sent to {} to make this art. This app doesn't save it: next time, you pick it \
                         again.",
                        recipient(&self.backend)
                    )))
                    .when(!person, |el| el.child(note("For a person's likeness, choose Main character.".into())))
                    .when(person, |el| {
                        el.child(div().pt_1().child(
                            Checkbox::new("photo-consent").label(CONSENT).checked(self.consent).on_click(cx.listener(
                                |this, on: &bool, _, cx| {
                                    this.consent = *on;
                                    cx.notify();
                                },
                            )),
                        ))
                    }),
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
                            .disabled(!self.ready())
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PhotoEvent::Generate))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_who_gets_the_image() {
        assert_eq!(super::recipient("Codex (ChatGPT)"), "OpenAI, through Codex (ChatGPT),");
        assert_eq!(super::recipient("OpenAI gpt-image-2.6-sunburst"), "OpenAI gpt-image-2.6-sunburst");
    }
}
