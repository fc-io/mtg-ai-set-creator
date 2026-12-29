//! Why an event can't start, where it would: the Draft Lobby lists
//! every reason ([`card::draft::why`]) with what to do and a button that
//! goes there, then what can be played meanwhile, and a grayed-out Start
//! that says why beside it as well as on hover. Nothing is changed for the
//! person: another format, other boosters or smaller packs are offered,
//! never picked.
use super::pages::{button, heading, note, panel, row, stack};
use super::*;
use card::draft::supply::ALL_RUNS;
use card::draft::why::{self, Blocker, Fix, Instead};
use gpui_kit::component::tooltip::Tooltip;

/// Something to do in an editor window, for a button of Play Mode's
/// ([`DraftEvent::Editor`]): Play Mode itself changes nothing in a set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditorTask {
    /// The set's own page: its cards, goals and skeleton.
    SetPage,
    /// A file in a tab: a card, a print run, a booster file; at this line
    /// of its text, from 1.
    Open(PathBuf, Option<usize>),
    /// New Boosters….
    NewBoosters,
    /// The booster file's tab, its print runs sized for so many boosters
    /// (or as many as the file asks for, when that is more).
    SizeRuns(PathBuf, u32),
    /// The set switcher, to open or make a set.
    OpenSet,
    /// Add Magic Set….
    AddMagicSet,
    /// Set Up AI.
    SetUpAi,
}

/// What stands in the way of the event set up, and what doesn't.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Blocked {
    pub reasons: Vec<Blocker>,
    pub instead: Vec<Instead>,
}

/// A fix's button.
pub(super) fn label(fix: &Fix) -> String {
    match fix {
        Fix::SetPage => "Open the Set".into(),
        Fix::Open(file, _) => format!("Open {}", file.name),
        Fix::OpenSettings(..) => "Open the Set's Settings".into(),
        Fix::OpenCard(..) => "Open the Card".into(),
        Fix::NewBoosters => "New Boosters…".into(),
        Fix::SizeRuns(_, n) => format!("Size the Print Runs for {n} Boosters"),
        Fix::OpenSet => "Open a Set…".into(),
    }
}

fn task(fix: &Fix) -> EditorTask {
    match fix {
        Fix::SetPage => EditorTask::SetPage,
        Fix::Open(file, line) => EditorTask::Open(file.path.clone(), *line),
        Fix::OpenCard(path, line) | Fix::OpenSettings(path, line) => EditorTask::Open(path.clone(), *line),
        Fix::NewBoosters => EditorTask::NewBoosters,
        Fix::SizeRuns(file, n) => EditorTask::SizeRuns(file.path.clone(), *n as u32),
        Fix::OpenSet => EditorTask::OpenSet,
    }
}

/// A button for something that can't be done now: grayed out, doing
/// nothing, `why` on hover. Whoever draws it says why beside it too.
pub(crate) fn unavailable(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    why: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let why = why.into();
    ui::small_button(id, label, cx)
        .py_1()
        .px_3()
        .cursor_default()
        .text_color(theme::colors(cx).text_placeholder)
        .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
}

/// Why a file (a draft, a game) couldn't be saved in `folder` of the set
/// at `root`, for the person: what to do, not what the system said, which
/// goes to the log.
pub(crate) fn save_problem(err: &anyhow::Error, root: &Path, folder: &str) -> String {
    use std::io::ErrorKind;
    eprintln!("mtg-ai-set-creator: can't start in {}: {err:#}", root.display()); // slash-ok: the log
    let kind = err.chain().find_map(|e| e.downcast_ref::<std::io::Error>()).map(std::io::Error::kind);
    let odd = root.join(folder).symlink_metadata().is_ok_and(|meta| !meta.is_dir());
    match kind {
        _ if odd => format!(
            "It couldn't be saved: “{folder}” in the set is a link or a file, not a folder. Move it away, then try again."
        ),
        Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => {
            "It couldn't be saved: the disk is full. Free some space, then try again.".into()
        }
        Some(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => {
            "It couldn't be saved: the set's folder is locked or read-only. Make it writable, then try again.".into()
        }
        Some(ErrorKind::NotFound) => {
            "It couldn't be saved: the set's folder isn't there any more. Put it back, or open the set from where it \
             is now."
                .into()
        }
        _ => {
            "It couldn't be saved in the set's folder. Check that the disk is connected and has space, then try again."
                .into()
        }
    }
}

/// Beside a grayed-out Start, under `n` reasons.
pub(crate) fn cant_start(n: usize) -> String {
    match n {
        1 => "Can't start yet: see the reason above.".to_owned(),
        n => format!("Can't start yet: see the {n} reasons above."),
    }
}

/// An event's name in a sentence.
fn called(format: Format) -> &'static str {
    super::lobby::title(format)
}

