//! Play Mode's start screen: only its two choices, **Limited** and
//! **Constructed**. Without a Play library there is no Constructed, and
//! choosing it says why.
use super::*;
use crate::ui::{self, note, panel, row, stack};
use crate::zoom::pt;

/// Why there is no Play library.
const NO_LIBRARY: &str = "Play Mode can't open the folder it keeps decks and its list of sets in, so Constructed isn't \
                          available. Check that the disk isn't full and that you may write in your own folders, then \
                          close Play Mode and open it again.";

impl PlayMode {
    /// Back to the start screen.
    pub(crate) fn open_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(None, cx);
        self.keys.focus(window, cx);
    }

    pub(super) fn start_screen(&self, cx: &Context<Self>) -> Div {
        let choice = |id: &'static str, label: &'static str| {
            let c = theme::colors(cx);
            panel(cx)
                .id(id)
                .flex_1()
                .min_w(pt(205.))
                .max_w(pt(340.))
                .p_4()
                .cursor_pointer()
                .hover(|h| h.border_color(c.text_accent).bg(c.ghost_element_hover))
                .child(
                    row()
                        .justify_between()
                        .child(div().text_size(pt(16.)).font_weight(FontWeight::SEMIBOLD).child(label))
                        .child(div().text_color(c.text_accent).child("→")),
                )
        };
        let limited =
            choice("mode-limited", "Limited").on_click(|_, _, cx| limited::show(Workspace::show_some_tab, cx));
        let constructed =
            choice("mode-constructed", "Constructed").on_click(cx.listener(|this, _, _, cx| this.show_constructed(cx)));
        let choices = row().items_stretch().gap_3().child(limited.test_support()).child(constructed.test_support());
        let page = stack()
            .p_4()
            .gap_4()
            .child(ui::page_heading("Play Mode", "Choose what to play", cx))
            .child(choices)
            .children(
                (self.mode == Some(Mode::Constructed)).then(|| note(NO_LIBRARY, cx).id("no-library").test_support()),
            );
        div().size_full().track_focus(&self.keys).text_size(theme::TEXT_UI_SIZE).child(page)
    }
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
