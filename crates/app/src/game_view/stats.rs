//! The Games area's Statistics page: [`card::game::insights::report`]
//! over the games of the folder shown. Results (finished and not, on the
//! play and on the draw, by colors, by kind of player, a person's never
//! added to a bot's), each card's play (a click opens it in the editor)
//! and the friction (a click shows that moment in Replay). Games with the
//! Non-LLM bot are a view of their own, never mixed in: it casts no
//! instants or sorceries and never carries out card text.
use super::{pages::*, *};
use card::game::insights::{self, Group, Moment, Rate, Report, Split};
use gpui_kit::prelude::FluentBuilder as _;

/// Moments listed under each friction row.
const MOMENTS: usize = 4;

/// "7–3 (70%)", with a mark when the sample is small.
pub(crate) fn rate(r: Rate) -> String {
    match r.rate() {
        None => "—".into(),
        Some(p) => {
            let mark = if r.provisional() { " *" } else { "" };
            format!("{}–{} ({:.0}%){mark}", r.wins, r.games - r.wins, p * 100.)
        }
    }
}

pub(crate) fn control_label(control: &Control) -> String {
    match control {
        Control::Human => "Person".into(),
        Control::Llm(model) => format!("LLM bot ({model})"),
        Control::Local => "Non-LLM bot".into(),
    }
}

fn pick<T: Clone>(split: &Split<T>, local: bool) -> T {
    if local { split.with_local.clone() } else { split.without_local.clone() }
}

fn cell(text: impl Into<SharedString>, width: f32) -> Div {
    div().w(pt(width)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text.into())
}

impl GameView {
    /// Show the Statistics page for the folder's games.
    pub(crate) fn show_stats(&mut self) {
        self.stop();
        self.refresh();
        self.report = Some(std::rc::Rc::new(insights::report(&self.games)));
        self.page = Page::Stats;
    }

    /// A friction moment in Replay.
    pub(crate) fn show_moment(&mut self, game: usize, index: usize, cx: &mut Context<Self>) -> Result<()> {
        let id = self.games.get(game).map(|g| g.id.clone()).context("That game is gone.")?;
        let game = store::read(&self.root, &id)?;
        self.open(game, cx)?;
        self.show_replay(Some(index + 1));
        Ok(())
    }

    /// The numbers a page shows for one side of the split.
    fn results(&self, report: &Report, local: bool, cx: &Context<Self>) -> Div {
        let s = &report.summary;
        let mut el = panel(cx).child(heading("Results"));
        let finished = pick(&s.finished, local);
        let unfinished = pick(&s.unfinished, local);
        let closed = match pick(&s.closed, local) {
            0 => String::new(),
            n => format!(" · {n} closed without a result"),
        };
        el = el.child(div().child(format!("{finished} finished · {unfinished} unfinished{closed}")));
        let play = pick(&s.on_the_play, local);
        let draw = Rate { wins: play.games - play.wins, games: play.games };
        el = el.child(div().child(format!("On the play {}   ·   On the draw {}", rate(play), rate(draw))));
        let length = pick(&s.length, local);
        if let (Some(avg), Some(median)) = (length.average, length.median) {
            let mark = if length.provisional() { " *" } else { "" };
            el = el.child(div().child(format!("Length: {avg:.1} turns on average, median {median:.1}{mark}")));
        }
        let colors: Vec<String> = s
            .colors
            .iter()
            .map(|r| (r, pick(&r.win, local)))
            .filter(|(_, w)| w.games > 0)
            .map(|(r, w)| format!("{} {}", if r.colors.is_empty() { "Colorless" } else { &r.colors }, rate(w)))
            .collect();
        if !colors.is_empty() {
            el = el.child(note("By deck colors", cx)).child(div().child(colors.join("   ·   ")));
        }
        let controls: Vec<String> = s
            .controls
            .iter()
            .filter(|r| (r.control == Control::Local || r.against == Control::Local) == local)
            .map(|r| format!("{} vs {}: {}", control_label(&r.control), control_label(&r.against), rate(r.record)))
            .collect();
        if !controls.is_empty() {
            el = el.child(note("By kind of player", cx));
            for line in controls {
                el = el.child(div().child(line));
            }
        }
        el
    }

