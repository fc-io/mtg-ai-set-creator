//! The Constructed view's sidebar: the Play library's formats as folders,
//! as the editor's file tree shows a set. Each format folder holds:
//!
//! - **Cards overview**: every card of the format's sets ([`super::overview`]);
//! - **format.toml**: its name and sets ([`super::format_page`]);
//! - **decks**, with a **+** for a new deck (as the editor's `card/`
//!   has one for a new card), and a row per deck.
//!
//! Right-click a format for New Deck, Rename…, Edit Sets…, Delete Format;
//! a deck for Open, Rename…, Duplicate, Move to Format ▸, Play This Deck,
//! Delete. A card dragged from a card overview onto a deck's row is one
//! copy more in its main deck. **Recently Deleted** at the bottom
//! restores a deleted deck. The toolbar above has the **Format** menu:
//! New Format… (pick sets; it is named after them, renamable).
use super::*;
use crate::deck_view::area::PoolDrag;
use crate::theme;
use crate::workspace::resize::{self, Drag};
use crate::zoom::pt;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;

const ROW_HEIGHT: Pixels = px(26.);

/// A deck's color, as the set overview draws a color group.
fn dot(color: card::mana::ManaColor) -> Div {
    use card::mana::ManaColor;
    use card::stats::ColorGroup;
    let group = match color {
        ManaColor::White => ColorGroup::White,
        ManaColor::Blue => ColorGroup::Blue,
        ManaColor::Black => ColorGroup::Black,
        ManaColor::Red => ColorGroup::Red,
        ManaColor::Green => ColorGroup::Green,
    };
    crate::set_overview::group_dot(group)
}

/// What a sidebar menu item does.
type Act = std::rc::Rc<dyn Fn(&mut ConstructedView, &mut Context<ConstructedView>) -> Result<()>>;

