//! Play Mode's window, set-wide draft history and new draft setup.
use super::start::Mode;
use super::*;
use crate::deck_sections::{DRAFT_CONTEXT, DuplicateCards, Sections, expand, select};
use crate::workspace::resize;
use gpui_kit::component::input::{Copy, Redo, SelectAll, Undo};
use gpui_kit::prelude::FluentBuilder as _;

pub(super) fn button(
    cx: &Context<DraftView>,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    action: impl Fn(&mut DraftView, &mut Context<DraftView>) -> Result<()> + 'static,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let el = ui::small_button(id, label, cx).py_1().px_3();
    let el = if active {
        el.text_color(colors.text_accent).border_color(colors.border_focused).bg(colors.ghost_element_selected)
    } else {
        el
    };
    el.on_click(cx.listener(move |v, _, _, cx| {
        v.notice.clear();
        if let Err(e) = action(v, cx) {
            v.error = Some(format!("{e:#}"));
        }
        cx.notify();
    }))
}
pub(super) use crate::ui::{note, panel, row, stack};
pub(super) fn heading(s: impl Into<SharedString>) -> Div {
    div().text_size(pt(16.)).font_weight(FontWeight::SEMIBOLD).child(s.into())
}
pub(super) fn stamp(id: &str) -> String {
    id.split('-')
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(chrono::DateTime::from_timestamp_micros)
        .map(|d| d.with_timezone(&chrono::Local).format("%b %e, %Y  %H:%M").to_string())
        .unwrap_or_else(|| id.to_string())
}
impl DraftView {
    fn area_keys(&self, window: &Window) -> bool {
        self.deck_shown() && expand::free_to(window)
    }

