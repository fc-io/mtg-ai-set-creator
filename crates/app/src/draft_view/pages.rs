//! The simulator window, set-wide draft history and new draft setup.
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
    fn formats(&self, cx: &Context<Self>) -> Div {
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
    fn history_page(&self, cx: &Context<Self>) -> Div {
        let mut page = stack()
            .gap_3()
            .child(ui::page_heading(self.set.name.clone(), "New event   ·   You and seven opponents", cx))
            .child(self.formats(cx))
            .child(heading("Draft history"));
        if self.history.is_empty() {
            page = page.child(note("Choose a format above. Your saved events will appear here.", cx));
        }
        for (i, d) in self.history.iter().enumerate() {
            let n = d.pool(0).len();
            let title = if d.revealed {
                "Review"
            } else if d.complete() {
                "Build deck"
            } else {
                "Resume"
            };
            let mut actions = row().child(button(cx, ("load", i), title, true, move |v, cx| {
                let d = store::read(&v.root, &v.history[i].id)?;
                v.activate(d, true);
                v.drive(cx);
                Ok(())
            }));
            if d.complete() {
                actions = actions
                    .child(button(
                        cx,
                        ("redraft", i),
                        if d.deal.format == Format::Arena { "Same offers" } else { "Same packs" },
                        false,
                        move |v, _| {
                            let deal = v.history[i].deal.clone();
                            v.format = deal.format;
                            v.navigate(Page::Setup);
                            v.selected = None;
                            v.preview = Some(deal);
                            v.error = None;
                            Ok(())
                        },
                    ))
                    .child(button(
                        cx,
                        ("exclude", i),
                        match (d.deal.format, d.excluded) {
                            (Format::Sealed, true) => "Include in analytics & Arena offers",
                            (Format::Sealed, false) => "Exclude from analytics & Arena offers",
                            (_, true) => "Include in rankings",
                            (_, false) => "Exclude from rankings",
                        },
                        false,
                        move |v, cx| {
                            let mut record = store::read(&v.root, &v.history[i].id)?;
                            record.excluded = !record.excluded;
                            store::save(&v.root, &record)?;
                            cx.emit(DraftEvent::Changed(format!("drafts/{}.json", record.id)));
                            v.refresh();
                            Ok(())
                        },
                    ));
            }
            page = page.child(
                panel(cx)
                    .child(
                        row()
                            .child(heading(format!("{}   ·   {}", d.deal.format.label(), d.deal.name)))
                            .child(note(stamp(&d.id), cx)),
                    )
                    .child(format!(
                        "{}   ·   {}   ·   {} builds   ·   Seed {}",
                        if d.deal.format == Format::Sealed {
                            format!("{n} cards in pool")
                        } else {
                            format!("{n} / {} picks", d.deal.picks_per_seat())
                        },
                        d.model,
                        d.builds.len(),
                        d.deal.seed
                    ))
                    .child(actions),
            );
        }
        page.child(note("Saved in this set’s drafts/ folder. Shared sets also share the draft log.", cx))
    }
    fn setup_page(&self, cx: &Context<Self>) -> Div {
        let mut page =
            stack().gap_3().child(ui::page_heading("New event", self.set.name.clone(), cx)).child(self.formats(cx));
        for (recipe, label) in [(true, "Booster recipe · use the listed print runs"), (false, "Single print run")] {
            let mut choices = row();
            let mut any = false;
            for (i, source) in self.sources.iter().enumerate().filter(|(_, s)| s.1 == recipe) {
                any = true;
                choices = choices.child(button(
                    cx,
                    ("run", i),
                    source.0.clone(),
                    self.selected.as_ref() == Some(source),
                    move |v, _| {
                        v.selected = Some(v.sources[i].clone());
                        v.prepare(v.new_seed());
                        Ok(())
                    },
                ));
            }
            if any {
                page = page.child(stack().child(note(label, cx)).child(choices));
            }
        }
        if self.sources.is_empty() && self.preview.is_none() {
            return page.child("Create a print run in this set to start drafting.");
        }
        if self.format != Format::Arena && matches!(self.selected, Some((_, false))) {
            page = page.child(row().child("Cards per pack").children([9usize, 12, 14, 15, 16].map(|size| {
                button(cx, ("size", size), size.to_string(), self.size == size, move |v, _| {
                    v.size = size;
                    v.prepare(v.new_seed());
                    Ok(())
                })
            })));
        }
        if self.format == Format::Arena && self.selected.is_some() {
            let mut sampling = row().child("History for Arena offers");
            for (i, (f, label)) in
                [(Filter::Both, "Human + LLM"), (Filter::Human, "Human"), (Filter::Llm, "LLM")].into_iter().enumerate()
            {
                sampling = sampling.child(button(cx, ("sampling", i), label, self.sampling == f, move |v, _| {
                    v.sampling = f;
                    v.prepare(v.preview.as_ref().map(|d| d.seed));
                    Ok(())
                }));
            }
            page = page.child(stack().child(sampling).child(self.arena_settings(cx)).child(note(
                "At 100%, top Booster and Arena picks and frequent Sealed inclusions get the full history bonus. \
                 With little history, offers stay close to random.",
                cx,
            )));
        }
        let Some(deal) = &self.preview else { return page };
        let detail = match deal.format {
            Format::Booster => format!("24 packs × {} cards   ·   {} left over", deal.size(), deal.leftovers),
            Format::Sealed => {
                format!("6 packs × {} cards per player   ·   {} cards in your pool", deal.size(), 6 * deal.size())
            }
            Format::Arena if self.selected.is_none() => "45 rounds   ·   Original offers, unchanged".into(),
            Format::Arena if self.arena_strength == 0 => "Uniform draw   ·   All cards equally likely".into(),
            Format::Arena if deal.arena_ranked == 0 => "No matching history   ·   All cards equally likely".into(),
            Format::Arena => format!("Matching history for {} of {} cards", deal.arena_ranked, deal.cards.len()),
        };
        let mut info =
            row().child(heading(deal.name.clone())).child(detail).child(note(format!("Seed {}", deal.seed), cx));
        if self.selected.is_some() {
            info = info.child(button(cx, "shuffle", "Reshuffle", false, |v, _| {
                v.prepare(Some(chrono::Utc::now().timestamp_micros() as u64));
                Ok(())
            }));
        }
        page = page.child(
            panel(cx).child(info).child(note(deal.runs.keys().cloned().collect::<Vec<_>>().join("   +   "), cx)),
        );
        let mut models = row().child(button(cx, "offline", "Local bots", self.local, |v, _| {
            v.local = true;
            Ok(())
        }));
        if let Some(model) = &self.model {
            models = models.child(button(cx, "live", format!("7 LLMs · {model}"), !self.local, |v, _| {
                v.local = false;
                Ok(())
            }));
        } else {
            models = models.child(note("Set up Codex or Claude to draft against LLMs.", cx));
        }
        page = page.child(models);
        if !self.local {
            let requests = 7 * (deal.picks_per_seat() + 1);
            page = page.child(note(format!("Starting sends each opponent’s visible cards and strategy to the provider. {requests} requests including seven builds, plus any retries. Provider limits and charges may apply."), cx));
        } else {
            page = page
                .child(note("Offline scoring with local explanations. Bot decisions are labeled Local, not LLM.", cx));
        }
        if self.format == Format::Booster && !self.history.is_empty() {
            let mut guide = row().child(button(cx, "blind", "Blind draft", !self.guided, |v, _| {
                v.guided = false;
                Ok(())
            }));
            for (i, (f, label)) in
                [(Filter::Human, "Human guide"), (Filter::Llm, "LLM guide"), (Filter::Both, "Combined guide")]
                    .into_iter()
                    .enumerate()
            {
                guide = guide.child(button(cx, ("guide", i), label, self.guided && self.filter == f, move |v, _| {
                    v.guided = true;
                    v.filter = f;
                    Ok(())
                }));
            }
            page = page.child(guide);
            if self.guided {
                page = page.child(note(
                    format!(
                        "{} matching cards ranked from completed drafts. Guided drafts don’t train the next ranking.",
                        self.guide(deal).len()
                    ),
                    cx,
                ));
            }
        }
        page.child(note("Packs, picks, strategy notes and decks are saved to drafts/ in the set repository, visible to collaborators.",cx))
            .child(row().child(button(cx,"start",match (self.local,self.format) { (true,Format::Sealed)=>"Open sealed pool →", (false,Format::Sealed)=>"Open pool & start LLM builds →",(true,_)=>"Start local draft →",(false,_)=>"Start LLM draft →" },true,|v,cx|v.start(cx))))
            .when(self.format==Format::Booster && self.selected.is_some(),|el|el.child(self.batch_panel(cx)))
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
            "p" => {
                if let Some(id) = self.focus.or(self.hover) {
                    self.pin(id);
                }
            }
            "escape" => {
                self.pins.clear();
                self.focus = None;
                self.hover = None;
                self.back = false;
            }
            "d" if !d.complete() => self.collapsed = !self.collapsed,
            "1" | "2" | "3" if d.deal.format == Format::Arena => {
                let Some(t) = d.turn(0) else { return };
                self.focus = t.offered.get((keys.key.as_bytes()[0] - b'1') as usize).copied();
                self.back = false;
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
        } else {
            tabs.extend([(Page::Setup, "New event"), (Page::Rank, "Pick order"), (Page::Analytics, "Set analytics")]);
        }
        let nav = row()
            .px_4()
            .py_2()
            .bg(colors.panel_background)
            .child(heading(self.current.as_ref().map_or_else(
                || "Draft Simulator".to_owned(),
                |d| format!("{}   ·   {}", self.set.name, d.deal.format.label()),
            )))
            .children(tabs.into_iter().enumerate().map(|(i, (page, label))| {
                button(cx, ("tab", i), label, self.page == page, move |v, _| {
                    if v.page != page {
                        v.navigate(page);
                    }
                    Ok(())
                })
            }));
        let body = match (&self.current, self.page) {
            (Some(d), Page::Table) => self.table(d, window, cx),
            (Some(d), Page::Results) => self.results(d, cx),
            (Some(d), Page::Replay) => self.replay(d, window, cx),
            (_, Page::Setup) => self.setup_page(cx),
            (_, Page::Rank | Page::Analytics) => self.ranks(cx),
            _ => self.history_page(cx),
        };
        let mut area = stack().p_4().gap_3();
        if let Some(error) = &self.error {
            area = area.child(div().text_color(colors.error).child(error.clone()));
        }
        if !self.notice.is_empty() {
            area = area.child(div().text_color(colors.text_accent).child(self.notice.clone()));
        }
        let mut content = div().flex().flex_1().min_h_0().child(
            div()
                .id("draft-scroll")
                .flex_1()
                .min_w_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(area.child(body).child(div().h(pt(32.)))),
        );
        if let Some(d) = &self.current
            && let Some(width) = self.rail(window)
        {
            let mut rail = div().id("draft-rail").w(px(width)).flex_none().overflow_y_scroll().pt_4().pr_4().pb_4();
            let charts = self.page == Page::Table && (d.complete() || !self.collapsed);
            if let Some(id) = self.focus.or(self.hover) {
                rail = rail.child(self.inspector(d, id, window, cx));
            } else {
                rail = rail.child(
                    panel(cx)
                        .child(heading("Card preview"))
                        .child(note("Hover over a card to preview it. Click to keep it here.", cx)),
                );
            }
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
    }
}