impl DraftView {
    /// Looks for what stands in the way: after a deal that failed, or with
    /// nothing to deal from.
    pub(super) fn find_blocked(&mut self, seed: Option<u64>) {
        let source = self.selected.as_ref().map(|(name, recipe)| (name.as_str(), *recipe));
        self.blocked = Blocked {
            reasons: why::blockers(&self.root, source, seed, self.size, self.format),
            instead: why::instead(&self.root, source, seed, self.size, self.format),
        };
        // The files were put right between the deal and the look.
        if self.blocked.reasons.is_empty() {
            self.blocked.reasons.push(Blocker::Unknown);
        }
    }

    /// The reasons as the page says them, for the window's tests.
    #[cfg(test)]
    pub(crate) fn why_not(&self) -> Vec<String> {
        self.blocked.reasons.iter().map(Blocker::what).collect()
    }

    /// Starts over from what the set has now when nothing can be dealt
    /// from what is selected and nobody chose it: boosters or print runs
    /// made since, or the one source gone.
    pub(super) fn reselect(&mut self) {
        let automatic = match &self.selected {
            None => true,
            Some(source) => !self.sources.contains(source),
        };
        if self.preview.is_none() && automatic {
            self.selected = self.sources.first().cloned();
        }
    }

    pub(super) fn editor(&self, task: EditorTask, cx: &mut Context<Self>) {
        cx.emit(DraftEvent::Editor(self.limited().map(Path::to_path_buf), task));
    }

    /// Whether a game with quick random decks can be played in the set.
    fn quick_game(&self, cx: &App) -> bool {
        self.game.as_ref().is_some_and(|game| game.read(cx).has_spells())
    }

    /// Every reason, with what to do and its button; reasons put right in
    /// the same place together, their button once.
    pub(super) fn blocked_panel(&self, cx: &Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let title = format!("{} can't start yet", called(self.format));
        let mut el = panel(cx).border_color(colors.border_focused).child(heading(title));
        for (i, answer) in why::answers(&self.blocked.reasons).into_iter().enumerate() {
            el = el.children(answer.what.into_iter().map(|what| div().child(what)));
            let go = task(&answer.fix);
            el = el.child(
                row()
                    .mb_2()
                    .child(
                        button(cx, ("fix", i), label(&answer.fix), i == 0, move |v, cx| {
                            v.editor(go.clone(), cx);
                            Ok(())
                        })
                        .test_support(),
                    )
                    .child(note(answer.todo, cx).flex_1().min_w(pt(260.))),
            );
        }
        el
    }

    /// What can be played now, each a button, or that nothing can.
    pub(super) fn instead_panel(&self, cx: &Context<Self>) -> Div {
        let quick = self.quick_game(cx);
        let el = stack().child(heading("What you can play now"));
        if self.blocked.instead.is_empty() && !quick {
            return el.child(note(NOTHING, cx).id("nothing-to-play").test_support());
        }
        let mut choices = row();
        for (i, other) in self.blocked.instead.iter().enumerate() {
            let chosen = other.clone();
            choices = choices.child(
                button(cx, ("instead", i), self.instead_label(other), false, move |v, _| {
                    (v.format, v.size) = (chosen.format, chosen.size);
                    v.selected = Some(chosen.source.clone());
                    v.prepare(v.new_seed());
                    Ok(())
                })
                .test_support(),
            );
        }
        if quick {
            choices = choices.child(
                button(cx, "instead-quick", "A game with random decks", false, |v, cx| {
                    v.open_games(cx);
                    Ok(())
                })
                .test_support(),
            );
        }
        el.child(choices)
    }

