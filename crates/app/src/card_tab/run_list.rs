//! The Print Run tab's List: under the header, what the recipe leaves out
//! or changes (exclude, counts, proxy cards), then the generated print
//! group by group (a booster a row): each copy a small card in print
//! order, with foil and extra marks. Groups collapse; a right-click on a
//! card offers Replace with…, its art versions, Foil and Remove
//! ([`copy_menu`], the Preview's too); a click opens the card. Dragging a
//! card moves it before or after another, or onto a group's heading or
//! row to that group's end ([`super::run_drag`]).

use crate::zoom::pt;
use card::print_run::{Extra, ProxyCards};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::run_drag::{DraggedCopy, DropAt, Rank};
use super::run_state::RunState;
use super::{CardCommand, CardTab};
use crate::{dropdown, theme};

const THUMB_WIDTH: Pixels = px(52.);

/// The right-click menu of copy `copy` (an index into the plan's copies).
pub(super) fn copy_menu(menu: PopupMenu, this: WeakEntity<CardTab>, state: &RunState, copy: usize) -> PopupMenu {
    let Some(c) = state.plan.copies.get(copy) else { return menu };
    let card = &state.plan.cards[c.card];
    let act = |label: String, change: fn(&mut CardTab, usize, &mut Window, &mut Context<CardTab>)| {
        let this = this.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            this.update(cx, |tab, cx| change(tab, copy, window, cx)).ok();
        })
    };
    let mut menu = menu.item(act("Replace with…".into(), |tab, copy, _, cx| tab.ask_replacement(copy, cx)));
    if state.plan.boosters {
        let (this, group) = (this.clone(), c.group);
        menu = menu.item(PopupMenuItem::new(format!("Add a Card to {}…", state.plan.groups[group])).on_click(
            move |_, _, cx| {
                this.update(cx, |_, cx| cx.emit(CardCommand::PickCard(super::CardPick::Add(group)))).ok();
            },
        ));
    }
    for (side, label) in [(0, "Art version"), (1, "Back's art version")] {
        let versions = card.versions.get(side).cloned().unwrap_or_default();
        if versions.len() < 2 {
            continue;
        }
        menu = menu.item(PopupMenuItem::separator()).item(PopupMenuItem::label(label));
        for version in versions {
            let checked = c.arts.get(side).is_some_and(|art| art.as_deref() == Some(version.path.as_str()));
            let (this, number) = (this.clone(), version.number);
            menu = menu.item(dropdown::choice(format!("v{number}"), checked).on_click(move |_, window, cx| {
                this.update(cx, |tab, cx| {
                    tab.edit_copy(
                        copy,
                        |line| {
                            if side == 0 { line.art = Some(number) } else { line.back_art = Some(number) }
                        },
                        window,
                        cx,
                    )
                })
                .ok();
            }));
        }
    }
    let foil = c.foil;
    menu.item(PopupMenuItem::separator())
        .item({
            let this = this.clone();
            dropdown::choice("Foil", foil).on_click(move |_, window, cx| {
                this.update(cx, |tab, cx| tab.edit_copy(copy, |line| line.foil = !line.foil, window, cx)).ok();
            })
        })
        .item(act("Remove".into(), CardTab::remove_copy))
}

/// A small label astride a card's top edge: its booster (left) or a mark
/// (right).
pub(super) fn tag(label: impl Into<SharedString>, right: bool, cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .absolute()
        .top(pt(-9.))
        .when(right, |el| el.right(pt(6.)))
        .when(!right, |el| el.left(pt(6.)))
        .px_1p5()
        .rounded(pt(4.))
        .bg(colors.editor_background.opacity(0.85))
        .border_1()
        .border_color(if right { colors.border } else { colors.border_focused })
        .text_size(theme::TEXT_UI_SM_SIZE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text)
        .whitespace_nowrap()
        .child(label.into())
}

/// A copy's marks: `Foil`, `Land` or `Proxy` for an extra.
pub(super) fn marks(foil: bool, extra: Option<Extra>) -> Option<String> {
    let mut marks = Vec::new();
    if foil {
        marks.push("Foil");
    }
    match extra {
        Some(Extra::Land) => marks.push("Land"),
        Some(Extra::Proxy) => marks.push("Proxy"),
        None => {}
    }
    (!marks.is_empty()).then(|| marks.join(" · "))
}

