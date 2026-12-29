use super::{pages::*, *};
use draft::{insights, ranking::Row};

fn rate(r: &Row) -> String {
    format!("{:.0}%{} · {}/{} picks", r.score * 100., if r.provisional { "*" } else { "" }, r.picked, r.offered)
}
impl DraftView {
    pub(super) fn designer_insights(&self, rows: &[Row], cx: &Context<Self>) -> Div {
        let human = self.ranked(Filter::Human);
        let llm = self.ranked(Filter::Llm);
        let comparisons = insights::compare(&human, &llm, rows);
        // A panel's `i`th card, which opens it.
        let name = |panel: &'static str, i: usize, r: &Row| self.card_link((panel, i), self.row_name(r), &r.stem, cx);
        let mut flags=panel(cx).child(heading("Balance watch")).child(note("At least 20 offers and 5 copies with builds. High or low pick scores and inclusion together suggest a closer look, not a win rate.",cx));
        let mut any = false;
        for (i, r) in rows.iter().enumerate() {
            if let Some(label) = insights::balance_flag(r) {
                flags = flags.child(row().child(name("watch-card", i, r)).child(label).child(note(
                    format!("{} · main {}/{} · rev {}", rate(r), r.played, r.built, &r.revision[..6]),
                    cx,
                )));
                any = true;
            }
        }
        if !any {
            flags = flags.child(note("No cards meet the evidence thresholds for this group yet.", cx));
        }
        let mut groups = panel(cx).child(heading("Human vs. LLM · same revision")).child(note(
            "Largest pick-score gaps across both groups, regardless of filter. * Small sample. Non-LLM bots excluded.",
            cx,
        ));
        if comparisons.preferences.is_empty() {
            groups = groups.child(note("No matching human and LLM choices yet.", cx));
        }
        for (i, (human, llm)) in comparisons.preferences.iter().take(12).enumerate() {
            groups =
                groups.child(row().child(name("gap-card", i, human)).child(note(
                    format!("{} · Human {}   /   LLM {}", &human.revision[..6], rate(human), rate(llm)),
                    cx,
                )));
        }
        let mut revisions=panel(cx).child(heading("Revision changes")).child(note("Pick score by revision · older → more recently drafted. Different packs or players can also change the score.",cx));
        if comparisons.revisions.is_empty() {
            revisions = revisions.child(note("Draft multiple versions of a card to compare them here.", cx));
        }
        for (i, (old, new)) in comparisons.revisions.iter().take(12).enumerate() {
            revisions = revisions.child(row().child(name("revised-card", i, new)).child(note(
                format!(
                    "{}: {}  →  {}: {}   ·   {:+.0} points",
                    &old.revision[..6],
                    rate(old),
                    &new.revision[..6],
                    rate(new),
                    (new.score - old.score) * 100.
                ),
                cx,
            )));
        }
        stack().child(flags).child(groups).child(revisions)
    }
    pub(super) fn highlights(&self, d: &Draft, b: &Build, cx: &Context<Self>) -> Div {
        let mut pane = stack().child(heading(format!("Deck colors · {}", insights::archetype(d, &b.main))));
        if d.deal.format == Format::Sealed {
            return pane;
        }
        let picks: Vec<_> = d.picks.iter().filter(|p| p.seat == b.seat).collect();
        let mut events = insights::review(d, b);
        if events.is_empty()
            && let Some(p) = picks.first()
        {
            events.push(insights::Highlight { pos: 0, card: p.chosen, label: "Opening pick".into() });
        }
        pane=pane.child(note("Open a decision in Replay. Color shifts estimate the last six choices. Possible signals are late passes from different packs that made other decks.",cx));
        for (i, h) in events.into_iter().enumerate() {
            let p = picks[h.pos];
            let seat = b.seat;
            let label = if d.deal.format == Format::Arena {
                format!("Pick {}", h.pos + 1)
            } else {
                format!("P{}P{}", p.round + 1, p.number + 1)
            };
            pane = pane.child(
                row()
                    .child(button(cx, ("decision", i), label, false, move |v, _| {
                        let version = v.version;
                        v.show_part(Part::Replay);
                        v.seat = seat;
                        v.pos = h.pos;
                        v.focus = Some(h.card);
                        v.version = version;
                        Ok(())
                    }))
                    .child(note(format!("{} · {}", h.label, self.name(d, h.card)), cx)),
            );
        }
        pane
    }
}
