//! Progress for the Magic sets of this collection, not the global download
//! queue. A set is ready once the grid has loaded it, even if art is pending.
use super::*;
use crate::magic_set::jobs::{Jobs, State};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Importing,
    Paused,
    WaitingForData,
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Imports {
    ready: usize,
    total: usize,
    phase: Phase,
}

impl Imports {
    pub(super) fn of(data: &CollectionData, jobs: &Jobs) -> Option<Self> {
        let format = &data.collection.as_ref()?.format;
        let mut ready = 0;
        let mut total = 0;
        let mut phase = Phase::Missing;
        for code in &format.sets {
            let Some(id) = format.magic_set(code) else { continue };
            total += 1;
            // `looks` is built from the resolved roots of this very pool,
            // including local aliases. Never stat folders while drawing.
            if data.looks.contains_key(code) {
                ready += 1;
                continue;
            }
            if phase == Phase::Importing {
                continue;
            }
            let Some(job) = jobs.list.iter().find(|job| job.info.code.eq_ignore_ascii_case(id)) else { continue };
            match job.state {
                State::Waiting | State::Running => phase = Phase::Importing,
                State::AwaitingData(_) => phase = Phase::WaitingForData,
                State::Stopped | State::Failed(_) if phase == Phase::Missing => phase = Phase::Paused,
                _ => {}
            }
        }
        (ready < total && data.loaded).then_some(Self { ready, total, phase })
    }

    pub(super) fn empty_message(&self) -> &'static str {
        match self.phase {
            Phase::Importing => "Cards will appear here as each set is ready.",
            Phase::WaitingForData => "Open File → Add Magic Set… and choose Retry to continue.",
            Phase::Paused | Phase::Missing => "Open format.toml → Preview to download the missing sets.",
        }
    }

    pub(super) fn render(&self, name: &str, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let (label, id) = match self.phase {
            Phase::Importing => (format!("Importing {name}…"), "format-import-active"),
            Phase::WaitingForData => ("Import paused · Retry in Add Magic Set…".into(), "format-import-paused"),
            Phase::Paused => ("Import paused · Resume in format.toml".into(), "format-import-paused"),
            Phase::Missing => ("Sets not downloaded".into(), "format-import-missing"),
        };
        let (ready, total) = (self.ready, self.total);
        let count = format!("{ready} of {} ready", crate::ui::count(total, "set", "sets"));
        let row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .debug_selector(move || id.into())
            .child(div().text_color(colors.text_accent).font_weight(FontWeight::MEDIUM).child(label))
            .child(
                div()
                    .text_color(colors.text_muted)
                    .debug_selector(move || format!("format-import-{ready}-of-{total}"))
                    .child(count),
            );
        if self.phase != Phase::Importing {
            return row;
        }
        let bar = if ready == 0 {
            crate::art_progress::indeterminate("format-import-loading", &colors)
        } else {
            crate::art_progress::bar(ready as f32 / total as f32, &colors)
        };
        row.child(bar.debug_selector(|| "format-import-bar".into()))
    }
}
