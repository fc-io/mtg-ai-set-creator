//! What Limited's status bar says for as long as it is so, beside the words
//! that come and go: that Play Mode has no library, and that Constructed
//! kept edits it couldn't save. The latter's button goes there.

use gpui_kit::component::tooltip::Tooltip;

use super::*;
use crate::theme;

const NO_LIBRARY: &str = "No Play library: no Constructed, and sets and tabs aren't remembered";
/// All of it, on hover, and in the status bar on choosing Constructed.
const NO_LIBRARY_WHY: &str = "Play Mode can't open the folder it keeps decks and its list of sets in, so Constructed isn't \
                              available, and the sets you add here and your tabs won't be remembered. Drafts are \
                              still saved in their sets. Check that the disk isn't full and that you may write in \
                              your own folders, then close Play Mode and open it again.";

impl Workspace {
    /// Constructed was chosen, but there is none.
    pub(crate) fn say_no_constructed(&mut self, cx: &mut Context<Self>) {
        // What to do about it is in the item's tooltip.
        self.notice = Some("Constructed isn't available: the folder Play Mode keeps decks in can't be opened".into());
        cx.notify();
    }

    /// Constructed kept edits, and says `kept` of them once it shows; `None`:
    /// it has.
    pub(crate) fn tell_kept_edits(&mut self, kept: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(limited) = self.limited.as_mut() {
            limited.kept_edits = kept;
            cx.notify();
        }
    }

    pub(in crate::workspace) fn render_limited_status(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(limited) = &self.limited else { return Vec::new() };
        let colors = theme::colors(cx);
        let warning = crate::set_overview::severity_color(card::lint::Severity::Warn, &colors);
        let item = |id: &'static str, says: &'static str, why: SharedString| {
            div()
                .id(id)
                .flex_none()
                .text_color(warning)
                .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
                .child(format!("⚠ {says}"))
        };
        let library = limited
            .library
            .is_none()
            .then(|| item("no-play-library", NO_LIBRARY, NO_LIBRARY_WHY.into()).test_support().into_any_element());
        let kept = limited.kept_edits.clone().map(|why| {
            let button = div()
                .id("show-kept-edits")
                .flex_none()
                .px_1p5()
                .rounded(px(4.))
                .cursor_pointer()
                .text_color(colors.text_accent)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child("Open Constructed")
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPlayConstructed), cx))
                .test_support();
            let says = item("kept-edits", "Constructed has edits it couldn't save last time", why).test_support();
            div().flex().flex_none().items_center().gap_1().child(says).child(button).into_any_element()
        });
        library.into_iter().chain(kept).collect()
    }
}
