//! The in-window menu bar on Windows and Linux ([`crate::menu_bar`]), in
//! the title bar left of the set switcher, as Zed draws its application
//! menu there. A click on a title opens its dropdown and hovering the
//! others while one is open opens theirs; Escape or a click elsewhere
//! closes it. Alt alone puts the keyboard on the bar (←/→ pick a title,
//! ↓ or Enter opens it), Alt and a title's first letter opens it, and ←/→
//! in an open dropdown go to the next menu. When the titles don't fit,
//! one ☰ button holds them all. After the titles, always, a Play Mode
//! button opens Play Mode's window (macOS has it in the app menu).
//!
//! The titles occlude the title bar, so presses on them never move the
//! window; empty title bar still does. The dropdowns are built from the
//! window's state when they open, so they always match the macOS menus.

use std::time::{Duration, Instant};

use gpui_kit::base::actions::{SelectLeft, SelectRight};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use crate::commands::MenuBar;
use crate::menu_bar::{self, BarMenu, Item};
use crate::recent::RecentSets;
use crate::theme;

/// What is open: one menu, or the ☰ button's list of them all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Open {
    Menu(MenuBar),
    All,
}

impl Open {
    fn id(self) -> SharedString {
        match self {
            Open::Menu(menu) => format!("menu-bar-{}", menu.title()).into(),
            Open::All => "menu-bar-all".into(),
        }
    }
}

/// The bar's state in a window.
pub(super) struct MenuBarState {
    /// The open dropdown.
    pub(super) open: Option<Open>,
    popup: Option<Entity<PopupMenu>>,
    _dismissed: Option<Subscription>,
    /// What had the focus before the bar: items act on it.
    restore: Option<FocusHandle>,
    /// The bar's own focus, while the keyboard is on it (after Alt).
    focus: FocusHandle,
    /// The title the keyboard is on.
    keyboard: Option<Open>,
    /// Alt went down with nothing else: let go, it moves to the bar.
    alt_alone: bool,
    /// Alt is down: the titles underline their letter.
    alt_held: bool,
    /// The dropdown a press closed, so the same press on its title doesn't
    /// open it again (within 300 ms; the tests set it to stand for a
    /// later click).
    pub(super) closed: Option<(Open, Instant)>,
}

impl MenuBarState {
    pub(super) fn new(cx: &mut App) -> MenuBarState {
        MenuBarState {
            open: None,
            popup: None,
            _dismissed: None,
            restore: None,
            focus: cx.focus_handle(),
            keyboard: None,
            alt_alone: false,
            alt_held: false,
            closed: None,
        }
    }
}

/// The dropdown's items as `menu`'s, each acting on what had the focus.
fn fill(mut menu: PopupMenu, items: &[Item], window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    for item in items {
        menu = match item {
            Item::Separator => menu.separator(),
            Item::Submenu { label, items } => {
                let items = items.clone();
                menu.submenu(label.clone(), window, cx, move |menu, window, cx| fill(menu, &items, window, cx))
            }
            Item::Action { label, shortcut, enabled, action } => {
                let (label, shortcut) = (label.clone(), shortcut.clone());
                let id: SharedString = format!("menu-item-{label}").into();
                menu.item(
                    PopupMenuItem::element(move |_, cx| {
                        let colors = theme::colors(cx);
                        div()
                            .id(id.clone())
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_6()
                            .w_full()
                            .child(label.clone())
                            .child(div().text_color(colors.text_muted).child(shortcut.clone()))
                            .test_support()
                    })
                    .disabled(!enabled)
                    .action(action.0.boxed_clone()),
                )
            }
        };
    }
    menu.min_w(px(220.))
}

impl Workspace {
    /// The bar's menus for this window as it is now, with File ▸ Open
    /// Recent's sets: built only as a dropdown opens.
    fn bar_menus(&self, cx: &App) -> Vec<BarMenu> {
        menu_bar::layout(&self.menu_state(cx), &RecentSets::load(), &|action| menu_bar::shortcut(action, cx))
    }

