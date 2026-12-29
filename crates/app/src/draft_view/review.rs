//! The reveal, timeline and pick order are read from recorded decisions,
//! not re-created by a model when the user opens a historical draft.
use super::{pages::*, play::stats, *};

fn owner(s: &Source) -> String {
    match s {
        Source::Human => "Human".into(),
        Source::Local => "Non-LLM bot".into(),
        Source::Llm(model) => format!("LLM · {model}"),
    }
}
fn seat_name(s: usize) -> String {
    if s == 0 { "Human".into() } else { format!("Seat {}", s + 1) }
}
/// The pick order's sources, in order. Non-LLM bots follow fixed rules,
/// so their picks are never offered as an order.
pub(super) const SOURCES: [(Filter, &str); 3] =
    [(Filter::Human, "Human"), (Filter::Llm, "LLMs"), (Filter::Both, "Human · LLM breaks ties")];
/// The source shown: an old view state's non-LLM bots show people's.
pub(super) fn shown_filter(filter: Filter) -> Filter {
    if filter == Filter::Local { Filter::Human } else { filter }
}
/// A card's score in `filter`'s order: in the combined order, a dash for
/// a card no person was offered in a completed draft.
pub(super) fn rank_score(r: &ranking::Row, filter: Filter, decimals: usize) -> String {
    if filter == Filter::Both && r.human == 0 { "—".into() } else { format!("{:.decimals$}%", r.score * 100.) }
}
/// A card's figures in the pick order: score, picks and offers, average
/// pick, first picks (a dash for none), main-deck share and revision; in
/// the combined order, any tie-breaks in priority order.
pub(super) fn rank_figures(r: &ranking::Row, filter: Filter) -> String {
    let avg = if r.picked > 0 { format!("{:.1}", r.average) } else { "—".to_string() };
    let first = if r.first > 0 { r.first.to_string() } else { "—".to_string() };
    let mut text = format!(
        "{}   ·   {} picks / {} offers   ·   Avg {avg}   ·   First picks {first}   ·   Main {}/{}   ·   rev {}",
        rank_score(r, filter, 0),
        r.picked,
        r.offered,
        r.played,
        r.built,
        &r.revision[..r.revision.len().min(6)]
    );
    if filter == Filter::Both {
        if let Some(score) = r.unfinished_human {
            text.push_str(&format!("   ·   Unfinished human {:.0}%", score * 100.));
        }
        if r.llm > 0 {
            text.push_str(&format!("   ·   LLM {:.0}%", r.tiebreak * 100.));
        }
        if let Some(score) = r.unfinished_llm {
            text.push_str(&format!("   ·   Unfinished LLM {:.0}%", score * 100.));
        }
        if r.human == 0 && r.unfinished_human.is_none() {
            text.push_str("   ·   not yet offered to a person · LLM order");
        }
    }
    text
}
impl DraftView {
    fn seats(&self, cx: &Context<Self>, compare: bool) -> Div {
        let prefix = if compare { "compare" } else { "seat" };
        let chosen = if compare { self.compare } else { self.seat };
        row().child(note(if compare { "Compare" } else { "Player" }, cx)).children((0..SEATS).map(|s| {
            button(cx, (prefix, s), seat_name(s), chosen == s, move |v, _| {
                if compare {
                    v.compare = s;
                } else {
                    v.seat = s;
                    v.version = None;
                    v.focus = None;
                    v.hover = None;
                }
                Ok(())
            })
            .test_support()
        }))
    }
    fn deck_panel(&self, d: &Draft, seat: usize, primary: bool, cx: &Context<Self>) -> Div {
        let mut pane = panel(cx).flex_1().min_w(pt(210.)).child(heading(seat_name(seat)));
        let builds = d.builds.iter().filter(|b| b.seat == seat).collect::<Vec<_>>();
        let selected = if primary { self.version.and_then(|i| builds.get(i)) } else { None };
        let b = selected.or_else(|| builds.last()).copied();
        let Some(b) = b else {
            return pane.child(if seat == 0 {
                "No saved build. Use Save build in the deck builder."
            } else {
                "No completed build yet."
            });
        };
        if primary && builds.len() > 1 {
            pane = pane.child(row().children((0..builds.len()).map(|i| {
                button(
                    cx,
                    ("version", i),
                    format!("Build {}", i + 1),
                    self.version.unwrap_or(builds.len() - 1) == i,
                    move |v, _| {
                        v.version = Some(i);
                        Ok(())
                    },
                )
            })));
        }
        let text = deck::list_with_names(d, b, |id| self.name(d, id), self.basics(d));
        let export = deck::list(d, b);
        let mut actions =
            row().child(button(cx, ("copy-deck", usize::from(primary)), "Copy deck", false, move |v, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(export.clone()));
                v.notice = "Deck and sideboard copied.".into();
                Ok(())
            }));
        if primary && seat == 0 {
            let mut work = b.clone();
            work.assessment.clear();
            work.strategy_review.clear();
            actions = actions.child(button(cx, "restore", "Edit this build", false, move |v, cx| {
                v.change(cx, |d| {
                    d.working = work.clone();
                    Ok(())
                })?;
                v.navigate(Page::Table);
                Ok(())
            }));
        } else if primary && !self.busy && !self.paused && seat != 0 {
            actions = actions.child(button(
                cx,
                "rebuild",
                if d.local { "Rebuild" } else { "Rebuild · 1 AI call" },
                false,
                move |v, cx| {
                    v.version = None;
                    v.on_desk(cx, |v, cx| v.run(vec![seat], cx));
                    Ok(())
                },
            ));
        }
        pane = pane
            .child(note(owner(&b.source), cx))
            .child(note(stats(d, b), cx))
            .child(actions)
            .child(heading("Deck assessment"))
            .child(b.assessment.clone());
        if !b.strategy_review.is_empty() {
            pane = pane.child(heading("How the strategy worked")).child(b.strategy_review.clone());
        }
        if primary {
            pane = pane.child(self.highlights(d, b, cx));
        }
        pane.child(note(text, cx))
    }
    pub(super) fn results(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let done = (0..d.seats()).filter(|&s| d.latest(s).is_some()).count();
        stack()
            .gap_3()
            .child(
                row()
                    .child(heading(format!("{} · {done} of 8 decks", d.deal.name)))
                    .child(self.controls(d, cx))
                    .children(
                        d.latest(0)
                            .map(|_| button(cx, "play-deck", "Play this deck →", true, |v, cx| v.play_deck(cx))),
                    ),
            )
            .child(self.seats(cx, false))
            .child(self.seats(cx, true))
            .child(row().items_start().child(self.deck_panel(d, self.seat, true, cx)).child(self.deck_panel(
                d,
                self.compare,
                false,
                cx,
            )))
    }
    pub(super) fn follow(&mut self, id: Id) {
        if let Some(d) = &self.current
            && let Some(p) = d.picks.iter().find(|p| p.chosen == id)
        {
            self.seat = p.seat;
            self.pos = p.round * d.deal.size() + p.number;
            self.focus = None;
            self.hover = None;
            let visits = d
                .picks
                .iter()
                .filter(|p| p.offered.contains(&id))
                .map(|p| format!("{} ({})", seat_name(p.seat), p.number + 1))
                .collect::<Vec<_>>();
            let status = d
                .latest(p.seat)
                .map_or("No saved build", |b| if b.main.contains(&id) { "Main deck" } else { "Sideboard" });
            self.notice = format!("{} · {} · {status}", self.name(d, id), visits.join(" → "));
        }
    }
    pub(super) fn replay(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = stack().gap_3().child(self.seats(cx, false));
        let picks = d.picks.iter().filter(|p| p.seat == self.seat).collect::<Vec<_>>();
        let Some(p) = picks.get(self.pos) else { return page };
        let mut nav = row();
        let max = picks.len() - 1;
        let arena = d.deal.format == Format::Arena;
        for (i, (label, pos)) in [
            ("←", self.pos.saturating_sub(1)),
            if arena { ("1", 0) } else { ("Pack 1", 0) },
            if arena { ("16", 15) } else { ("Pack 2", d.deal.size()) },
            if arena { ("31", 30) } else { ("Pack 3", d.deal.size() * 2) },
            ("→", (self.pos + 1).min(max)),
        ]
        .into_iter()
        .enumerate()
        {
            nav = nav.child(
                button(cx, ("seek", i), label, false, move |v, _| {
                    v.pos = pos;
                    v.hover = None;
                    v.focus = None;
                    Ok(())
                })
                .test_support(),
            );
        }
        let label = if arena {
            format!("Pick {} of {} · {}", p.number + 1, picks.len(), owner(&p.source))
        } else {
            format!("Pack {} · Pick {} · {}", p.round + 1, p.number + 1, owner(&p.source))
        };
        page = page.child(nav.child(note(label, cx)));
        let mut report = panel(cx).child(heading(format!(
            "{}{}",
            self.name(d, p.chosen),
            if p.offered.len() == 1 { " · forced" } else { "" }
        )));
        if p.seat != 0 {
            report = report.child(note("Why this pick", cx)).child(p.reason.clone());
            if let Some(prev) = self.pos.checked_sub(1).and_then(|i| picks.get(i)) {
                report = report.child(note(format!("Before: {}", prev.strategy), cx));
            }
            report = report.child(note("Strategy after this pick", cx)).child(p.strategy.clone());
        }
        page = page.child(report);
        if !d.watched.is_empty() {
            page = page.child(row().child(note("Follow", cx)).children(d.watched.iter().map(|&id| {
                button(cx, ("trace", id), self.name(d, id), false, move |v, _| {
                    v.follow(id);
                    Ok(())
                })
            })));
        }
        page.child(self.grid(d, &p.offered, Some(p.chosen), window, cx))
    }
    pub(super) fn guide(&self, deal: &Deal) -> Vec<String> {
        // The breakdown selected on Pick order or Set analytics is not
        // a draft setting. Every new guide uses the same four tiers.
        ranking::rank(&self.history, Filter::Both)
            .into_iter()
            .filter(|r| deal.cards.get(&r.stem).is_some_and(|c| ranking::revision(c, &deal.keywords) == r.revision))
            .map(|r| r.stem)
            .collect()
    }
    pub(super) fn ranks(&self, cx: &Context<Self>) -> Div {
        let analytics = self.page == Page::Analytics;
        let mut page = stack().gap_3().child(ui::page_heading(
            if analytics { "Set analytics" } else { "Pick order" },
            self.set.name.clone(),
            cx,
        ));
        let filter = shown_filter(self.filter);
        page = page.child(row().children(SOURCES.into_iter().enumerate().map(|(i, (f, label))| {
            button(cx, ("filter", i), label, filter == f, move |v, _| {
                v.filter = f;
                Ok(())
            })
            .test_support()
        })));
        let mut rows = ranking::rank(&self.history, filter);
        if rows.is_empty() && !analytics {
            return page
                .child(note("No picks to compare for this group yet. Picks count as soon as they’re saved.", cx));
        }
        if analytics {
            let mut colors = std::collections::BTreeMap::<String, usize>::new();
            for d in self.history.iter().filter(|d| d.complete() && !d.excluded) {
                for b in (0..d.seats()).filter_map(|s| d.latest(s)) {
                    if !matches!(
                        (&b.source, filter),
                        (Source::Human, Filter::Human | Filter::Both) | (Source::Llm(_), Filter::Llm | Filter::Both)
                    ) {
                        continue;
                    }
                    let key = draft::insights::colors(d, &b.main, 1);
                    *colors.entry(if key.is_empty() { "Colorless".into() } else { key }).or_default() += 1;
                }
            }
            page = page.child(
                panel(cx)
                    .child(heading("Top colors by finished deck"))
                    .child(colors.into_iter().map(|(s, n)| format!("{s}  {n}")).collect::<Vec<_>>().join("   ·   ")),
            );
            page = page.child(self.designer_insights(&rows, cx));
            if rows.is_empty() {
                return page.child(note("Sealed contributes deck colors but has no pick comparisons.", cx));
            }
            rows.sort_by_key(|r| std::cmp::Reverse(r.built - r.played));
            page = page.child(heading("Most often left in the sideboard"));
        } else {
            let text = rows
                .iter()
                .enumerate()
                .map(|(i, r)| format!("{}\t{}\t{}\t{}", i + 1, r.name, rank_score(r, filter, 1), r.revision))
                .collect::<Vec<_>>()
                .join("\n");
            page = page.child(
                row()
                    .child(button(cx, "copy-rank", "Copy pick order", false, move |v, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        v.notice = "Ranking copied.".into();
                        Ok(())
                    }))
                    .child(note("New Booster drafts use the combined order by default.", cx)),
            );
            page = page.child(note(
                if filter == Filter::Both {
                    "Completed human drafts come first. Ties go to unfinished human drafts, then completed LLM drafts, then unfinished LLM drafts."
                } else {
                    "This view combines finished and unfinished picks for one group. Early picks count more."
                },
                cx,
            ));
        }
        page = page.child(note(
            "* Small sample. Forced picks and closed or excluded drafts don’t count. Revisions are scored separately.",
            cx,
        ));
        let names = crate::card_names::locale(&self.set);
        for (i, r) in rows.into_iter().enumerate() {
            let figures = rank_figures(&r, filter);
            let stem = r.stem;
            let card = self.legacy.card(&self.history[r.draft_index].deal, &stem);
            let name = format!("{}. {}{}", i + 1, names.full_name(card), if r.provisional { " *" } else { "" });
            page = page.child(
                row()
                    .child(button(cx, ("rank", i), name, false, move |v, cx| {
                        let p = card::card_ids::card_path(&v.root, &stem)
                            .ok_or_else(|| anyhow::anyhow!("Card no longer in this set."))?;
                        cx.emit(DraftEvent::Open(p));
                        Ok(())
                    }))
                    .child(note(figures, cx)),
            );
        }
        page
    }
}
