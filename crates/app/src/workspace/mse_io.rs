//! File ▸ Import ▸ Magic Set Editor Set… and File ▸ Export ▸ Magic Set
//! Editor Set… (`docs/mse.md`): picking the file, the choices and the
//! report in [`crate::mse_dialog`], the work in the `mse` crate, in the
//! background.

use std::collections::HashSet;

use mse::{Conflict, ExportOptions, ImportOptions, Package};

use super::*;
use crate::mse_dialog::{MseDialog, MseEvent, STYLESHEETS, Stage};

actions!(workspace, [ImportMse, ExportMse]);

#[derive(Default)]
pub(super) struct MseState {
    dialog: Option<Entity<MseDialog>>,
}

impl Workspace {
    fn show_mse_dialog(&mut self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.mse.dialog {
            dialog.update(cx, |dialog, cx| dialog.set_stage(stage, cx));
            return;
        }
        self.switcher = None;
        self.palette = None;
        let dialog = cx.new(|cx| MseDialog::new(stage, cx));
        self._subscriptions.push(cx.subscribe_in(&dialog, window, |this, _, event: &MseEvent, window, cx| {
            this.mse_event(event, window, cx);
            cx.notify();
        }));
        dialog.update(cx, |dialog, cx| dialog.focus_handle(cx).focus(window, cx));
        self.mse.dialog = Some(dialog);
        cx.notify();
    }

    fn close_mse_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mse.dialog = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn mse_stage(&self, cx: &App) -> Option<Stage> {
        Some(self.mse.dialog.as_ref()?.read(cx).stage.clone())
    }

