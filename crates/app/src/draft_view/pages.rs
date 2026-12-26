//! Play Mode's window, set-wide draft history and new draft setup.
use super::*;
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
pub(super) fn row() -> Div {
    div().flex().flex_row().flex_wrap().gap_2().items_center()
}
pub(super) fn stack() -> Div {
    div().flex().flex_col().gap_2().min_w_0()
}
pub(super) fn panel(cx: &App) -> Div {
    let c = theme::colors(cx);
    stack().rounded(pt(7.)).border_1().border_color(c.border).bg(c.panel_background).p_3()
}
pub(super) fn note(s: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(s.into())
}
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
    pub(super) fn formats(&self, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let mut choices = row().items_stretch().gap_3();
        for (i, (format, title, caption)) in [
            (Format::Booster, "Booster draft", "Pass three packs left, right, then left."),
            (Format::Sealed, "Sealed", "Open six boosters and build from the full pool."),
            (Format::Arena, "Arena", "Choose one of three cards, 45 times. No passing."),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.page == Page::Setup && self.format == format;
            choices = choices.child(
                panel(cx)
                    .id(("format", i))
                    .flex_1()
                    .min_w(pt(205.))
                    .p_4()
                    .cursor_pointer()
                    .hover(|h| h.border_color(c.text_accent).bg(c.ghost_element_hover))
                    .when(active, |el| el.border_color(c.text_accent).bg(c.ghost_element_selected))
                    .child(
                        row()
                            .justify_between()
                            .child(heading(title))
                            .child(div().text_color(c.text_accent).child(if active { "✓" } else { "→" })),
                    )
                    .child(note(caption, cx))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.format = format;
                        if v.page != Page::Setup || v.selected.is_none() {
                            v.navigate(Page::Setup);
                        } else {
                            v.guided = false;
                            v.prepare(v.new_seed());
                        }
                        cx.notify();
                    })),
            );
        }
        choices
    }
}
impl DraftView {
    fn shortcut(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &e.keystroke;
        let m = keys.modifiers;
        if m.control || m.platform || m.alt || self.page != Page::Table {
            return;
        }
        let Some(d) = &self.current else { return };
        match keys.key.as_str() {
            "escape" => self.focus = None,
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
        let colors = theme::colors(cx);
        let mut tabs = vec![(Page::History, if self.current.is_some() { "← Home" } else { "Home" })];
        if let Some(d) = &self.current {
            tabs.push((Page::Table, if d.complete() { "Deck builder" } else { "Draft table" }));
            if d.revealed {
                tabs.push((Page::Results, "Results"));
                if d.deal.format != Format::Sealed {
                    tabs.push((Page::Replay, "Replay"));
                }
            }
        } else if self.limited().is_some() {
            tabs.extend([(Page::Setup, "New event"), (Page::Rank, "Pick order"), (Page::Analytics, "Set analytics")]);
        }
        if self.game.is_some() || self.constructed.is_some() {
            tabs.push((Page::Game, "Games"));
        }
        if self.library().is_some() {
            tabs.push((Page::Decks, DECKS_TAB));
        }
        let nav = row()
            .px_4()
            .py_2()
            .bg(colors.panel_background)
            .child(heading(self.current.as_ref().map_or_else(
                || "Play Mode".to_owned(),
                |d| format!("{}   ·   {}", self.set.name, d.deal.format.label()),
            )))
            .children(tabs.into_iter().enumerate().map(|(i, (page, label))| {
                button(cx, ("tab", i), label, self.page == page, move |v, cx| {
                    if page == Page::Game && v.game.is_some() {
                        v.open_games(cx);
                    } else if page == Page::Game {
                        v.open_constructed_games(cx);
                    } else if v.page != page {
                        v.leave_games(cx);
                        v.navigate(page);
                    }
                    Ok(())
                })
            }));
        let set = self.limited().is_some();
        let body = match (&self.current, self.page) {
            (Some(d), Page::Table) => self.table(d, window, cx),
            (Some(d), Page::Results) => self.results(d, cx),
            (Some(d), Page::Replay) => self.replay(d, window, cx),
            (_, Page::Setup) if set => self.setup_page(cx),
            (_, Page::Rank | Page::Analytics) if set => self.ranks(cx),
            (_, Page::Game | Page::Decks) => div(),
            _ => self.home_page(window, cx),
        };
        let mut area = stack().p_4().gap_3();
        if let Some(error) = &self.error {
            area = area.child(div().text_color(colors.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            let mut line = row().child(div().text_color(colors.text_accent).child(self.notice.clone()));
            // Home's Delete of a library game: Undo while its notice shows.
            if let Some(deleted) = self.undo_game.as_ref().filter(|deleted| deleted.notice == self.notice) {
                let entry = deleted.entry.clone();
                line = line
                    .child(button(cx, "undo-delete-game", "Undo", false, move |v, cx| v.undo_library_game(&entry, cx)));
            }
            area = area.child(line);
        }
        let content = div().flex().flex_1().min_h_0();
        let games = match self.games_of {
            sets::Games::Limited => self.game.clone(),
            sets::Games::Constructed => self.constructed.clone(),
        };
        let mut content = if self.page == Page::Game
            && let Some(games) = games
        {
            content.child(games)
        } else if self.page == Page::Decks {
            content.child(div().id("decks").flex_1().min_w_0().overflow_y_scroll().child(self.decks_page(cx)))
        } else {
            content.child(
                div()
                    .id("draft-scroll")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(area.child(body).child(div().h(pt(32.)))),
            )
        };
        if let Some(d) = &self.current
            && let Some(width) = self.rail(window)
        {
            let mut rail = div().id("draft-rail").w(px(width)).flex_none().overflow_y_scroll().pt_4().pr_4().pb_4();
            let charts = self.page == Page::Table && (d.complete() || !self.collapsed);
            rail = rail.child(self.preview(d, window, cx));
            if charts {
                rail = rail.child(div().mt_3().child(self.charts(d, cx)));
            }
            content = content.child(rail);
        }
        div()
            .id("simulator")
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::shortcut))
            .flex()
            .flex_col()
            .size_full()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(nav.flex_none())
            .child(content)
            .children(self.floating_preview(window, cx))
    }
}
