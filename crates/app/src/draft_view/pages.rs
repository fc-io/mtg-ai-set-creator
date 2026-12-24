//! The shared tab chrome, set-wide draft history and new draft setup.
use super::*;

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
    fn history_page(&self, cx: &Context<Self>) -> Div {
        let mut page = stack().gap_3().child(ui::page_heading("Draft history", self.set.name.clone(), cx));
        if self.history.is_empty() {
            page = page.child(
                panel(cx)
                    .child(heading("Test your set before draft night"))
                    .child("Draft against seven opponents, build your deck and follow each pick around the table.")
                    .child(row().child(button(cx, "first-draft", "Choose print runs →", true, |v, _| {
                        v.navigate(Page::Setup);
                        Ok(())
                    }))),
            );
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
                    .child(button(cx, ("redraft", i), "Same packs", false, move |v, _| {
                        let deal = v.history[i].deal.clone();
                        v.navigate(Page::Setup);
                        v.selected = None;
                        v.preview = Some(deal);
                        v.error = None;
                        Ok(())
                    }))
                    .child(button(
                        cx,
                        ("exclude", i),
                        if d.excluded { "Include in rankings" } else { "Exclude from rankings" },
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
                    .child(row().child(heading(d.deal.name.clone())).child(note(stamp(&d.id), cx)))
                    .child(format!(
                        "{} / {} picks   ·   {}   ·   {} builds   ·   Seed {}",
                        n,
                        3 * d.deal.size(),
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
        let mut page = stack().gap_3().child(ui::page_heading(
            "New draft",
            "8 seats   ·   3 packs each   ·   Left / Right / Left",
            cx,
        ));
        for (recipe, label) in
            [(true, "Booster recipe · use the listed print runs"), (false, "Single print run · shuffle as a cube")]
        {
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
                        v.prepare(None);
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
        if matches!(self.selected, Some((_, false))) {
            page = page.child(row().child("Cards per pack").children([9usize, 12, 14, 15, 16].map(|size| {
                button(cx, ("size", size), size.to_string(), self.size == size, move |v, _| {
                    v.size = size;
                    v.prepare(None);
                    Ok(())
                })
            })));
        }
        let Some(deal) = &self.preview else { return page };
        let mut info = row()
            .child(heading(format!("{}   ·   24 × {} cards", deal.name, deal.size())))
            .child(note(format!("{} left over   ·   Seed {}", deal.leftovers, deal.seed), cx));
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
            page=page.child(note(format!("Starting sends each seat’s visible card text, picks and strategy to the provider. {} requests including forced picks and seven builds, plus any retries. Provider limits and charges may apply.",7*(deal.size()*3+1)),cx));
        } else {
            page = page
                .child(note("Offline scoring with local explanations. These picks are labeled Local, not LLM.", cx));
        }
        if !self.history.is_empty() {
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
            .child(row().child(button(cx,"start",if self.local{"Start local draft →"}else{"Start LLM draft →"},true,|v,cx|v.start(cx))))
    }
}
impl Render for DraftView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let mut tabs = vec![(Page::History, "History")];
        if let Some(d) = &self.current {
            tabs.push((Page::Table, if d.complete() { "Deck builder" } else { "Draft table" }));
            if d.revealed {
                tabs.extend([(Page::Results, "Results"), (Page::Replay, "Replay")]);
            }
        } else {
            tabs.extend([(Page::Setup, "New draft"), (Page::Rank, "Pick order"), (Page::Analytics, "Set analytics")]);
        }
        let nav = row().px_4().py_2().bg(colors.panel_background).child(heading("Drafts")).children(
            tabs.into_iter().enumerate().map(|(i, (page, label))| {
                button(cx, ("tab", i), label, self.page == page, move |v, _| {
                    v.navigate(page);
                    Ok(())
                })
            }),
        );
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
        div()
            .flex()
            .flex_col()
            .size_full()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .bg(colors.editor_background)
            .child(nav.flex_none())
            .child(
                div()
                    .id("draft-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(area.child(body).child(div().h(pt(32.)))),
            )
    }
}
