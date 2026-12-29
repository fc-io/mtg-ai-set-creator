//! Drawing the file tree's virtual rows, including Play Mode, Issues and News
//! under `set.toml` ([`super::set_views`]): an icon of their own, Issues'
//! count of errors (else warnings), no drag and drop, and a menu that only
//! opens them.

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::set_views::Virtual;
use crate::theme;

/// The menu's items for a virtual row: label and whether it opens in a
/// new tab. Nothing that would rename, move or delete a file.
pub(super) fn menu_items(v: Virtual) -> &'static [(&'static str, bool)] {
    match v {
        Virtual::Drafts => &[("Open Play Mode", false), (PLAY_LIMITED, false), (PLAY_CONSTRUCTED, false)],
        _ => &[("Open", false), ("Open in New Tab", true)],
    }
}

/// Play Mode's row's items that skip its start screen.
const PLAY_LIMITED: &str = "Open Play Mode – Limited";
const PLAY_CONSTRUCTED: &str = "Open Play Mode – Constructed";

/// The mode a menu item of Play Mode's row opens Play Mode in, if any.
pub(super) fn play_mode_of(label: &str) -> Option<crate::draft_view::Mode> {
    match label {
        PLAY_LIMITED => Some(crate::draft_view::Mode::Limited),
        PLAY_CONSTRUCTED => Some(crate::draft_view::Mode::Constructed),
        _ => None,
    }
}

impl Workspace {
    #[allow(clippy::too_many_arguments)] // A row's place, path and selection states, and GPUI's context.
    pub(super) fn render_virtual_row(
        &self,
        ix: usize,
        v: Virtual,
        entry: &crate::project::Entry,
        selected: bool,
        key_selected: bool,
        tree_focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let path = entry.path.clone();
        let badge = match v {
            Virtual::Issues => self.issue_badge(cx),
            _ => None,
        };
        // Set overview looks as it did as `set.toml`'s row: no tooltip, a
        // muted icon.
        let tip: Option<SharedString> = match v {
            Virtual::Overview => None,
            Virtual::FormatCards => Some("Every card of the format's sets, to drag onto a deck".into()),
            Virtual::Decks => Some(
                format!("Every deck's size, lands, curve and colors ({})", crate::keys::label("secondary-shift-o"))
                    .into(),
            ),
            Virtual::Cards => {
                Some(format!("Every card, with the filter row ({})", crate::keys::label("secondary-shift-c")).into())
            }
            Virtual::Creatures => Some(
                format!(
                    "Creatures' power and toughness against the goal set's ({})",
                    crate::keys::label("alt-secondary-c")
                )
                .into(),
            ),
            Virtual::Drafts => Some(
                format!("Drafts, games and decks in a window of its own ({})", crate::keys::label("secondary-shift-d"))
                    .into(),
            ),
            Virtual::ManaCosts => {
                Some(format!("Mana costs against the goal set's ({})", crate::keys::label("alt-secondary-m")).into())
            }
            Virtual::Issues => Some(
                format!("Every lint by kind, and the flagged cards ({})", crate::keys::label("secondary-shift-i"))
                    .into(),
            ),
            Virtual::News => Some(
                format!(
                    "The cards added, changed and archived, day by day ({})",
                    crate::keys::label("alt-secondary-n")
                )
                .into(),
            ),
        };
        let workspace = cx.entity().downgrade();
        div()
            .id(("tree-virtual", ix))
            .w_full()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(24.))
            .pl(px(10. + entry.depth as f32 * 14.))
            .pr_2()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(if selected { colors.text } else { colors.text_muted })
            .when(selected, |el| el.bg(colors.ghost_element_selected).border_l_2().border_color(colors.border_focused))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
            .when(key_selected, |el| {
                el.child(div().absolute().top_0().left_0().size_full().border_1().border_color(if tree_focused {
                    colors.border_focused
                } else {
                    colors.border_variant
                }))
            })
            .on_click(cx.listener({
                let path = path.clone();
                move |this, event: &ClickEvent, window, cx| {
                    this.click_row(path.clone(), false, event.click_count(), window, cx)
                }
            }))
            .child(
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_color(if v == Virtual::Overview { colors.icon_muted } else { colors.text_accent })
                    .child(v.icon()),
            )
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(v.label()))
            .when_some(badge, |el, (n, severity)| {
                let color = crate::set_overview::severity_color(severity, &colors);
                el.child(
                    div()
                        .flex_none()
                        .px_1p5()
                        .rounded_full()
                        .bg(color.opacity(0.2))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(color)
                        .child(n.to_string()),
                )
            })
            .context_menu(move |mut menu, _, _| {
                for &(label, new_tab) in menu_items(v) {
                    let (workspace, path) = (workspace.clone(), path.clone());
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| match (play_mode_of(label), new_tab) {
                                (Some(mode), _) => this.open_drafts_in(mode, window, cx),
                                (None, true) => this.open_in_new_tab(path.clone(), window, cx),
                                (None, false) => this.open_path(path.clone(), window, cx),
                            })
                            .ok();
                    }));
                }
                menu
            })
            .into_any_element()
    }
}
