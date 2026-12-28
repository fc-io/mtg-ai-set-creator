//! A separate short-lived task, scoped to one Booster setup. No saved draft is created.
use super::{pages::*, *};
use draft::batch::Report;

#[derive(Default)]
pub(super) struct Batch {
    job: Option<Task<()>>,
    count: usize,
    done: usize,
    report: Option<Report>,
    error: Option<String>,
}
impl DraftView {
    fn balance_run(&mut self, count: usize, cx: &mut Context<Self>) -> Result<()> {
        let Some((name, recipe)) = self.selected.clone() else { anyhow::bail!("Select a booster source first.") };
        let Some(first) = self.preview.clone() else { anyhow::bail!("Preview the boosters first.") };
        ensure!(first.format == Format::Booster && [5, 10, 25].contains(&count), "Choose a Booster balance test.");
        let root = self.root.clone();
        let seed = first.seed;
        let size = first.size();
        let runs = first.runs.clone();
        let mut first = Some(first);
        let job = cx.spawn(async move |this, cx| {
            let mut report = Report::default();
            for index in 0..count {
                let root = root.clone();
                let name = name.clone();
                let runs = runs.clone();
                let initial = first.take();
                let result = cx
                    .background_spawn(async move {
                        let deal = match initial {
                            Some(d) => d,
                            None => {
                                draft::supply::deal(&root, &name, recipe, Some(seed.wrapping_add(index as u64)), size)?
                            }
                        };
                        ensure!(runs == deal.runs && size == deal.size(), "Print runs changed. Restart the test.");
                        report.simulate(deal)?;
                        Ok::<_, anyhow::Error>(report)
                    })
                    .await;
                match result {
                    Ok(next) => report = next,
                    Err(e) => {
                        this.update(cx, |v, cx| {
                            eprintln!("mtg-ai-set-creator: the balance test: {e:#}");
                            v.batch.error = Some(
                                "The test stopped: these packs couldn’t be made from the set as it is now. Click \
                                 Reshuffle and run it again."
                                    .into(),
                            );
                            v.batch.job = None;
                            cx.notify();
                        })
                        .ok();
                        return;
                    }
                }
                if this
                    .update(cx, |v, cx| {
                        v.batch.done = index + 1;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            this.update(cx, |v, cx| {
                v.batch.report = Some(report);
                v.batch.job = None;
                cx.notify();
            })
            .ok();
        });
        self.batch = Batch { job: Some(job), count, ..Default::default() };
        Ok(())
    }
    pub(super) fn batch_panel(&self, cx: &Context<Self>) -> Div {
        let mut controls = row().child(heading("Balance test"));
        if self.batch.job.is_some() {
            controls = controls.child(format!("{} / {} tables", self.batch.done, self.batch.count)).child(button(
                cx,
                "cancel-batch",
                "Cancel",
                false,
                |v, _| {
                    v.batch = Batch::default();
                    Ok(())
                },
            ));
        } else {
            for n in [5, 10, 25] {
                controls = controls.child(button(cx, ("batch", n), format!("Run {n} drafts"), false, move |v, cx| {
                    v.balance_run(n, cx)
                }));
            }
        }
        let mut area=panel(cx).child(controls).child(note("Eight Non-LLM bots · consecutive seeds from this preview · no model calls or history. Results clear when you leave setup.",cx));
        if let Some(e) = &self.batch.error {
            area = area.child(e.clone());
        }
        if let Some(report) = &self.batch.report {
            area=area.child(heading(format!("{} tables · {} decks · {} picks",report.tables,report.tables*SEATS,report.cards.values().map(|r|r.copies).sum::<usize>())))
                .child(note(report.decks.iter().map(|(key,n)|format!("{key} {n}")).collect::<Vec<_>>().join("   ·   "),cx))
                .child(note("Sorted by main-deck inclusion. Picks omit forced decisions; inclusion counts all copies. Bot preferences aren’t win rates.",cx));
            let mut rows: Vec<_> = report.cards.iter().collect();
            rows.sort_by(|(_, a), (_, b)| (b.main * a.copies).cmp(&(a.main * b.copies)));
            for (stem, r) in rows {
                let name = self
                    .preview
                    .as_ref()
                    .and_then(|d| d.cards.get(stem))
                    .map(|card| crate::card_names::locale(&self.set).full_name(card))
                    .unwrap_or_else(|| stem.clone());
                area = area.child(row().child(name).child(note(
                    format!(
                        "Main {}/{} · {:.0}%   ·   Picked {}/{} offers",
                        r.main,
                        r.copies,
                        100. * r.main as f64 / r.copies as f64,
                        r.picked,
                        r.offers
                    ),
                    cx,
                )));
            }
        }
        area
    }
}
