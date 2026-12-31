//! What Generate with Reference Image asks once an image is picked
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
use crate::{ai_gate, dropdown, theme};

/// The command's name, everywhere.
pub const LABEL: &str = "Generate with Reference Image";

/// What has to be ticked before a person's photo is sent.
pub const CONSENT: &str = "This is me, or the person has given me permission to use their photo like this, including \
     sending it to OpenAI.";

/// The title when the image is a person's photo.
pub const PERSON_TITLE: &str = "Use a photo of a real person";

/// What a person's photo is never for ([`crate::art::prompt::PERSON_SAFETY`]
/// asks the model).
pub const NEVER: &str =
    "Never use this for nude, sexual or humiliating images of anyone. The app asks the AI not to make them.";

pub enum PhotoEvent {
    Generate,
    Cancel,
}

pub struct PhotoDialog {
    image: Arc<Photo>,
    /// The picked file's name, to see it is the right one.
    file: SharedString,
    card: SharedString,
    /// Who gets the image, as they were told
    /// ([`crate::art::model_line::recipient`]).
    recipient: String,
    role: Role,
    take: Entity<InputState>,
    /// The example shown in `take` while it's empty ([`Role::example`]).
    example: &'static str,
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

/// The selector of `role`'s item in the menu, for tests.
pub fn role_selector(role: Role) -> String {
    format!("reference-role-{role:?}")
}

impl PhotoDialog {
    pub fn new(
        image: Photo,
        file: SharedString,
        card: SharedString,
        recipient: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let take = cx.new(|cx| InputState::new(window, cx).placeholder(Role::default().example()));
        Self {
            image: Arc::new(image),
            file,
            card,
            recipient,
            role: Role::default(),
            take,
            example: Role::default().example(),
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
    fn ready(&self, cx: &App) -> bool {
        !ai_gate::off(cx).image && (self.consent || !self.role.needs_consent())
    }

    /// The title for the role picked.
    pub fn title(&self) -> &'static str {
        if self.role.needs_consent() { PERSON_TITLE } else { LABEL }
    }

    /// What the dialog says of the image, a paragraph each.
    pub fn notice(&self) -> Vec<String> {
        let (card, recipient) = (&self.card, &self.recipient);
        if self.role.needs_consent() {
            return vec![
                format!("The person in this photo becomes the main character in the art for {card}."),
                format!(
                    "The photo is sent to {recipient} to create the image, and is handled under their terms. This \
                     app doesn't save the photo; next time you choose it again."
                ),
                NEVER.into(),
            ];
        }
        vec![format!(
            "The image is sent to {recipient} to create the art, and is handled under their terms. This app doesn't \
             save the image; next time you choose it again."
        )]
    }

    /// The image and what it is for, if it can be sent and `recipient` is
    /// the one the person was told of; with another, they are told of that
    /// and asked again.
    pub fn agreed(&mut self, recipient: &str, cx: &mut Context<Self>) -> Option<RoleImage> {
        if self.recipient != recipient {
            self.recipient = recipient.to_string();
            self.consent = false;
            cx.notify();
            return None;
        }
        let take = self.take.read(cx).value();
        self.ready(cx).then(|| RoleImage::new(self.image.clone(), self.role, &take))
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
    pub fn example(&self) -> &'static str {
        self.example
    }

    #[cfg(test)]
    pub fn role(&self) -> Role {
        self.role
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(PhotoEvent::Cancel),
            "enter" if self.ready(cx) => cx.emit(PhotoEvent::Generate),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The example under "What to take from it" follows the role.
        let example = self.role.example();
        if self.example != example {
            self.example = example;
            self.take.update(cx, |take, cx| take.set_placeholder(example, window, cx));
        }
        let colors = theme::colors(cx);
        let note = |text: String| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text);
        let field = |label: &'static str| div().w(px(150.)).flex_none().child(label);
        // Its text is its id, for the tests to find.
        let says = |text: String| {
            let text = SharedString::from(text);
            div().id(text.clone()).child(text).test_support()
        };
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
                    .child(says(self.title().into()).flex_1().font_weight(FontWeight::SEMIBOLD))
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
                    .when(!person, |el| el.child(format!("New art for {}", self.card)))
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
                    // For a person the notice below says it.
                    .when(!person, |el| el.child(note(self.role.hint().into())))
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
                    .children(self.notice().into_iter().map(|text| says(text).pt_1()))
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
                            .disabled(!self.ready(cx))
                            .when_some(ai_gate::hint(ai_gate::Need::Image, cx), |button, hint| button.tooltip(hint))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PhotoEvent::Generate))),
                    ),
            )
    }
}
