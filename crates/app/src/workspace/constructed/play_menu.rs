//! The title bar's **Constructed ▾** and **Limited ▾**, where the editor has
//! the set's name and its switcher: the way to Play Mode's other pages, in a
//! menu under the name, drawn as the menu bar's are.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;

use super::*;

/// The menu while it is open.
pub(in crate::workspace) struct PlayMenu {
    popup: Entity<PopupMenu>,
    _dismissed: Subscription,
}

impl Workspace {
    /// A press on the name: opens the menu, or closes it.
    fn toggle_play_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let limited = self.kind() == WorkspaceKind::Limited;
        cx.notify();
        if self.play_menu.take().is_some() {
            self.focus_active_tab(window, cx);
            return;
        }
        let restore = self.focus_handle.clone();
        let popup = PopupMenu::build(window, cx, |menu, _, _| {
            let entry = |label: &'static str, action: Box<dyn Action>| PopupMenuItem::new(label).action(action);
            let menu = menu.action_context(restore);
            if limited {
                return menu
                    .item(PopupMenuItem::new("Limited").checked(true))
                    .item(entry("Constructed", Box::new(OpenPlayConstructed)));
            }
            menu.item(PopupMenuItem::new("Constructed Decks").checked(true))
                .item(entry("Constructed Games", Box::new(OpenConstructedGames)))
                .item(PopupMenuItem::separator())
                .item(entry("Limited", Box::new(OpenPlayLimited)))
                .item(entry("Play Mode Start", Box::new(OpenPlayStart)))
        });
        let dismissed = cx.subscribe_in(&popup, window, |this, popup, _: &DismissEvent, _, cx| {
            this.play_menu.take_if(|menu| menu.popup == *popup);
            cx.notify();
        });
        popup.read(cx).focus_handle(cx).focus(window, cx);
        self.play_menu = Some(PlayMenu { popup, _dismissed: dismissed });
    }

    /// Whether the menu is open.
    pub(in crate::workspace) fn play_menu_open(&self) -> bool {
        self.play_menu.is_some()
    }

    /// `name` (the title bar's), with the menu under it while it is open.
    pub(in crate::workspace) fn render_play_menu(
        &self,
        name: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let popup = self.play_menu.as_ref().map(|menu| menu.popup.clone());
        div()
            .relative()
            .child(
                name.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.toggle_play_menu(window, cx);
                    }),
                )
                .test_support(),
            )
            .when_some(popup, |el, popup| {
                el.child(deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(div().occlude().top_1().debug_selector(|| "play-menu".into()).child(popup)),
                ))
            })
    }
}