    /// Opens `open`'s dropdown, closing any other.
    pub(super) fn open_bar_menu(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        let menus = self.bar_menus(cx);
        let items: Vec<Item> = match open {
            Open::Menu(of) => match menus.into_iter().find(|menu| menu.menu == of) {
                Some(menu) => menu.items,
                None => return,
            },
            Open::All => {
                menus.into_iter().map(|menu| Item::Submenu { label: menu.title().into(), items: menu.items }).collect()
            }
        };
        if self.menu_bar.open.is_none() && self.menu_bar.keyboard.is_none() {
            self.menu_bar.restore = window.focused(cx);
        }
        let restore = self.menu_bar.restore.clone().unwrap_or_else(|| self.focus_handle.clone());
        let popup =
            PopupMenu::build(window, cx, |menu, window, cx| fill(menu.action_context(restore), &items, window, cx));
        let dismissed = cx.subscribe_in(&popup, window, |this, popup, _: &DismissEvent, _, cx| {
            if this.menu_bar.popup.as_ref() == Some(popup) {
                let open = this.menu_bar.open.take();
                this.menu_bar.popup = None;
                this.menu_bar.closed = open.map(|open| (open, Instant::now()));
                cx.notify();
            }
        });
        popup.read(cx).focus_handle(cx).focus(window, cx);
        self.menu_bar.open = Some(open);
        self.menu_bar.popup = Some(popup);
        self.menu_bar._dismissed = Some(dismissed);
        self.menu_bar.keyboard = None;
        cx.notify();
    }