    fn shortcut(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &e.keystroke;
        let m = keys.modifiers;
        if m.control || m.platform || m.alt || self.page != Page::Table {
            return;
        }
        if keys.key == "escape" && expand::escape(self, window, cx) {
            return cx.stop_propagation();
        }
        // The pack's keys act on what is out of sight: the page first, and
        // no card is picked unseen.
        let of_pack = matches!(keys.key.as_str(), "d" | "1" | "2" | "3" | "enter");
        if of_pack && self.deck_only() {
            return;
        }
        if of_pack && self.current.as_ref().is_some_and(|d| !d.complete()) && self.eyes.collapse() {
            cx.notify();
            if keys.key == "enter" {
                return cx.stop_propagation();
            }
        }
        let Some(d) = &self.current else { return };
        match keys.key.as_str() {
            "escape" if !self.selecting.is_empty() => self.selecting.clear(),
            "escape" => self.focus = None,
            "delete" | "backspace" if !self.selecting.is_empty() => {
                if let Err(e) = self.remove_group(cx) {
                    self.error = Some(format!("{e:#}"));
                }
            }
            // The added basic under the pointer goes.
            "delete" | "backspace" => {
                let Some((main, slot, nth)) = self.pointed.copy() else { return };
                if !Sections::counted(self, &slot) {
                    return;
                }
                if let Err(e) = Sections::step(self, main, &slot, nth, false, cx) {
                    self.error = Some(format!("{e:#}"));
                }
            }
            "d" if !d.complete() => self.collapsed = !self.collapsed,
            "1" | "2" | "3" if d.deal.format == Format::Arena => {
                let Some(t) = d.turn(0) else { return };
                self.focus = t.offered.get((keys.key.as_bytes()[0] - b'1') as usize).copied();
                self.hover = self.focus.or(self.hover);
            }
            "enter" => {
                let Some(id) = self.focus else { return };
                if !d.turn(0).is_some_and(|t| t.offered.contains(&id)) {
                    return;
                }
                if let Err(e) = self.choose(id, !m.shift, cx) {
                    self.error = Some(format!("{e:#}"));
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl Render for DraftView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reload_home_if_stale(cx);
        self.load_frozen(cx);
        if !self.has_room() {
            return div().id("simulator").relative().size_full().children(self.measured(cx));
        }
        let colors = theme::colors(cx);
        let title = match (&self.current, self.mode()) {
            (Some(d), _) => format!("{}   ·   {}", self.set.name, d.deal.format.label()),
            (None, None) => "Play Mode".to_owned(),
            (None, Some(Mode::Limited)) => "Limited".to_owned(),
            (None, Some(Mode::Constructed)) => "Constructed".to_owned(),
        };
        let mut nav = row().px_4().py_2().bg(colors.panel_background);
        if self.page != Page::Start {
            // Back to the start screen, to choose the other mode.
            nav = nav
                .child(
                    ui::small_button("play-mode-start", "Play Mode", cx)
                        .py_1()
                        .px_2()
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new("Choose Limited or Constructed")
                                .build(window, cx)
                        })
                        .on_click(cx.listener(|v, _, _, cx| v.open_start(cx)))
                        .test_support(),
                )
                .child(div().text_color(colors.text_muted).child("›"));
        }
        let nav = nav.child(heading(title)).children(self.menu().into_iter().enumerate().map(|(i, (page, label))| {
            button(cx, ("tab", i), label, self.page == page, move |v, cx| {
                v.open_tab(page, cx);
                Ok(())
            })
            .test_support()
        }));
        select::new_pass(self);
        let filling = self.filling();
        if filling.is_none() {
            self.eyes.collapse();
        }
        if let Some(d) = &self.current {
            for main in [true, false] {
                self.eyes.laid_out(main, (d.layout.area(main).sort, Default::default()), false);
            }
        }
        let filled = filling.map(|main| self.filled(main, window, cx));
        let body = match self.shown_part() {
            _ if filled.is_some() => div(),
            Some(part) => self.part(part, window, cx),
            None if self.page == Page::Start => self.start_page(cx),
            None => div(),
        };
        let mut area = stack().p_4().gap_3();
        if let Some(error) = &self.error {
            area = area.child(div().text_color(colors.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            area = area.child(row().child(div().text_color(colors.text_accent).child(self.notice.clone())));
        }
        let content = div().flex().flex_1().min_h_0();
        let games = match self.games_of {
            sets::Games::Limited => self.game.clone(),
            sets::Games::Constructed => self.constructed.clone(),
        };
        let mut content = if let Some(filled) = filled {
            content.child(filled)
        } else if self.page == Page::Game
            && let Some(games) = games
        {
            content.child(games)
        } else if self.shown_part() == Some(pane::Part::PickOrder) {
            content.child(self.pick_order_page(window, cx))
        } else if self.page == Page::Decks {
            // A box of its own size: the view's lists need a definite height.
            content.child(
                div()
                    .id("decks")
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(div().absolute().top_0().left_0().size_full().child(self.decks_page(cx))),
            )
        } else {
            let page = div().id("draft-scroll").flex_1().min_w_0().overflow_y_scroll().track_scroll(&self.scroll);
            let body = area.child(body).child(div().h(pt(32.)));
            content.child(select::surface(self, page, body, cx))
        };
        if self.commands_shown(cx)
            && let Some(d) = &self.current
        {
            content = content.child(resize::sidebar_handle(cx)).children(self.commands(d, window, cx));
        } else if let Some(d) = &self.current
            && let Some(width) = self.rail(window, cx)
        {
            let mut rail = div().id("draft-rail").w(px(width)).flex_none().overflow_y_scroll().pt_4().pr_4().pb_4();
            let charts = self.page == Page::Table && self.deck_shown();
            rail = rail.child(self.preview(d, window, cx));
            if charts {
                rail = rail.child(div().mt_3().child(self.charts(d, cx)));
            }
            content = content.child(rail.test_support());
        }
        let views = if filling.is_none() { self.view_row(window, cx) } else { None };
        let view = crate::deck_sections::eye::holding(self, div().id("simulator"), window, cx);
        view.track_focus(&self.keys)
            .on_key_down(cx.listener(Self::shortcut))
            .when(self.page == Page::Table && !self.shows_pool(), |el| {
                el.key_context(DRAFT_CONTEXT)
                    .on_action(cx.listener(|v, _: &Undo, _, cx| v.step_back(false, cx)))
                    .on_action(cx.listener(|v, _: &Redo, _, cx| v.step_back(true, cx)))
                    .on_action(cx.listener(|v, _: &SelectAll, _, cx| select::select_all(v, cx)))
                    .on_action(cx.listener(|v, _: &Copy, _, cx| v.copy_group(cx)))
                    .on_action(cx.listener(|v, _: &DuplicateCards, window, cx| {
                        if v.area_keys(window) {
                            select::duplicate(v, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &expand::ExpandDeckArea, window, cx| {
                        if v.area_keys(window) {
                            expand::toggle_focused(v, window, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &expand::ZoomDeckAreaOut, window, cx| {
                        if v.area_keys(window) {
                            expand::zoom_focused(v, false, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &expand::ZoomDeckAreaIn, window, cx| {
                        if v.area_keys(window) {
                            expand::zoom_focused(v, true, cx);
                        }
                    }))
            })
            .flex()
            .flex_col()
            .size_full()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            // The start screen has nothing to go to but its two choices; a
            // pane shows its part alone.
            .children((self.page != Page::Start && filling.is_none() && !self.in_pane()).then(|| nav.flex_none()))
            .children(views)
            .child(content.id("draft-body").when(self.event_tab(), |el| el.on_drag_move(resize::sidebar_dragged)))
            .children(self.popup(window, cx))
            .children(self.measured(cx))
            .children(select::count_line(self, cx).filter(|_| filling.is_none() || !cx.has_active_drag()))
    }
}
