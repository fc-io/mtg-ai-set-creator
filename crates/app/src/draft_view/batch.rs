//! Set analytics' Balance test: a batch of Booster drafts by eight Non-LLM
//! bots, to see which cards they play. It lives while the page is open:
//! nothing is saved, and no model is asked.
use super::{pages::*, *};
use draft::batch::Report;
use draft::supply::ALL_RUNS;
use draft::why;
use std::collections::BTreeMap;

/// How many drafts a test may have.
const RUNS: [usize; 3] = [5, 10, 25];

pub(super) struct Batch {
    /// The boosters chosen; `None`: the set's first ([`setup::sources`]).
    source: Option<(String, bool)>,
    /// Cards per pack, from a pile.
    size: usize,
    /// The first draft's seed; `None`: the booster file's own.
    seed: Option<u64>,
    job: Option<Task<()>>,
    count: usize,
    done: usize,
    report: Option<(Report, Dealt)>,
    /// Why the last test stopped.
    problems: Vec<String>,
}

impl Default for Batch {
    fn default() -> Self {
        Self { source: None, size: 15, seed: None, job: None, count: 0, done: 0, report: None, problems: vec![] }
    }
}

/// What a test's packs were dealt from.
#[derive(Clone)]
struct Dealt {
    seed: u64,
    size: usize,
    runs: BTreeMap<String, String>,
    cards: BTreeMap<String, card::Card>,
}

impl Dealt {
    fn of(deal: &Deal) -> Self {
        Self { seed: deal.seed, size: deal.size(), runs: deal.runs.clone(), cards: deal.cards.clone() }
    }
}

/// One more draft for `report`, of the same packs' files as `before`, the
/// next seed on.
fn simulate(
    root: &Path,
    (name, recipe): &(String, bool),
    (seed, size): (Option<u64>, usize),
    index: usize,
    mut report: Report,
    before: Option<Dealt>,
) -> Result<(Report, Dealt), Vec<String>> {
    let seed = before.as_ref().map(|dealt| dealt.seed.wrapping_add(index as u64)).or(seed);
    let stopped = |e: anyhow::Error| {
        eprintln!("mtg-ai-set-creator: the balance test: {e:#}");
        let reasons = why::blockers(root, Some((name, *recipe)), seed, size, Format::Booster);
        match reasons.is_empty() {
            true => vec!["The packs couldn’t be made from the set as it is now. Run the test again.".to_owned()],
            false => reasons.iter().map(why::Blocker::what).collect(),
        }
    };
    let deal = draft::supply::deal(root, name, *recipe, seed, size).map_err(stopped)?;
    let dealt = Dealt::of(&deal);
    if before.as_ref().is_some_and(|before| (&before.runs, before.size) != (&dealt.runs, dealt.size)) {
        return Err(vec!["The boosters or print runs changed during the test. Run it again.".into()]);
    }
    report.simulate(deal).map_err(stopped)?;
    Ok((report, before.unwrap_or(dealt)))
}

impl DraftView {
    fn batch_source(&self) -> Option<(String, bool)> {
        self.batch.source.clone().filter(|s| self.sources.contains(s)).or_else(|| self.sources.first().cloned())
    }

    pub(super) fn balance_run(&mut self, count: usize, cx: &mut Context<Self>) -> Result<()> {
        ensure!(RUNS.contains(&count), "Choose 5, 10 or 25 drafts.");
        let source = self.batch_source().ok_or_else(|| anyhow::anyhow!("The set has no boosters or print runs."))?;
        let (root, seed, size) = (self.root.clone(), self.batch.seed, self.batch.size);
        let job = cx.spawn(async move |this, cx| {
            let (mut report, mut dealt) = (Report::default(), None);
            for index in 0..count {
                let (root, source) = (root.clone(), source.clone());
                let run =
                    cx.background_spawn(async move { simulate(&root, &source, (seed, size), index, report, dealt) });
                let ran = run.await;
                let next = this.update(cx, |v, cx| {
                    cx.notify();
                    match ran {
                        Ok((report, dealt)) => {
                            v.batch.done = index + 1;
                            Some((report, dealt))
                        }
                        Err(problems) => {
                            v.batch.problems = problems;
                            v.batch.job = None;
                            None
                        }
                    }
                });
                let Ok(Some(next)) = next else { return };
                (report, dealt) = (next.0, Some(next.1));
            }
            this.update(cx, |v, cx| {
                v.batch.report = dealt.map(|dealt| (report, dealt));
                v.batch.job = None;
                cx.notify();
            })
            .ok();
        });
        self.fresh_batch(self.batch.source.clone(), size, seed);
        (self.batch.job, self.batch.count) = (Some(job), count);
        Ok(())
    }

    /// A test set up so, not run: any other stops, its report gone.
    fn fresh_batch(&mut self, source: Option<(String, bool)>, size: usize, seed: Option<u64>) {
        self.batch = Batch { source, size, seed, ..Default::default() };
    }

    /// The report shown: its tables, decks and picks.
    #[cfg(test)]
    pub(super) fn batch_report(&self) -> Option<&Report> {
        self.batch.report.as_ref().map(|(report, _)| report)
    }

