//! Generate with Reference (`docs/art.md`): picks one image, asks
//! ([`crate::photo_dialog`]) and sends it with one art request for the
//! card. The image ([`crate::art::photo`]) is never kept here: the dialog
//! holds it, then the request, and it goes with them.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::Workspace;
use super::art_jobs::ArtOptions;
use crate::art::photo::Photo;
use crate::photo_dialog::{PhotoDialog, PhotoEvent, refusal};

/// The question over the window, and what it is for.
pub(super) struct PhotoArt {
    pub(super) dialog: Entity<PhotoDialog>,
    card: PathBuf,
    face: usize,
    prompt: usize,
    _events: Subscription,
}

impl Workspace {
    /// Asks for a photo for face `face` of the card at `path`, drawn from
    /// its art prompt `prompt`, then for the go-ahead.
    pub(super) fn pick_photo(
        &mut self,
        path: PathBuf,
        face: usize,
        prompt: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.art_backend.takes_references() {
            self.notice = Some(refusal(self.art_backend.name()).into());
            cx.notify();
            return;
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use Image".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.read_photo(file, path, face, prompt, window, cx)).ok();
        })
        .detach();
    }

    /// Reads the picked `file` in the background and asks about it.
    fn read_photo(
        &mut self,
        file: PathBuf,
        path: PathBuf,
        face: usize,
        prompt: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let read = cx.background_spawn(async move { Photo::read(&file) });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            this.update_in(cx, |this, window, cx| match read {
                Ok(photo) => this.ask_about_photo(photo, name, &path, face, prompt, window, cx),
                Err(err) => {
                    this.notice = Some(format!("{err:#}").into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    fn ask_about_photo(
        &mut self,
        photo: Photo,
        file: String,
        path: &Path,
        face: usize,
        prompt: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = self
            .card_tab_for(path, cx)
            .and_then(|tab| tab.read(cx).card().and_then(|card| card.face(face)).map(|card| card.name.clone()))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "this card".into());
        let recipient = crate::art::model_line::recipient(self.art_backend.as_ref());
        self.switcher = None;
        self.palette = None;
        let dialog = cx.new(|cx| PhotoDialog::new(photo, file.into(), card.into(), recipient, window, cx));
        let events = cx.subscribe_in(&dialog, window, |this, _, event: &PhotoEvent, window, cx| match event {
            PhotoEvent::Cancel => this.close_photo_dialog(window, cx),
            PhotoEvent::Generate => this.send_photo(window, cx),
        });
        dialog.read(cx).focus_handle(cx).focus(window, cx);
        self.photo_art = Some(PhotoArt { dialog, card: path.to_path_buf(), face, prompt, _events: events });
        cx.notify();
    }

    /// Closes the question, and drops the photo with it.
    fn close_photo_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.photo_art = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Generate: one version with the image, if the dialog agrees for the
    /// backend that draws now.
    fn send_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = &self.photo_art else { return };
        let recipient = crate::art::model_line::recipient(self.art_backend.as_ref());
        let Some(image) = asked.dialog.update(cx, |dialog, cx| dialog.agreed(&recipient, cx)) else { return };
        let (card, face, prompt) = (asked.card.clone(), asked.face, asked.prompt);
        self.close_photo_dialog(window, cx);
        // Another set was opened meanwhile: the card isn't this one's.
        if !card.starts_with(self.root(cx)) {
            return;
        }
        let options =
            ArtOptions { prompt, adopt: crate::art::batch::Adopt::Always, image: Some(image), ..Default::default() };
        if let Err(err) = self.generate_face_art_with(&card, face, 1, options, window, cx) {
            self.notice = Some(format!("{err:#}").into());
        }
        cx.notify();
    }

    /// Picks the `n`th role in the question ([`crate::screenshot`]).
    #[cfg(feature = "screenshot")]
    pub fn screenshot_role(&mut self, n: usize, cx: &mut Context<Self>) {
        if let (Some(asked), Some(role)) = (&self.photo_art, crate::art::role::Role::ALL.get(n)) {
            asked.dialog.update(cx, |dialog, cx| dialog.set_role(*role, cx));
        }
    }

    /// The question for the image `file` and the card open
    /// ([`crate::screenshot`]).
    #[cfg(feature = "screenshot")]
    pub fn screenshot_photo(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_card_tab() {
            let path = tab.read(cx).path().to_path_buf();
            self.read_photo(file, path, 0, 0, window, cx);
        }
    }

    pub(super) fn render_photo_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.photo_art.as_ref()?.dialog.clone();
        Some(
            div()
                .id("photo-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.4))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_photo_dialog(window, cx)),
                )
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }
}
