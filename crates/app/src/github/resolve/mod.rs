//! The "Resolve changes" page: a tab listing each file both you and a
//! collaborator changed (`sync::conflict::MergeState`), said in words
//! ("Serra Angel: you changed the rules text, Anna changed the flavor text
//! and the rules text"). A card's fields that only one side changed are
//! already merged; each field both changed shows mine beside theirs, to
//! keep one, or the whole file to keep mine, keep theirs or let the AI
//! merge (a preview to accept, edit or reject; only with an AI connected,
//! [`ResolveView::ai_on`], and for every such file at once with Merge All,
//! [`merge_all`]). Images keep mine, theirs
//! or both (theirs as the next art version); a file deleted on one side is
//! restored or deleted. Every choice is saved at once; **Finish and Sync**
//! commits the choices once all are settled, **Resolve later** leaves the
//! files as they are (yours here, theirs on GitHub; everything else keeps
//! syncing, `sync::engine`), **Force Sync…** settles them all with one
//! side's version as a last resort (`sync::force`, confirmed by the
//! workspace). [`render`] draws it.

mod merge_all;
mod render;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;
use sync::conflict::{self, Kind, MergeState, Resolution};
use sync::engine::{field_merge, text_of};
use sync::git::Repo;
use sync::merge::{FieldMerge, Side};

use super::ai_merge::MergeInput;
use merge_all::MergeAll;

/// Merges one file: [`super::ai_merge::merge`] (a test's fake in tests).
type Merger = Arc<dyn Fn(MergeInput) -> BoxFuture<'static, anyhow::Result<String>> + Send + Sync>;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/resolve";

pub enum ResolveEvent {
    /// Every file is settled: make the merge and sync.
    Finish,
    /// Close the page; the set stays as it is.
    Later,
    /// Force Sync… (the workspace confirms it first).
    ForceSync,
}