    fn cards_table(&self, report: &Report, local: bool, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        let widths = [200., 50., 56., 56., 50., 90., 120.];
        let header = ["Card", "Decks", "Drawn", "Played", "Stuck", "First played", "Win rate"];
        let mut head = row().flex_nowrap().gap_1().text_color(c.text_muted).text_size(theme::TEXT_UI_SM_SIZE);
        for (label, w) in header.into_iter().zip(widths) {
            head = head.child(cell(label, w));
        }
        let mut table = panel(cx)
            .child(heading("Cards"))
            .child(note(
                "Win rate counts the decks holding the card; * marks a small sample. Click a card to edit it.",
                cx,
            ))
            .child(head);
        let mut shown = 0;
        for (i, card) in report.cards.iter().enumerate() {
            let p = pick(&card.play, local);
            if p.games == 0 {
                continue;
            }
            shown += 1;
            let first = match p.first_played {
                None => "—".to_owned(),
                Some(t) if t.fract() == 0. => format!("turn {t:.0}"),
                Some(t) => format!("turn {t:.1}"),
            };
            let values = [
                card.name.clone(),
                p.decks.to_string(),
                p.drawn.to_string(),
                p.played.to_string(),
                p.stuck.to_string(),
                first,
                rate(p.win),
            ];
            let mut line = row()
                .id(("stats-card", i))
                .flex_nowrap()
                .gap_1()
                .rounded(pt(3.))
                .hover(|el| el.bg(c.ghost_element_hover))
                .when(p.provisional(), |el| el.text_color(c.text_muted));
            for (value, w) in values.into_iter().zip(widths) {
                line = line.child(cell(value, w));
            }
            let stem = card.stem.clone();
            if super::menus::editable(&stem) {
                line = line.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                    v.run(cx, |v, cx| {
                        let path = card::card_ids::card_path(&v.root, &stem)
                            .ok_or_else(|| anyhow!("That card is no longer in this set."))?;
                        cx.emit(GameEvent::Open(path));
                        Ok(())
                    });
                }));
            }
            table = table.child(line);
        }
        if shown == 0 {
            table = table.child(note("No cards played in these games yet.", cx));
        }
        table
    }

    fn moment(&self, m: &Moment, key: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let when = self.games.get(m.game).map_or_else(String::new, |g| stamp(&g.id));
        let (game, index) = (m.game, m.index);
        div()
            .id(("moment", key))
            .pl_3()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(c.text_muted)
            .cursor_pointer()
            .hover(|el| el.text_color(c.text_accent))
            .child(format!("{when} · #{} · {}", m.index + 1, m.text))
            .on_click(cx.listener(move |v, _, _, cx| v.run(cx, |v, cx| v.show_moment(game, index, cx))))
    }

    fn friction(&self, report: &Report, local: bool, cx: &Context<Self>) -> Div {
        let f = &report.friction;
        let mut el = panel(cx)
            .child(heading("Friction"))
            .child(note("Where play got stuck: taken-back actions, a judge’s “not legal” and rules hints. Click a moment to see it in Replay.", cx));
        let mut key = 0;
        let mut section = |el: Div, title: &str, groups: &[Group], cx: &Context<Self>| -> Div {
            let groups: Vec<(&Group, Vec<&Moment>)> = groups
                .iter()
                .map(|g| (g, g.moments.iter().filter(|m| m.local == local).collect::<Vec<_>>()))
                .filter(|(_, ms)| !ms.is_empty())
                .collect();
            if groups.is_empty() {
                return el;
            }
            let mut el = el.child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_owned()));
            for (g, moments) in groups {
                let what = match (g.name.is_empty(), g.code.is_empty()) {
                    (false, false) => format!("{} · {}", g.name, g.code),
                    (false, true) => g.name.clone(),
                    (true, false) => g.code.clone(),
                    (true, true) => "Other".into(),
                };
                el = el.child(div().child(format!("{what} · {}", moments.len())));
                for m in moments.into_iter().take(MOMENTS) {
                    key += 1;
                    el = el.child(self.moment(m, key, cx));
                }
            }
            el
        };
        let takebacks = f.takebacks.iter().filter(|m| m.local == local).count();
        el = el.child(div().child(format!("{takebacks} takebacks")));
        el = section(el, "Taken back, by action", &f.undone_actions, cx);
        el = section(el, "Not legal, by card", &f.illegal, cx);
        el = section(el, "Rules hints, by kind and card", &f.hints, cx);
        el
    }

    pub(super) fn stats_page(&self, cx: &Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let mut page = stack().gap_3().p_4().child(
            row()
                .child(button(cx, "stats-back", "← Games", false, |v, _| {
                    v.show_home();
                    Ok(())
                }))
                .child(crate::ui::page_heading("Statistics", self.set.name.clone(), cx)),
        );
        let Some(report) = self.report.clone() else {
            return div().id("game-stats").child(page);
        };
        let local = self.stats_local;
        let finished = pick(&report.summary.finished, local);
        page = page.child(
            row()
                .child(button(cx, "stats-people", "People and LLM bots", !local, |v, _| {
                    v.stats_local = false;
                    Ok(())
                }))
                .child(button(cx, "stats-local", "Games with the Non-LLM bot", local, |v, _| {
                    v.stats_local = true;
                    Ok(())
                })),
        );
        if local {
            page = page.child(note(
                "Games against the Non-LLM bot say little about balance: it casts no instants or sorceries and never carries out card text. They are counted apart from the rest.",
                cx,
            ));
        }
        if finished < insights::MIN_GAMES {
            page = page.child(div().text_color(colors.text_accent).child(format!(
                "{finished} finished {} here: too few to mean much yet. Rates marked * are provisional; a card's counts are provisional under {} decks.",
                if finished == 1 { "game" } else { "games" },
                insights::MIN_DECKS
            )));
        }
        if !report.skipped.is_empty() {
            page = page.child(note(format!("{} games couldn’t be read and are left out.", report.skipped.len()), cx));
        }
        page = page
            .child(self.results(&report, local, cx))
            .child(self.cards_table(&report, local, cx))
            .child(self.friction(&report, local, cx));
        div().id("game-stats").size_full().overflow_y_scroll().child(page.child(div().h(pt(24.))))
    }
}