impl CardTab {
    pub(super) fn render_run_list(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(state) = &self.run else {
            return div()
                .p_6()
                .text_color(colors.text_muted)
                .child("This run's TOML doesn't parse yet; switch to TOML in the toolbar to fix it.")
                .into_any_element();
        };
        let header = self.render_run_header(state, cx);
        let recipe = &state.run.recipe;
        let mut notes = Vec::new();
        if !recipe.exclude.is_empty() {
            notes.push(format!("Never drawn: {}", recipe.exclude.join(", ")));
        }
        if !recipe.counts.is_empty() && !recipe.kind.boosters() {
            let counts: Vec<String> = recipe.counts.iter().map(|(card, n)| format!("{card} ×{n}")).collect();
            notes.push(format!("Counts: {}", counts.join(", ")));
        }
        if let ProxyCards::List(cards) = &recipe.extras.proxy_cards
            && recipe.kind.boosters()
            && !cards.is_empty()
        {
            notes.push(format!("Proxy cards: {}", cards.join(", ")));
        }
        if !notes.is_empty() {
            notes.push("(edit these in the TOML)".into());
        }
        let groups: Vec<AnyElement> = state
            .plan
            .groups
            .iter()
            .enumerate()
            .map(|(g, label)| self.render_group(state, g, label, window, cx))
            .collect();
        div()
            .id("run-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.drag.list_scroll)
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<DraggedCopy>, window, cx| {
                this.drag_in_view(event, this.drag.list_scroll.clone(), window, cx)
            }))
            .on_drop(cx.listener(|this, dragged: &DraggedCopy, window, cx| this.drop_copy(dragged, window, cx)))
            .bg(colors.editor_background)
            .child(header)
            .when(!notes.is_empty(), |el| {
                el.child(
                    div()
                        .px_4()
                        .pb_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_muted)
                        .child(notes.join(" · ")),
                )
            })
            .child(div().flex().flex_col().gap_2().px_4().pb_6().children(groups))
            .into_any_element()
    }

    fn render_group(
        &self,
        state: &RunState,
        g: usize,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let copies: Vec<usize> = (0..state.plan.copies.len()).filter(|&ix| state.plan.copies[ix].group == g).collect();
        let open = !self.collapsed.contains(&g);
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let extras = copies.iter().filter(|&&ix| state.plan.copies[ix].extra.is_some()).count();
        let count = format!(
            "{} card{}{}",
            copies.len() - extras,
            if copies.len() - extras == 1 { "" } else { "s" },
            if extras > 0 { format!(" + {extras} extra") } else { String::new() }
        );
        let this = cx.entity().downgrade();
        let drop = self.drag.drop_at(cx);
        let dragging = cx.has_active_drag();
        let end_target = drop == Some(DropAt::End(g));
        let end = if end_target { state.end_marker(g) } else { None };
        // Where a copy would go: a bar on the line between two cards.
        let bar = |right: bool| {
            div()
                .absolute()
                .top(pt(-1.))
                .bottom(pt(-1.))
                .w(pt(3.))
                .rounded(pt(1.5))
                .bg(colors.border_focused)
                .when(right, |el| el.right(pt(-1.5)))
                .when(!right, |el| el.left(pt(-1.5)))
        };
        let thumbs: Vec<AnyElement> = if open {
            copies
                .iter()
                .map(|&ix| {
                    let c = &state.plan.copies[ix];
                    let plan_card = &state.plan.cards[c.card];
                    let art = c.arts.first().cloned().flatten();
                    let slot = format!("run-list:{ix}");
                    let image = crate::card_image::view_side_with_art(
                        &plan_card.card,
                        &set,
                        &root,
                        crate::zoom::scaled(THUMB_WIDTH, cx),
                        art,
                        0,
                        slot,
                        window,
                        cx,
                    );
                    let path = card::folders::cards_dir(&root).join(format!("{}.toml", plan_card.name));
                    let name: SharedString = plan_card.card.name.clone().into();
                    let this = this.clone();
                    let menu_state = (ix, this.clone());
                    // Padded rather than spaced, so a drag between two
                    // cards is always over one of them.
                    div()
                        .id(("run-thumb", ix))
                        .relative()
                        .flex_none()
                        .p(pt(2.))
                        .cursor_pointer()
                        .when(dragging && self.drag.dragging == Some(ix), |el| el.opacity(0.35))
                        .child(image)
                        .when_some(marks(c.foil, c.extra), |el, marks| {
                            el.child(
                                div()
                                    .absolute()
                                    .bottom(pt(4.))
                                    .left(pt(4.))
                                    .px_1()
                                    .rounded(pt(3.))
                                    .bg(colors.editor_background.opacity(0.85))
                                    .text_size(pt(9.))
                                    .text_color(colors.text)
                                    .child(marks),
                            )
                        })
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(name.clone()).build(window, cx)
                        })
                        .on_drag(DraggedCopy::new(ix, cx), |dragged, offset, _, cx| dragged.ghost(offset, cx))
                        .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCopy>, _, cx| {
                            this.drag_over(event, |bounds, at| DropAt::on_card(ix, bounds, at), Rank::Card, cx)
                        }))
                        .when(drop == Some(DropAt::Before(ix)) || end == Some((ix, false)), |el| el.child(bar(false)))
                        .when(drop == Some(DropAt::After(ix)) || end == Some((ix, true)), |el| el.child(bar(true)))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone()))))
                        .context_menu(move |menu, _, cx| {
                            let (ix, this) = (menu_state.0, menu_state.1.clone());
                            let Some(tab) = this.upgrade() else { return menu };
                            let tab = tab.read(cx);
                            match &tab.run {
                                Some(state) => copy_menu(menu, this.clone(), state, ix),
                                None => menu,
                            }
                        })
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };
        // The whole group takes a drop at its end; its heading and cards
        // take theirs first.
        div()
            .id(("run-group-row", g))
            .flex()
            .flex_col()
            .gap_1()
            .py_1()
            .border_b_1()
            .border_color(colors.border_variant)
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCopy>, _, cx| {
                this.drag_over(event, |_, _| DropAt::End(g), Rank::Row, cx)
            }))
            .child(
                div()
                    .id(("run-group", g))
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap_2()
                    .rounded(pt(4.))
                    .cursor_pointer()
                    .when(end_target, |el| el.bg(colors.ghost_element_selected))
                    .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCopy>, _, cx| {
                        this.drag_over(event, |_, _| DropAt::End(g), Rank::Heading, cx)
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&g) {
                            this.collapsed.insert(g);
                        }
                        cx.notify();
                    }))
                    .child(div().w(pt(12.)).text_color(colors.text_placeholder).child(if open { "▾" } else { "▸" }))
                    .child(
                        div().text_size(theme::TEXT_UI_SIZE).font_weight(FontWeight::SEMIBOLD).child(label.to_string()),
                    )
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(count)),
            )
            .when(open, |el| el.child(div().flex().flex_row().flex_wrap().pl(pt(18.)).children(thumbs)))
            .into_any_element()
    }
}