    /// What one alternative's button says: only what differs from the
    /// event asked for.
    pub(super) fn instead_label(&self, other: &Instead) -> String {
        let pile = !other.source.1 && other.format != Format::Arena;
        let smaller = other.size != self.size;
        let packs = if pile && smaller { format!("{}-card packs", other.size) } else { String::new() };
        let mut label = match &other.boosters {
            Some(name) if other.source.0 != ALL_RUNS => format!("{} with {name}", called(other.format)),
            Some(name) => format!("{} from {name}", called(other.format)),
            None => called(other.format).to_owned(),
        };
        if !packs.is_empty() {
            label.push_str(if other.boosters.is_some() { ", in " } else { " with " });
            label.push_str(&packs);
        }
        label
    }

    /// Start, grayed out, with `why` beside it and on hover.
    pub(super) fn blocked_start(&self, why: &str, cx: &Context<Self>) -> Div {
        row()
            .child(unavailable("start-blocked", self.start_label(), why.to_owned(), cx).test_support())
            .child(note(why.to_owned(), cx))
    }

    /// The lobby from the deal down while the event can't start.
    pub(super) fn blocked_page(&self, cx: &Context<Self>) -> Div {
        let why = cant_start(self.blocked.reasons.len());
        stack().gap_3().child(self.blocked_panel(cx)).child(self.instead_panel(cx)).child(self.blocked_start(&why, cx))
    }

    /// With no set to play: which to pick, or how to get one.
    pub(super) fn no_set(&self, cx: &Context<Self>) -> Div {
        let mut el = stack().child(div().child(self.no_set_says()));
        let there = self.play.picker().iter().any(|set| !set.is_missing());
        if !there {
            el = el.child(self.get_a_set(cx));
        }
        el
    }

    pub(super) fn no_set_says(&self) -> &'static str {
        let known = self.play.picker();
        if known.iter().any(|set| !set.is_missing()) {
            "No set is chosen. Pick the one to play above."
        } else if known.is_empty() {
            "Play Mode has no set to play yet. Open one of yours, or add a real Magic set, and it is listed here."
        } else {
            "None of the sets Play Mode knows is where it was. Open one, or add a real Magic set, and it is listed here."
        }
    }

    fn get_a_set(&self, cx: &Context<Self>) -> Div {
        row()
            .child(
                button(cx, "open-a-set", "Open a Set…", true, |v, cx| {
                    v.editor(EditorTask::OpenSet, cx);
                    Ok(())
                })
                .test_support(),
            )
            .child(
                button(cx, "add-magic-set", "Add Magic Set…", false, |v, cx| {
                    v.editor(EditorTask::AddMagicSet, cx);
                    Ok(())
                })
                .test_support(),
            )
    }

    /// Why sets in the picker are grayed out: their folders aren't there.
    pub(super) fn missing_sets(&self, cx: &Context<Self>) -> Option<Div> {
        let names: Vec<String> =
            self.play.picker().iter().filter(|set| set.is_missing()).map(|set| set.label()).collect();
        if names.is_empty() {
            return None;
        }
        let line = format!("Missing: {}. {MISSING}", names.join(", "));
        Some(
            row().child(note(line, cx)).child(
                button(cx, "find-missing-set", "Open a Set…", false, |v, cx| {
                    v.editor(EditorTask::OpenSet, cx);
                    Ok(())
                })
                .test_support(),
            ),
        )
    }
}

/// In place of what can be played, when nothing can.
const NOTHING: &str = "Nothing can be played with this set yet.";

/// What to do about a set whose folder isn't there.
pub(super) const MISSING: &str = "The folder was moved, renamed or deleted, or its disk isn't connected. Connect the \
                                  disk, or open the set from where it is now.";

#[cfg(test)]
#[path = "blocked_tests.rs"]
mod tests;
