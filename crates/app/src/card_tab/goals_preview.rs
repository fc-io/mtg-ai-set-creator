//! `goals.toml`'s Preview: the goal settings ([`GoalsView`]), following
//! the editor's text; a goal changed there is the tab's new text, which
//! saves itself (and the set page follows the file).

use gpui_kit::*;

use super::CardTab;
use crate::goals_view::{GoalsEvent, GoalsView};

impl CardTab {
    /// The Preview's view, made the first time it shows.
    fn goals_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<GoalsView> {
        if let Some(view) = &self.goals_view {
            return view.clone();
        }
        let name = self.project.read(cx).display_name();
        let text = self.shown_text(cx);
        let view = cx.new(|_| GoalsView::new(name, &text));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &GoalsEvent, window, cx| match event {
                GoalsEvent::Write(text) => this.set_text(text, window, cx),
            },
        ));
        self.goals_view = Some(view.clone());
        view
    }

    /// The goal settings, for tests.
    #[cfg(test)]
    pub fn goals(&self) -> Option<&Entity<GoalsView>> {
        self.goals_view.as_ref()
    }

    pub(super) fn render_goals_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = self.goals_view(window, cx);
        let text = self.shown_text(cx);
        view.update(cx, |view, _| view.set_text(&text));
        div().size_full().child(view).into_any_element()
    }
}
