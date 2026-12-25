//! `set.toml`'s Preview: the settings a person edits ([`SetTomlView`]),
//! following the editor's text; an edit there is the tab's new text,
//! which saves itself. Its symbol opens through the workspace
//! ([`CardCommand::Open`]), and its note on the other settings switches
//! the tab to the TOML.

use gpui_kit::*;

use super::{CardCommand, CardTab, CardView};
use crate::set_toml_view::{SetTomlEvent, SetTomlView};

impl CardTab {
    /// The Preview's view, made the first time it shows.
    fn set_toml_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SetTomlView> {
        if let Some(view) = &self.set_toml_view {
            return view.clone();
        }
        let root = self.project.read(cx).root.clone();
        let text = self.shown_text(cx);
        let view = cx.new(|_| SetTomlView::new(&root, &text));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &SetTomlEvent, window, cx| match event {
                SetTomlEvent::Write(text) => this.set_text(text, window, cx),
                SetTomlEvent::ShowToml => this.set_view(CardView::Toml, window, cx),
                SetTomlEvent::Open(path) => cx.emit(CardCommand::Open(path.clone())),
            },
        ));
        self.set_toml_view = Some(view.clone());
        view
    }

    /// The Preview's view, once it has shown.
    #[cfg(test)]
    pub fn set_view_for_test(&self) -> Option<Entity<SetTomlView>> {
        self.set_toml_view.clone()
    }

    pub(super) fn render_set_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = self.set_toml_view(window, cx);
        let text = self.shown_text(cx);
        let styles = self.project.read(cx).art_styles.clone();
        view.update(cx, |view, cx| {
            view.set_art_styles(styles);
            view.set_text(&text, window, cx)
        });
        div().size_full().child(view).into_any_element()
    }
}
