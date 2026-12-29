//! Original shows the supplied finished card. Preview owns a separate
//! render input. Neither choice edits the card or changes other consumers.
use super::*;

impl CardTab {
    fn original_path(&self) -> Option<&str> {
        self.card.as_ref()?.card_image.as_deref().filter(|path| !path.trim().is_empty())
    }

    pub(super) fn has_original(&self) -> bool {
        self.is_card() && self.original_path().is_some()
    }

    pub(super) fn update_native_preview(&mut self) {
        self.preview_card = self.card.as_ref().map(card_render::native_preview);
    }

    /// Opening a file and activating an existing tab both follow the
    /// last choice. Don't change a text editor, history, review or a
    /// neighboring pane that isn't being activated.
    pub(crate) fn follow_comparison(&mut self, cx: &mut Context<Self>) {
        if self.has_original() && matches!(self.view, CardView::Original | CardView::Preview) {
            let view = self.preferred_image(cx);
            if self.view != view {
                self.view = view;
                cx.notify();
            }
        }
    }

    pub(super) fn preferred_image(&self, cx: &App) -> CardView {
        if self.has_original() && self.project.read(cx).prefer_original.get() {
            CardView::Original
        } else {
            CardView::Preview
        }
    }

    pub(super) fn comparison_choice(&self, view: CardView, cx: &App) -> CardView {
        if matches!(view, CardView::Original | CardView::Preview) {
            if self.has_original() {
                self.project.read(cx).prefer_original.set(view == CardView::Original);
            } else if view == CardView::Original {
                return CardView::Preview;
            }
        }
        view
    }

    pub(super) fn follow_card_edit(&mut self, cx: &App) {
        // Never take focus from someone typing. Their next return from
        // TOML shows the native result, as does a split preview now.
        if self.view == CardView::Original {
            self.view = CardView::Preview;
        }
        if self.has_original() {
            self.project.read(cx).prefer_original.set(false);
        }
    }

    pub(super) fn render_original(&self, cx: &mut Context<Self>) -> AnyElement {
        let root = &self.project.read(cx).root;
        let path = self.original_path().map(|name| root.join(name));
        let body = match path {
            Some(path) if !crate::live_image::unavailable(&path, cx) => {
                let width = self.preview_width(cx);
                let height = crate::card_image::height_for(width);
                div()
                    .id("card-original")
                    .w(width)
                    .h(height)
                    .child(crate::live_image::file_img(path, cx).size_full().object_fit(ObjectFit::Contain))
                    .into_any_element()
            }
            _ => div()
                .id("original-unavailable")
                .debug_selector(|| "original-unavailable".into())
                .text_color(theme::colors(cx).text_muted)
                .child("Can’t load the original image. Choose Preview to see the editable card.")
                .into_any_element(),
        };
        self.center_image(body, cx)
    }
}