/// The AI's merge of one file.
enum Ai {
    Idle,
    Running(#[allow(dead_code)] Task<()>),
    /// Its merge, editable before accepting.
    Preview(Entity<TextareaState>),
    Failed(String),
}

/// One file to settle, as the page shows it.
struct FileView {
    path: String,
    description: String,
    kind: Kind,
    who: String,
    base: Option<String>,
    mine: Option<String>,
    theirs: Option<String>,
    merge: Option<FieldMerge>,
    /// Images written out to show: mine and theirs.
    images: (Option<PathBuf>, Option<PathBuf>),
    ai: Ai,
}

/// What the page says once when choices made earlier were set aside.
pub(crate) const RESET_NOTICE: &str = "Choices made earlier for these files were set aside and need making again: the \
     app couldn't tell it made them (the set was moved or renamed, the record of them couldn't be kept, or another \
     version of the app made them). A merged text among them is offered again on its file.";

pub struct ResolveView {
    root: PathBuf,
    path: PathBuf,
    repo: Repo,
    state: Option<MergeState>,
    files: Vec<FileView>,
    /// Finish and Sync is under way.
    finishing: bool,
    error: Option<String>,
    /// Said once on the page: choices made earlier were set aside
    /// (`MergeState::choices_reset`, cleared in the saved state once said).
    notice: Option<String>,
    scroll: ScrollHandle,
    /// The values, selectable.
    text: crate::selectable::Pane,
    /// Merge All under way.
    merge_all: Option<MergeAll>,
    merger: Merger,
}

impl EventEmitter<ResolveEvent> for ResolveView {}

impl ResolveView {
    /// The set or collection it settles.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    fn kind(&self) -> sync::kind::Kind {
        sync::kind::Kind::of(&self.root).unwrap_or_default()
    }

    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            path: root.join(TAB_FILE),
            repo: Repo::new(&root),
            root,
            state: None,
            files: Vec::new(),
            finishing: false,
            error: None,
            notice: None,
            scroll: ScrollHandle::new(),
            text: crate::selectable::Pane::new(cx),
            merge_all: None,
            merger: Arc::new(|input| Box::pin(super::ai_merge::merge(input))),
        };
        view.load(cx);
        view
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Reads the merge state again (after a sync, or Finish).
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.merge_all = None;
        self.state = MergeState::load(&self.root);
        let state = self.state.clone().unwrap_or_default();
        // Said once: the flag is saved until here (a sync may have read and
        // saved the state first), and cleared in the saved state now.
        if state.choices_reset
            && let Some(saved) = self.state.as_mut()
        {
            self.notice = Some(RESET_NOTICE.to_string());
            saved.choices_reset = false;
            if let Err(err) = saved.save(&self.root) {
                self.error = Some(format!("Couldn't save the choices: {err:#}"));
            }
        }
        let preview_dir = self.root.join(".mtg/sync/preview");
        self.files = state
            .files
            .iter()
            .map(|file| {
                let text = |oid: &Option<String>| text_of(&self.repo, oid.as_ref());
                let (base, mine, theirs) = match file.kind {
                    Kind::Binary => (None, None, None),
                    _ => (text(&file.base), text(&file.mine), text(&file.theirs)),
                };
                // Names and paths from the state file, shown cleaned: it is
                // in the set's folder, which a ZIP of one can bring.
                let who = if file.who.is_empty() { state.their_name.clone() } else { file.who.clone() };
                let who = sync::app_dir::clean(&who, sync::app_dir::NOTED_CHARS);
                let description = state.describe_file(file, base.as_deref(), mine.as_deref(), theirs.as_deref(), &who);
                let description = sync::app_dir::clean(&description, 4 * sync::app_dir::NOTED_CHARS);
                let merge = (file.kind == Kind::Fields).then(|| field_merge(&self.repo, file)).flatten();
                let image = |oid: &Option<String>| -> Option<PathBuf> {
                    let oid = oid.as_ref()?;
                    let ext = std::path::Path::new(&file.path).extension()?.to_string_lossy().into_owned();
                    let out = preview_dir.join(format!("{oid}.{ext}"));
                    if !out.is_file() {
                        std::fs::create_dir_all(&preview_dir).ok()?;
                        std::fs::write(&out, self.repo.blob(oid).ok()?).ok()?;
                    }
                    Some(out)
                };
                let images = if file.kind == Kind::Binary && file.is_image() {
                    (image(&file.mine), image(&file.theirs))
                } else {
                    (None, None)
                };
                FileView {
                    path: file.path.clone(),
                    description,
                    kind: file.kind,
                    who,
                    base,
                    mine,
                    theirs,
                    merge,
                    images,
                    ai: Ai::Idle,
                }
            })
            .collect();
        cx.notify();
    }

    fn file_state(&self, ix: usize) -> Option<&conflict::FileConflict> {
        self.state.as_ref()?.files.get(ix)
    }

    fn is_resolved(&self, ix: usize) -> bool {
        let merge = self.files.get(ix).and_then(|file| file.merge.as_ref());
        self.file_state(ix).is_some_and(|file| file.is_resolved(merge))
    }

    fn settled(&self) -> usize {
        (0..self.files.len()).filter(|ix| self.is_resolved(*ix)).count()
    }

    /// Changes file `ix`'s state and saves it.
    fn update_file(&mut self, ix: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut conflict::FileConflict)) {
        let Some(state) = self.state.as_mut() else { return };
        let Some(file) = state.files.get_mut(ix) else { return };
        change(file);
        if let Err(err) = state.save(&self.root) {
            self.error = Some(format!("Couldn't save the choice: {err:#}"));
        }
        cx.notify();
    }

    fn choose_field(&mut self, ix: usize, field: String, side: Side, cx: &mut Context<Self>) {
        self.update_file(ix, cx, |file| {
            file.fields.insert(field, side);
        });
    }

    fn choose(&mut self, ix: usize, resolution: Resolution, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get_mut(ix) {
            file.ai = Ai::Idle;
        }
        self.update_file(ix, cx, |file| file.resolution = Some(resolution));
        self.ai_done(ix, window, cx);
    }

    /// Whether to offer the AI merge: an AI is connected (as the welcome
    /// and the agent panel say, [`crate::setup::ai_status`]), not the stub.
    fn ai_on(cx: &App) -> bool {
        crate::setup::ai_status(cx).is_some()
    }

    /// Whether the AI can merge file `ix`: a TOML file's two texts.
    fn ai_mergeable(&self, ix: usize) -> bool {
        self.files.get(ix).is_some_and(|file| {
            matches!(file.kind, Kind::Fields | Kind::Text)
                && file.path.to_lowercase().ends_with(".toml")
                && file.mine.is_some()
                && file.theirs.is_some()
        })
    }

    /// What Merge All asks about: the files the AI can merge, not settled,
    /// with no merge running or waiting for review.
    fn merge_all_queue(&self) -> Vec<usize> {
        (0..self.files.len())
            .filter(|ix| self.ai_mergeable(*ix) && !self.is_resolved(*ix))
            .filter(|ix| matches!(self.files[*ix].ai, Ai::Idle | Ai::Failed(_)))
            .collect()
    }

    /// Merge All is offered: an AI is connected and two files or more
    /// are for it.
    fn shows_merge_all(&self, cx: &App) -> bool {
        Self::ai_on(cx) && (0..self.files.len()).filter(|ix| self.ai_mergeable(*ix)).count() >= 2
    }

    fn merge_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.merge_all.is_some() {
            return;
        }
        self.merge_all = Some(MergeAll::new(self.merge_all_queue()));
        self.pump(window, cx);
    }

    /// Starts Merge All's next files, up to its limit; ends it when done.
    fn pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(ix) = self.merge_all.as_mut().and_then(MergeAll::next) {
            let still = !self.is_resolved(ix) && matches!(self.files[ix].ai, Ai::Idle | Ai::Failed(_));
            if still {
                self.ask_ai(ix, window, cx);
            } else if let Some(all) = self.merge_all.as_mut() {
                all.finished(ix);
            }
        }
        if self.merge_all.as_ref().is_some_and(MergeAll::is_done) {
            self.merge_all = None;
        }
        cx.notify();
    }

    /// File `ix`'s merge ended (answered, failed or stopped): Merge All
    /// goes on.
    fn ai_done(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(all) = self.merge_all.as_mut() else { return };
        all.finished(ix);
        self.pump(window, cx);
    }

    /// Stops Merge All: the merges running are dropped (their files go
    /// back to their choices), the answers already in stay for review.
    fn cancel_merge_all(&mut self, cx: &mut Context<Self>) {
        let Some(all) = self.merge_all.take() else { return };
        for ix in all.running() {
            if let Some(file) = self.files.get_mut(ix)
                && matches!(file.ai, Ai::Running(_))
            {
                file.ai = Ai::Idle;
            }
        }
        cx.notify();
    }

    /// Undoes file `ix`'s choices.
    fn reopen(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.update_file(ix, cx, |file| {
            file.resolution = None;
            file.fields.clear();
        });
    }

    fn ask_ai(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(ix) else { return };
        let (Some(mine), Some(theirs)) = (file.mine.clone(), file.theirs.clone()) else { return };
        let input = MergeInput {
            root: self.root.clone(),
            path: file.path.clone(),
            base: file.base.clone(),
            mine,
            theirs,
            them: file.who.clone(),
        };
        let task = cx.background_spawn((self.merger)(input));
        let running = cx.spawn_in(window, async move |this, cx| {
            let merged = task.await;
            this.update_in(cx, |this, window, cx| {
                let Some(file) = this.files.get_mut(ix) else { return };
                file.ai = match merged {
                    Ok(text) => Ai::Preview(cx.new(|cx| {
                        let mut state = TextareaState::new(window, cx).auto_grow(6, 14);
                        state.set_value(text, window, cx);
                        state
                    })),
                    Err(err) => Ai::Failed(format!("{err:#}")),
                };
                this.ai_done(ix, window, cx);
                cx.notify();
            })
            .ok();
        });
        if let Some(file) = self.files.get_mut(ix) {
            file.ai = Ai::Running(running);
        }
        cx.notify();
    }

    /// Accepts the AI's merge as it is in the editor (checked again: it may
    /// have been edited).
    fn accept_ai(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(ix) else { return };
        let Ai::Preview(editor) = &file.ai else { return };
        let text = editor.read(cx).value().to_string();
        match sync::ai::validate(&file.path, &text) {
            Ok(text) => self.choose(ix, Resolution::Merged(text), window, cx),
            Err(err) => {
                self.error = Some(format!("{}: {err:#}", file.path));
                cx.notify();
            }
        }
    }

    fn reject_ai(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get_mut(ix) {
            file.ai = Ai::Idle;
        }
        cx.notify();
    }

    /// The workspace is making the merge (or failed to).
    pub fn set_finishing(&mut self, finishing: bool, error: Option<String>, cx: &mut Context<Self>) {
        self.finishing = finishing;
        self.error = error;
        cx.notify();
    }

    /// Opens a Terminal (PowerShell on Windows) in the set's folder (for
    /// merging by hand).
    fn open_terminal(&self) {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open").args(["-a", "Terminal"]).arg(&self.root).spawn().ok();
        }
        #[cfg(windows)]
        {
            crate::find_bin::terminal().current_dir(&self.root).spawn().ok();
        }
    }
}
