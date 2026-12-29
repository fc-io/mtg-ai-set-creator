//! Explanations use the frozen sampling snapshot, not today's set history.
use super::{pages::*, *};

impl DraftView {
    /// Whose history weights the offers, and how much.
    pub(super) fn arena_history(&self, cx: &Context<Self>) -> Div {
        let mut sampling = row().child(super::lobby::label("History"));
        for (i, (f, label)) in [(Filter::Human, "Human"), (Filter::Llm, "LLM")].into_iter().enumerate() {
            sampling = sampling.child(
                button(cx, ("sampling", i), label, self.sampling == f, move |v, _| {
                    v.sampling = f;
                    v.prepare(v.preview.as_ref().map(|d| d.seed));
                    Ok(())
                })
                .test_support(),
            );
        }
        stack().child(sampling).child(self.arena_strengths(cx)).child(note(
            "At 100%, top Booster and Arena picks and frequent Sealed inclusions get the full history bonus. \
             With little history, offers stay close to random. Non-LLM bots’ picks never weigh in.",
            cx,
        ))
    }
    fn arena_strengths(&self, cx: &Context<Self>) -> Div {
        let mut options = row().child(super::lobby::label("Strength"));
        for n in [0u8, 25, 50, 75, 100] {
            let label = if n == 0 { "Uniform".into() } else { format!("{n}%") };
            options =
                options.child(button(cx, ("strength", n as usize), label, n == self.arena_strength, move |v, _| {
                    v.arena_strength = n;
                    v.prepare(v.preview.as_ref().map(|d| d.seed));
                    Ok(())
                }));
        }
        options.child(self.explain_button(cx))
    }
    pub(super) fn explain_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        button(
            cx,
            "explain-offers",
            if self.explain_offers { "Hide offer details" } else { "Why these offers?" },
            self.explain_offers,
            |v, _| {
                v.explain_offers = !v.explain_offers;
                Ok(())
            },
        )
    }
    pub(super) fn offer_details(&self, d: &Draft, id: Id, cx: &App) -> Div {
        let Some(s) = &d.deal.arena_sampling else {
            return note("Original offer · no sampling details in this save.", cx);
        };
        let Some(o) = s.evidence.get(&d.deal.copies[id]) else {
            return note("1.00× · No matching history. Standard weight.", cx);
        };
        let source = match d.deal.arena_filter {
            Some(Filter::Human) => "Human",
            Some(Filter::Llm) => "LLM",
            Some(Filter::Local) => super::setup::NON_LLM_BOTS,
            // Older Arena deals sampled "Human + LLM": the same offers as Human.
            _ => "Human",
        };
        let why = match o.tickets.cmp(&1000) {
            _ if s.strength == 0 => "uniform draw",
            std::cmp::Ordering::Greater => "favored by history",
            std::cmp::Ordering::Less => "less favored by history",
            _ => "neutral weight",
        };
        let c = &o.counts;
        let mut info = stack()
            .gap_1()
            .child(format!("{:.3}× · {why}", o.tickets as f64 / 1000.))
            .child(note(format!("{source} · {}% strength", s.strength), cx));
        for (label, n, total) in [
            ("Picked", c.picked, c.offered),
            ("Draft main", c.played, c.built),
            ("Sealed main", c.sealed_played, c.sealed_available),
        ] {
            if total > 0 {
                info = info.child(note(format!("{label} {n}/{total} · {:.0}%", 100. * n as f64 / total as f64), cx));
            }
        }
        if o.samples < 5 {
            info = info.child(note("Small sample · close to random", cx));
        }
        info
    }
}