    #[cfg(test)]
    pub(super) fn batch_running(&self) -> bool {
        self.batch.job.is_some()
    }

    #[cfg(test)]
    pub(super) fn batch_problems(&self) -> &[String] {
        &self.batch.problems
    }

    pub(super) fn batch_panel(&self, cx: &Context<Self>) -> Div {
        let area = panel(cx);
        let Some(source) = self.batch_source() else {
            return area.child(heading("Balance test")).child(note(
                "The set has no boosters or print runs to make packs from yet. The Draft Lobby says what to do.",
                cx,
            ));
        };
        let mut controls = row().child(heading("Balance test"));
        if self.batch.job.is_some() {
            controls = controls.child(format!("{} / {} drafts", self.batch.done, self.batch.count)).child(
                button(cx, "cancel-batch", "Cancel", false, |v, _| {
                    v.fresh_batch(v.batch.source.clone(), v.batch.size, v.batch.seed);
                    Ok(())
                })
                .test_support(),
            );
        } else {
            for n in RUNS {
                let run = button(cx, ("batch", n), format!("Run {n} drafts"), false, move |v, cx| v.balance_run(n, cx));
                controls = controls.child(run.test_support());
            }
            let reshuffle = button(cx, "batch-shuffle", "Reshuffle", false, |v, _| {
                let seed = chrono::Utc::now().timestamp_micros() as u64;
                v.fresh_batch(v.batch.source.clone(), v.batch.size, Some(seed));
                Ok(())
            });
            controls = controls.child(reshuffle.test_support());
            controls = controls.children(self.batch.seed.map(|seed| note(format!("Seed {seed}"), cx)));
        }
        let mut area = area.child(controls).children(self.batch_packs(&source, cx)).child(note(
            "Eight Non-LLM bots draft and build with consecutive seeds. No model calls, and nothing is saved or \
             counted. The results clear when you leave this page.",
            cx,
        ));
        if !self.batch.problems.is_empty() {
            let error = theme::colors(cx).error;
            area = area.child(div().text_color(error).child("The test stopped:"));
            area = area.children(self.batch.problems.iter().map(|why| div().text_color(error).child(why.clone())));
        }
        area.children(self.batch.report.as_ref().map(|(report, dealt)| self.batch_results(report, dealt, cx)))
    }

    /// What the packs are made from, where there is a choice.
    fn batch_packs(&self, source: &(String, bool), cx: &Context<Self>) -> Vec<Div> {
        let mut choices = vec![];
        if self.sources.len() > 1 {
            choices.push(row().child(note("Boosters", cx)).children(self.sources.iter().enumerate().map(|(i, s)| {
                let label = if s.0 == ALL_RUNS { "All print runs".to_owned() } else { s.0.clone() };
                // The file itself, not its place in a list that may change.
                let to = s.clone();
                button(cx, ("batch-source", i), label, s == source, move |v, _| {
                    v.fresh_batch(Some(to.clone()), v.batch.size, v.batch.seed);
                    Ok(())
                })
                .test_support()
            })));
        }
        if !source.1 {
            choices.push(row().child(note("Cards per pack", cx)).children(why::PACK_SIZES.map(|size| {
                button(cx, ("batch-size", size), size.to_string(), self.batch.size == size, move |v, _| {
                    v.fresh_batch(v.batch.source.clone(), size, v.batch.seed);
                    Ok(())
                })
                .test_support()
            })));
        }
        choices
    }

    fn batch_results(&self, report: &Report, dealt: &Dealt, cx: &Context<Self>) -> Div {
        let picks: usize = report.cards.values().map(|r| r.copies).sum();
        let title = format!("{} drafts · {} decks · {picks} picks", report.tables, report.tables * SEATS);
        let colors: Vec<_> = report.decks.iter().map(|(key, n)| format!("{key} {n}")).collect();
        let mut rows: Vec<_> = report.cards.iter().collect();
        rows.sort_by(|(_, a), (_, b)| (b.main * a.copies).cmp(&(a.main * b.copies)));
        let names = crate::card_names::locale(&self.set);
        stack()
            .child(row().child(heading(title)).child(note(format!("Seeds from {}", dealt.seed), cx)))
            .child(note(colors.join("   ·   "), cx))
            .child(note(
                "Sorted by main-deck inclusion. Picks omit forced decisions; inclusion counts all copies. Bot \
                 preferences aren’t win rates.",
                cx,
            ))
            .children(rows.into_iter().enumerate().map(|(i, (stem, r))| {
                let name = dealt.cards.get(stem).map_or_else(|| stem.clone(), |card| names.full_name(card));
                row().child(self.card_link(("batch-card", i), name, stem, cx)).child(note(
                    format!(
                        "Main {}/{} · {:.0}%   ·   Picked {}/{} offers",
                        r.main,
                        r.copies,
                        100. * r.main as f64 / r.copies as f64,
                        r.picked,
                        r.offers
                    ),
                    cx,
                ))
            }))
    }
}