impl ConstructedView {
    /// An item that does `act` on the view, its error shown in the sidebar.
    fn item(this: &WeakEntity<Self>, label: impl Into<SharedString>, act: Act) -> PopupMenuItem {
        let this = this.clone();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            this.update(cx, |view, cx| {
                view.error = None;
                if let Err(err) = act(view, cx) {
                    view.error = Some(format!("{err:#}"));
                }
                cx.notify();
            })
            .ok();
        })
    }

    /// The toolbar: the Format menu, and what the view says.
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let this = cx.entity().downgrade();
        let menu = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            let view = this.upgrade();
            let formats = view.map(|v| v.read(cx).formats.clone()).unwrap_or_default();
            let mut menu = menu.item(Self::item(
                &this,
                "New Format…",
                std::rc::Rc::new(|v, cx| {
                    v.dialog = Some(SetsDialog::default());
                    cx.notify();
                    Ok(())
                }),
            ));
            if !formats.is_empty() {
                menu = menu.item(PopupMenuItem::separator());
                for format in formats {
                    let folder = format.folder.clone();
                    menu = menu.item(Self::item(
                        &this,
                        format!("New Deck in {}", format.name),
                        std::rc::Rc::new(move |v, cx| {
                            v.start_naming(Naming::NewDeck(folder.clone()), cx);
                            Ok(())
                        }),
                    ));
                }
            }
            menu
        };
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .h(pt(34.))
            .flex_none()
            .border_b_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .child(
                Button::new("format-menu")
                    .ghost()
                    .small()
                    .label("Format")
                    .debug_selector(|| "format-menu".to_owned())
                    .dropdown_menu(menu),
            );
        if let Some(error) = &self.error {
            bar = bar.child(div().min_w_0().text_color(c.error).child(error.clone()));
        } else if let Some(notice) = &self.notice {
            bar = bar.child(div().min_w_0().text_color(c.text_accent).child(notice.clone()));
        }
        bar
    }

    /// The drag handle on the sidebar's right edge.
    pub(super) fn sidebar_handle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        resize::handle(
            "constructed-sidebar-handle",
            Axis::Horizontal,
            Drag::LeftDock,
            move |_, cx| {
                this.update(cx, |view, cx| {
                    view.sidebar_width = 260.;
                    cx.notify();
                })
                .ok();
            },
            cx,
        )
    }

    /// A row of the tree: `depth` deep, its chevron (for a folder), icon
    /// and name.
    fn row(
        &self,
        id: impl Into<ElementId>,
        depth: usize,
        icon: &'static str,
        name: SharedString,
        selected: bool,
        cx: &App,
    ) -> Stateful<Div> {
        let c = theme::colors(cx);
        div()
            .id(id)
            .group("constructed-row")
            .relative()
            .w_full()
            .h(ROW_HEIGHT)
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .pl(px(10. + depth as f32 * 14.))
            .pr_1()
            .text_color(if selected { c.text } else { c.text_muted })
            .when(selected, |el| el.bg(c.ghost_element_selected).border_l_2().border_color(c.border_focused))
            .hover(|el| el.bg(c.ghost_element_hover))
            .cursor_pointer()
            .child(div().w(px(12.)).flex_none().text_color(c.icon_muted).child(icon))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
    }

    /// The name box, in place of a row.
    fn naming_row(&self, depth: usize) -> Option<AnyElement> {
        let input = self.naming_input.as_ref()?;
        Some(
            div()
                .w_full()
                .py_0p5()
                .pl(px(10. + depth as f32 * 14.))
                .pr_1()
                .debug_selector(|| "constructed-naming".to_owned())
                .child(Input::new(input).small())
                .into_any_element(),
        )
    }

    fn format_rows(&self, format: &Format, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let folder = format.folder.clone();
        let open = self.expanded.contains(&folder);
        let active = self.active_tab();
        let shows = |pick: &dyn Fn(&Tab) -> bool| active.is_some_and(pick);
        if self.naming == Some(Naming::Format(folder.clone())) {
            rows.extend(self.naming_row(0));
        } else {
            let label: SharedString = match &format.error {
                Some(_) => format!("{} (format.toml doesn't read)", format.name).into(),
                None => format.name.clone().into(),
            };
            let toggle = folder.clone();
            let row = self
                .row(SharedString::from(format!("format-{folder}")), 0, if open { "▾" } else { "▸" }, label, false, cx)
                .debug_selector({
                    let folder = folder.clone();
                    move || format!("format-row {folder}")
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    if !v.expanded.remove(&toggle) {
                        v.expanded.insert(toggle.clone());
                    }
                    cx.notify();
                }));
            let (this, folder2) = (this.clone(), folder.clone());
            let formats = self.formats.clone();
            rows.push(
                row.context_menu(move |menu, _, _| {
                    let f = folder2.clone();
                    let act = |act: Act| act;
                    let _ = &formats;
                    menu.item(Self::item(
                        &this,
                        "New Deck",
                        act(std::rc::Rc::new({
                            let f = f.clone();
                            move |v, cx| {
                                v.start_naming(Naming::NewDeck(f.clone()), cx);
                                Ok(())
                            }
                        })),
                    ))
                    .item(Self::item(
                        &this,
                        "Open Cards Overview",
                        act(std::rc::Rc::new({
                            let f = f.clone();
                            move |v, cx| {
                                v.open_overview(&f, cx);
                                Ok(())
                            }
                        })),
                    ))
                    .item(PopupMenuItem::separator())
                    .item(Self::item(
                        &this,
                        "Rename…",
                        act(std::rc::Rc::new({
                            let f = f.clone();
                            move |v, cx| {
                                v.start_naming(Naming::Format(f.clone()), cx);
                                Ok(())
                            }
                        })),
                    ))
                    .item(Self::item(
                        &this,
                        "Edit Sets…",
                        act(std::rc::Rc::new({
                            let f = f.clone();
                            move |v, cx| {
                                let codes = v.format(&f).map(|f| f.sets.clone()).unwrap_or_default();
                                v.dialog = Some(SetsDialog { editing: Some(f.clone()), codes });
                                cx.notify();
                                Ok(())
                            }
                        })),
                    ))
                    .item(PopupMenuItem::separator())
                    .item(Self::item(
                        &this,
                        "Delete Format",
                        act(std::rc::Rc::new(move |v, cx| v.delete_format(&f, cx))),
                    ))
                })
                .into_any_element(),
            );
        }
        if !open {
            return;
        }
        // Its card overview and its format.toml, as a set's overview rows
        // and its set.toml.
        let f = folder.clone();
        let overview = self
            .row(
                SharedString::from(format!("overview-{folder}")),
                1,
                "▦",
                "Cards overview".into(),
                shows(&|tab| matches!(tab, Tab::Overview(v) if v.read(cx).folder() == folder)),
                cx,
            )
            .debug_selector({
                let folder = folder.clone();
                move || format!("overview-row {folder}")
            })
            .on_click(cx.listener(move |v, _, _, cx| v.open_overview(&f, cx)));
        rows.push(overview.into_any_element());
        let f = folder.clone();
        let toml = self
            .row(
                SharedString::from(format!("format-toml-{folder}")),
                1,
                "≡",
                card::play::FORMAT_FILE.into(),
                shows(&|tab| matches!(tab, Tab::Format(p) if p.read(cx).folder() == folder)),
                cx,
            )
            .debug_selector({
                let folder = folder.clone();
                move || format!("format-toml-row {folder}")
            })
            .on_click(cx.listener(move |v, _, _, cx| v.open_format_page(&f, cx)));
        rows.push(toml.into_any_element());
        // decks/, with its +.
        let decks_dir = decks_folder(&folder);
        let decks_open = self.expanded.contains(&decks_dir);
        let (toggle, plus_folder, this2) = (decks_dir.clone(), folder.clone(), this.clone());
        let plus = div()
            .flex_none()
            .debug_selector({
                let folder = folder.clone();
                move || format!("decks-plus {folder}")
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new(SharedString::from(format!("new-deck-{folder}")))
                    .ghost()
                    .xsmall()
                    .label("+")
                    .tooltip("New Deck")
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.start_naming(Naming::NewDeck(plus_folder.clone()), cx);
                    })),
            );
        let decks_row = self
            .row(
                SharedString::from(format!("decks-{folder}")),
                1,
                if decks_open { "▾" } else { "▸" },
                card::decks::DIR.into(),
                false,
                cx,
            )
            .debug_selector({
                let folder = folder.clone();
                move || format!("decks-row {folder}")
            })
            .child(plus)
            .on_click(cx.listener(move |v, _, _, cx| {
                if !v.expanded.remove(&toggle) {
                    v.expanded.insert(toggle.clone());
                }
                cx.notify();
            }));
        let f = folder.clone();
        rows.push(
            decks_row
                .context_menu(move |menu, _, _| {
                    let f = f.clone();
                    menu.item(Self::item(
                        &this2,
                        "New Deck",
                        std::rc::Rc::new(move |v, cx| {
                            v.start_naming(Naming::NewDeck(f.clone()), cx);
                            Ok(())
                        }),
                    ))
                })
                .into_any_element(),
        );
        if !decks_open {
            return;
        }
        if self.naming == Some(Naming::NewDeck(folder.clone())) {
            rows.extend(self.naming_row(2));
        }
        for deck in self.decks_of(&folder) {
            if self.naming == Some(Naming::Deck(deck.stem.clone())) {
                rows.extend(self.naming_row(2));
                continue;
            }
            rows.push(self.deck_row(deck, cx));
            if self.naming == Some(Naming::Duplicate(deck.stem.clone())) {
                rows.extend(self.naming_row(2));
            }
        }
    }

    fn deck_row(&self, deck: &DeckSummary, cx: &mut Context<Self>) -> AnyElement {
        let c = theme::colors(cx);
        let key = deck.stem.clone();
        let selected = self
            .active_tab()
            .and_then(|tab| tab.deck(cx))
            .is_some_and(|view| view.read(cx).key() == Some(key.as_str()));
        let label: SharedString = deck.name.clone().into();
        let facts = match &deck.error {
            Some(_) => "doesn't read".to_owned(),
            None => format!("{}", deck.main),
        };
        let dots = div().flex().flex_none().gap_0p5().children(deck.colors.iter().map(|color| dot(*color)));
        let open_key = key.clone();
        let drop_key = key.clone();
        let row = self
            .row(SharedString::from(format!("deck-{key}")), 2, "▤", label, selected, cx)
            .debug_selector({
                let key = key.clone();
                move || format!("deck-row {key}")
            })
            .child(dots)
            .child(
                div()
                    .flex_none()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if deck.error.is_some() { c.error } else { c.text_placeholder })
                    .child(facts),
            )
            .drag_over::<PoolDrag>(move |style, _, _, _| {
                style.bg(c.ghost_element_active).border_1().border_color(c.border_focused)
            })
            .on_drop(cx.listener(move |v, drag: &PoolDrag, _, cx| {
                v.error = None;
                if let Err(err) = v.add_to_deck(&drop_key, &drag.key, Part::Main, cx) {
                    v.error = Some(format!("{err:#}"));
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |v, _, _, cx| v.open_deck(&open_key, cx)));
        let this = cx.entity().downgrade();
        let formats: Vec<(String, String)> = self.formats.iter().map(|f| (f.folder.clone(), f.name.clone())).collect();
        let here = card::play::split_key(&key).map(|(f, _)| f.to_owned()).unwrap_or_default();
        row.context_menu(move |menu, window, cx| {
            let k = key.clone();
            let k2 = k.clone();
            let k3 = k.clone();
            let k4 = k.clone();
            let k5 = k.clone();
            let k6 = k.clone();
            let menu = menu
                .item(Self::item(
                    &this,
                    "Open",
                    std::rc::Rc::new(move |v, cx| {
                        v.open_deck(&k, cx);
                        Ok(())
                    }),
                ))
                .item(Self::item(
                    &this,
                    "Play This Deck",
                    std::rc::Rc::new(move |v, cx| {
                        v.play_deck(&k2, cx);
                        Ok(())
                    }),
                ))
                .item(PopupMenuItem::separator())
                .item(Self::item(
                    &this,
                    "Rename…",
                    std::rc::Rc::new(move |v, cx| {
                        v.start_naming(Naming::Deck(k3.clone()), cx);
                        Ok(())
                    }),
                ))
                .item(Self::item(
                    &this,
                    "Duplicate",
                    std::rc::Rc::new(move |v, cx| {
                        v.start_naming(Naming::Duplicate(k4.clone()), cx);
                        Ok(())
                    }),
                ));
            let (this2, formats, here) = (this.clone(), formats.clone(), here.clone());
            menu.submenu("Move to Format", window, cx, move |mut menu, _, _| {
                for (folder, name) in formats.iter().filter(|(folder, _)| *folder != here) {
                    let (k, folder) = (k5.clone(), folder.clone());
                    menu = menu.item(Self::item(
                        &this2,
                        name.clone(),
                        std::rc::Rc::new(move |v, cx| v.move_deck(&k, &folder, cx)),
                    ));
                }
                if formats.len() < 2 {
                    menu = menu.item(PopupMenuItem::new("No other format").disabled(true));
                }
                menu
            })
            .item(PopupMenuItem::separator())
            .item(Self::item(&this, "Delete", std::rc::Rc::new(move |v, cx| v.delete_deck(&k6, cx))))
        })
        .into_any_element()
    }

    /// The sidebar: the formats, then Recently Deleted.
    pub(super) fn render_sidebar(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for format in &self.formats {
            self.format_rows(format, &mut rows, cx);
        }
        if self.formats.is_empty() {
            rows.push(
                div()
                    .px_3()
                    .py_2()
                    .text_color(c.text_placeholder)
                    .child("No formats yet: Format ▸ New Format… picks the sets a format's decks are built from.")
                    .into_any_element(),
            );
        }
        if !self.deleted.is_empty() {
            let open = self.show_deleted;
            rows.push(
                self.row(
                    "recently-deleted",
                    0,
                    if open { "▾" } else { "▸" },
                    format!("Recently Deleted ({})", self.deleted.len()).into(),
                    false,
                    cx,
                )
                .mt_2()
                .on_click(cx.listener(|v, _, _, cx| {
                    v.show_deleted = !v.show_deleted;
                    cx.notify();
                }))
                .into_any_element(),
            );
            if open {
                for (i, entry) in self.deleted.iter().enumerate() {
                    let id = entry.id.clone();
                    let name = entry.card.clone().unwrap_or_else(|| entry.original.clone());
                    rows.push(
                        self.row(("deleted", i), 1, "▤", name.into(), false, cx)
                            .child(Button::new(("restore", i)).ghost().xsmall().label("Restore").on_click(cx.listener(
                                move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Err(err) = v.restore_deck(&id, cx) {
                                        v.error = Some(format!("{err:#}"));
                                    }
                                    cx.notify();
                                },
                            )))
                            .into_any_element(),
                    );
                }
            }
        }
        div()
            .id("constructed-sidebar")
            .w(px(self.sidebar_width * crate::zoom::get(cx)))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .py_1()
            .bg(c.panel_background)
            .border_r_1()
            .border_color(c.border)
            .on_drag_move(cx.listener(|v, event: &DragMoveEvent<Drag>, _, cx| {
                if *event.drag(cx) == Drag::LeftDock {
                    let x = f32::from(event.event.position.x - event.bounds.left()) / crate::zoom::get(cx);
                    v.sidebar_width = x.clamp(resize::MIN_WIDTH, resize::MAX_WIDTH);
                    cx.notify();
                }
            }))
            .children(rows)
    }
}