    /// Closes the dropdown and takes the keyboard off the bar, giving the
    /// focus back.
    fn close_bar_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_bar.open = None;
        self.menu_bar.popup = None;
        self.menu_bar._dismissed = None;
        self.menu_bar.keyboard = None;
        if let Some(restore) = self.menu_bar.restore.take() {
            restore.focus(window, cx);
        }
        cx.notify();
    }

    /// A press on `open`'s title: opens it, or closes it when open.
    fn press_bar_title(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        let just_closed = self
            .menu_bar
            .closed
            .is_some_and(|(closed, at)| closed == open && at.elapsed() < Duration::from_millis(300));
        if self.menu_bar.open == Some(open) {
            self.close_bar_menu(window, cx);
        } else if !just_closed {
            self.open_bar_menu(open, window, cx);
        }
    }

    /// The titles in the bar's order (one ☰ when they don't fit).
    fn bar_titles(&self, window: &Window, cx: &App) -> Vec<Open> {
        let menus = menu_bar::titles(&self.menu_state(cx));
        let name = self.project.read(cx).display_name();
        let others = px(name.chars().count() as f32 * 7.5 + 300.) + menu_bar::play_mode_width();
        if menu_bar::fits(&menus, window.viewport_size().width - others) {
            menus.into_iter().map(Open::Menu).collect()
        } else {
            vec![Open::All]
        }
    }

    /// ←/→ from a dropdown or the focused bar: the menu `step` titles on.
    fn step_bar_menu(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let titles = self.bar_titles(window, cx);
        let Some(at) = self.menu_bar.open.or(self.menu_bar.keyboard) else { return };
        let ix = titles.iter().position(|title| *title == at).unwrap_or(0) as isize;
        let next = titles[(ix + step).rem_euclid(titles.len() as isize) as usize];
        if self.menu_bar.open.is_some() {
            self.open_bar_menu(next, window, cx);
        } else {
            self.menu_bar.keyboard = Some(next);
            cx.notify();
        }
    }

    /// Alt let go with nothing else pressed: the keyboard moves to the bar,
    /// or leaves it.
    fn toggle_bar_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_bar.open.is_some() || self.menu_bar.keyboard.is_some() {
            self.close_bar_menu(window, cx);
            return;
        }
        self.menu_bar.restore = window.focused(cx);
        self.menu_bar.keyboard = self.bar_titles(window, cx).first().copied();
        self.menu_bar.focus.focus(window, cx);
        cx.notify();
    }

    /// Alt and a title's letter, or the letter while the keyboard is on the
    /// bar: opens that menu.
    fn open_by_letter(&mut self, letter: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = menu_bar::titles(&self.menu_state(cx))
            .into_iter()
            .find(|menu| menu_bar::mnemonic(*menu).to_string() == letter)
        else {
            return false;
        };
        let titles = self.bar_titles(window, cx);
        let open = if titles.contains(&Open::Menu(menu)) { Open::Menu(menu) } else { Open::All };
        self.open_bar_menu(open, window, cx);
        true
    }

    /// The keys of the bar, on the workspace's root: Alt, Alt+letter.
    pub(super) fn menu_bar_keys(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        if !menu_bar::SHOWN {
            return root;
        }
        root.on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, window, cx| {
            let alt = event.modifiers.alt;
            let alone = alt && event.modifiers == Modifiers { alt: true, ..Modifiers::default() };
            if !alt && this.menu_bar.alt_alone {
                this.menu_bar.alt_alone = false;
                this.toggle_bar_keyboard(window, cx);
            }
            this.menu_bar.alt_alone = alone && !this.menu_bar.alt_held;
            if this.menu_bar.alt_held != alt {
                this.menu_bar.alt_held = alt;
                cx.notify();
            }
        }))
        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            this.menu_bar.alt_alone = false;
            let keys = &event.keystroke;
            let alt_only = keys.modifiers == Modifiers { alt: true, ..Modifiers::default() };
            if alt_only && this.open_by_letter(&keys.key, window, cx) {
                cx.stop_propagation();
            }
        }))
    }

    /// The bar: its titles, and the open dropdown under its title.
    pub(super) fn render_menu_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // A click elsewhere took the keyboard off the bar.
        if self.menu_bar.keyboard.is_some() && !self.menu_bar.focus.is_focused(window) {
            self.menu_bar.keyboard = None;
        }
        let colors = theme::colors(cx);
        let titles = self.bar_titles(window, cx);
        let underline = self.menu_bar.alt_held || self.menu_bar.keyboard.is_some();
        let children = titles.into_iter().map(|open| {
            let selected = self.menu_bar.open == Some(open) || self.menu_bar.keyboard == Some(open);
            let label = match open {
                Open::Menu(menu) => {
                    let title = menu.title();
                    let (first, rest) = title.split_at(title.chars().next().map_or(0, char::len_utf8));
                    div()
                        .flex()
                        .flex_row()
                        .child(div().when(underline, |el| el.underline()).child(first))
                        .child(rest)
                        .into_any_element()
                }
                Open::All => div().child("☰").into_any_element(),
            };
            div()
                .relative()
                .child(
                    div()
                        .id(open.id())
                        .occlude()
                        .flex()
                        .items_center()
                        .h(px(24.))
                        .px_2()
                        .rounded(px(4.))
                        .text_color(colors.text)
                        .when(selected, |el| el.bg(colors.ghost_element_selected))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                                this.press_bar_title(open, window, cx);
                            }),
                        )
                        .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                            if *hovered && this.menu_bar.open.is_some_and(|of| of != open) {
                                this.open_bar_menu(open, window, cx);
                            }
                        }))
                        .child(label)
                        .test_support(),
                )
                .when_some(self.menu_bar.popup.clone().filter(|_| self.menu_bar.open == Some(open)), |el, popup| {
                    el.child(deferred(
                        anchored().anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.)).child(
                            div()
                                .occlude()
                                .top_1()
                                .on_action(
                                    cx.listener(|this, _: &SelectLeft, window, cx| this.step_bar_menu(-1, window, cx)),
                                )
                                .on_action(
                                    cx.listener(|this, _: &SelectRight, window, cx| this.step_bar_menu(1, window, cx)),
                                )
                                .child(popup),
                        ),
                    ))
                })
        });
        div()
            .id("menu-bar")
            .track_focus(&self.menu_bar.focus)
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.menu_bar.keyboard.is_none() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "left" => this.step_bar_menu(-1, window, cx),
                    "right" => this.step_bar_menu(1, window, cx),
                    "down" | "enter" | "space" => {
                        if let Some(open) = this.menu_bar.keyboard {
                            this.open_bar_menu(open, window, cx);
                        }
                    }
                    "escape" => this.close_bar_menu(window, cx),
                    key => {
                        this.open_by_letter(key, window, cx);
                    }
                }
                cx.stop_propagation();
            }))
            .children(children)
            .child(self.render_play_mode_button(cx))
    }

    /// The bar's Play Mode button: never folded into ☰, so Play Mode is
    /// one click away on Windows and Linux as it is in macOS's app menu.
    /// Its right-click menu has the app menu's Play Mode – Limited and
    /// Play Mode – Constructed, which skip the start screen.
    fn render_play_mode_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = theme::colors(cx);
        let tip: SharedString = format!(
            "Drafts, games and decks ({}). Right-click for Limited or Constructed",
            menu_bar::shortcut(&super::OpenDrafts, cx)
        )
        .into();
        let workspace = cx.entity().downgrade();
        // Its right-click menu wraps it: an observed element takes none.
        div()
            .id("menu-bar-play-mode-menu")
            .flex()
            .child(
                div()
                    .id("menu-bar-play-mode")
                    .occlude()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .ml_2()
                    .h(px(22.))
                    .px_2()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.border)
                    .text_color(colors.text_accent)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            if this.menu_bar.open.is_some() || this.menu_bar.keyboard.is_some() {
                                this.close_bar_menu(window, cx);
                            }
                            this.open_drafts(window, cx);
                        }),
                    )
                    .child("▶")
                    .child(menu_bar::PLAY_MODE)
                    .test_support(),
            )
            .context_menu(move |mut menu, _, _| {
                for (label, mode) in menu_bar::PLAY_MODES {
                    let workspace = workspace.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        workspace.update(cx, |this, cx| this.open_drafts_in(mode, window, cx)).ok();
                    }));
                }
                menu
            })
    }
}