    /// Asks for a `.mse-set` and shows what importing it would do.
    fn import_mse(&mut self, _: &ImportMse, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.offer_import(file, window, cx)).ok();
        })
        .detach();
    }

    /// The import's choices for `file`: its cards, and how many of them
    /// this set has by name.
    pub(crate) fn offer_import(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let package = match Package::read(&file) {
            Ok(package) => package,
            Err(err) => return self.show_mse_dialog(Stage::Failed(format!("{err:#}").into()), window, cx),
        };
        let root = self.root(cx);
        let names: HashSet<String> =
            card::cockatrice::load_cards(&root).0.into_iter().map(|card| card.name.to_lowercase()).collect();
        let cards: Vec<String> =
            package.cards().map(|card| mse::tags::plain(card.str("name"))).filter(|name| !name.is_empty()).collect();
        let title = mse::import::convert_set(&package, "").0.name;
        let stage = Stage::Import {
            file,
            title,
            cards: cards.len(),
            current: self.project.read(cx).display_name(),
            conflicts: cards.iter().filter(|name| names.contains(&name.to_lowercase())).count(),
            into_new: true,
            conflict: Conflict::Skip,
            art: true,
        };
        self.show_mse_dialog(stage, window, cx);
    }

    /// Imports the file the dialog shows into `root` with its choices, for
    /// the `mse-import-to` screenshot step (no folder dialog).
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_import_to(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Stage::Import { file, conflict, art, .. }) = self.mse_stage(cx) else { return };
        self.run_import(file, root, ImportOptions { conflict, art }, window, cx);
    }

    /// Shows the export's choices.
    fn export_mse(&mut self, _: &ExportMse, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let set = card::project::load_set(&root).unwrap_or_default();
        let stylesheet = mse::default_stylesheet(&set);
        let mut stylesheets: Vec<String> = STYLESHEETS.iter().map(|style| style.to_string()).collect();
        if !stylesheets.contains(&stylesheet) {
            stylesheets.insert(0, stylesheet.clone());
        }
        let stage = Stage::Export {
            set: self.project.read(cx).display_name(),
            cards: card::project::card_files(&root).len(),
            stylesheet,
            stylesheets,
            art: true,
        };
        self.show_mse_dialog(stage, window, cx);
    }

    fn mse_event(&mut self, event: &MseEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            MseEvent::Dismiss => self.close_mse_dialog(window, cx),
            MseEvent::Import => self.start_import(window, cx),
            MseEvent::Export => self.start_export(window, cx),
            MseEvent::OpenSet(root) => {
                self.close_mse_dialog(window, cx);
                self.switch_to(root.clone(), window, cx);
            }
            MseEvent::Reveal(path) => cx.reveal_path(path),
        }
    }

    fn start_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Stage::Import { file, title, into_new, conflict, art, .. }) = self.mse_stage(cx) else { return };
        let options = ImportOptions { conflict, art };
        if !into_new {
            let root = self.root(cx);
            return self.run_import(file, root, options, window, cx);
        }
        // A new set: its folder, named after the MSE set, beside this one.
        let root = self.root(cx);
        let parent = root.parent().map(Path::to_path_buf).unwrap_or(root);
        let name = if title.trim().is_empty() {
            file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
        } else {
            title.replace(['/', ':', '\\'], " ").trim().to_string()
        };
        let picked = cx.prompt_for_new_path(&parent, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = picked.await.ok().and_then(Result::ok).flatten() else { return };
            this.update_in(cx, |this, window, cx| this.run_import(file, dir, options, window, cx)).ok();
        })
        .detach();
    }

    /// Imports `file` into the set at `root` (made if new), then shows the
    /// report.
    fn run_import(
        &mut self,
        file: PathBuf,
        root: PathBuf,
        options: ImportOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.show_mse_dialog(Stage::Working(format!("Importing {shown}…").into()), window, cx);
        let task = cx.background_spawn(async move {
            let report = mse::import(&file, &root, options)?;
            if report.new_set {
                // The default card template, lore and art styles, as New Set… makes.
                crate::project::init(&root, None, None)?;
            }
            anyhow::Ok((report, root))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                let stage = match result {
                    Ok((report, root)) => {
                        this.notice = Some(report.summary().into());
                        Stage::Imported { report: Box::new(report), root, file: shown }
                    }
                    Err(err) => Stage::Failed(format!("Import failed: {err:#}").into()),
                };
                this.show_mse_dialog(stage, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Stage::Export { set, stylesheet, art, .. }) = self.mse_stage(cx) else { return };
        let root = self.root(cx);
        let dir = root.join(card::cockatrice::EXPORT_DIR);
        card::links::create_dir_all(&dir).ok();
        let name = format!("{}.{}", set.replace(['/', ':', '\\'], " ").trim(), mse::EXTENSION);
        let picked = cx.prompt_for_new_path(&dir, Some(&name));
        let options = ExportOptions { stylesheet, art };
        cx.spawn_in(window, async move |this, cx| {
            let Some(out) = picked.await.ok().and_then(Result::ok).flatten() else { return };
            this.update_in(cx, |this, window, cx| this.run_export(out, options, window, cx)).ok();
        })
        .detach();
    }

    /// Exports the set to `out`, then shows the report.
    fn run_export(&mut self, out: PathBuf, options: ExportOptions, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let out = if out.extension().is_some_and(|ext| ext == mse::EXTENSION) {
            out
        } else {
            out.with_extension(mse::EXTENSION)
        };
        self.show_mse_dialog(Stage::Working("Exporting…".into()), window, cx);
        let task = cx.background_spawn(async move { mse::export(&root, &out, &options) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                let stage = match result {
                    Ok(report) => {
                        this.notice = Some(report.summary().into());
                        Stage::Exported(report)
                    }
                    Err(err) => Stage::Failed(format!("Export failed: {err:#}").into()),
                };
                this.show_mse_dialog(stage, window, cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_mse_dialog(&self, _: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.mse.dialog.clone()?;
        Some(
            div()
                .id("mse-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(96.))
                .occlude()
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }

    /// The commands' handlers, on the workspace's root element.
    pub(super) fn mse_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(cx.listener(Self::import_mse)).on_action(cx.listener(Self::export_mse))
    }
}
