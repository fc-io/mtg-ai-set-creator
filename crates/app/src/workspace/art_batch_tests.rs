//! The art batch's confirmation in a headless workspace ([`super::art_batch`]):
//! a style batch's cards (the filter's, or all of them) and their snapshot
//! when it starts, the short list, a style batch's "Use the new art right away", and the
//! card's own Generate 4 adopting its last image.

use std::path::Path;
use std::sync::Arc;

use card::art_missing::MissingArt;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use super::art_batch::{Confirm, PromptChoice};
use super::session::Session;
use super::tests::{card, workspace};
use crate::art::batch::Status;

fn confirm(names: &[&str]) -> Confirm {
    let missing = names
        .iter()
        .map(|name| MissingArt {
            path: format!("card/{name}.toml").into(),
            name: name.to_string(),
            face: 0,
            has_prompt: *name != "e",
        })
        .collect();
    Confirm {
        missing,
        parallel: 2,
        prompts: PromptChoice::FromCard,
        style: Some("ink".into()),
        filter: None,
        use_now: false,
    }
}

#[test]
fn the_list_shows_four_cards_and_the_rest_counted() {
    assert_eq!(confirm(&["a", "b", "c", "d"]).listed(), ["a", "b", "c", "d"]);
    assert_eq!(confirm(&["a", "b", "c", "d", "e", "f"]).listed(), ["a", "b", "c", "d", "…and 2 more"]);
}

/// The confirmation's (filter choice's labels and whether all is chosen,
/// cards it draws), after a frame is drawn.
type Shown = (Option<(String, String, bool)>, Vec<String>);

fn shown(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Shown {
    cx.update(|window, cx| window.render_frame(cx));
    workspace.read_with(cx, |this, _| {
        let confirm = this.batch.confirm.as_ref().expect("the confirmation");
        let choice = confirm.filter.as_ref().map(|f| (f.filtered_label(), f.all_label(), f.all_cards));
        (choice, confirm.missing.iter().map(|item| item.name.clone()).collect())
    })
}

/// A set of a to f, f an instant and the rest creatures.
fn six_cards(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["a", "b", "c", "d", "e", "f"], cx);
    let f = card(&workspace, "f", cx);
    std::fs::write(&f, "name = \"f\"\ntype_line = \"Instant\"\n").unwrap();
    workspace.update(cx, |this, cx| this.refresh_entries_from(cx));
    (workspace, cx, dir)
}

fn filter_types(workspace: &Entity<Workspace>, types: &[&str], cx: &mut VisualTestContext) {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.types = types, cx)));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_style_batch_draws_the_filters_cards_or_all_of_them(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = six_cards(cx);
    // No filter: every card, no choice.
    workspace.update(cx, |this, cx| this.open_style_batch(None, cx));
    assert_eq!(shown(&workspace, cx), (None, ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec()));
    // Creatures only: the filter's cards by default, all of them offered.
    workspace.update(cx, |this, _| this.batch.confirm = None);
    filter_types(&workspace, &["creature"], cx);
    workspace.update(cx, |this, cx| this.open_style_batch(None, cx));
    let label = ("5 faces (the current filter: Card type: creature)".into(), "All 6 faces instead".into(), false);
    assert_eq!(shown(&workspace, cx), (Some(label.clone()), ["a", "b", "c", "d", "e"].map(String::from).to_vec()));
    // "All 6 faces instead", and back; the filter itself stays.
    workspace.update(cx, |this, cx| this.set_batch_all_cards(true, cx));
    assert_eq!(shown(&workspace, cx).1.len(), 6);
    assert!(shown(&workspace, cx).0.unwrap().2);
    workspace.update(cx, |this, cx| this.set_batch_all_cards(false, cx));
    assert_eq!(shown(&workspace, cx).1.len(), 5);
    assert_eq!(workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().types.clone()), ["creature"]);
    // While it is open, it follows the filter: what Generate draws is the
    // filter's cards when it is pressed.
    filter_types(&workspace, &["instant"], cx);
    assert_eq!(shown(&workspace, cx).1, ["f"]);
    // The missing-art dialog uses the same filter and lets you recover from no matches.
    workspace.update(cx, |this, cx| {
        this.batch.confirm = None;
        this.open_missing_art(cx);
    });
    assert_eq!(shown(&workspace, cx).1, ["f"]);
    filter_types(&workspace, &["land"], cx);
    assert!(shown(&workspace, cx).1.is_empty());
    workspace.update(cx, |this, cx| this.set_batch_all_cards(true, cx));
    assert_eq!(shown(&workspace, cx).1.len(), 6);
    filter_types(&workspace, &["creature"], cx);
    assert_eq!(shown(&workspace, cx).1.len(), 6);
    workspace.update(cx, |this, cx| this.set_batch_all_cards(false, cx));
    assert_eq!(shown(&workspace, cx).1.len(), 5);
    filter_types(&workspace, &[], cx);
    assert_eq!(shown(&workspace, cx), (None, ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec()));
}

#[gpui_kit::test]
fn the_batch_keeps_the_cards_it_started_with_when_the_filter_changes(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = six_cards(cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(super::tests::NoArt));
    filter_types(&workspace, &["creature"], cx);
    let items = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| {
            let run = this.batch.run.as_ref().expect("the batch");
            run.batch.items.iter().map(|item| item.name.clone()).collect::<Vec<_>>()
        })
    };
    workspace.update_in(cx, |this, window, cx| {
        this.open_style_batch(None, cx);
        this.batch.confirm.as_mut().unwrap().parallel = 1;
        this.start_missing_art(window, cx);
    });
    cx.run_until_parked();
    let started = items(&workspace, cx);
    assert_eq!(started, ["a", "b", "c", "d", "e"]);
    // The filter changes while it draws: the cards left are the same.
    filter_types(&workspace, &["instant"], cx);
    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.clear(cx)));
    cx.run_until_parked();
    assert_eq!(items(&workspace, cx), started);
    let progress = workspace.read_with(cx, |this, _| this.art_progress()).unwrap();
    assert!(progress.line.starts_with("1/5 · a…"), "{}", progress.line);
}

/// Art that comes at once: a small image for every card but `fails`.
struct ReadyArt {
    fails: &'static str,
}

impl crate::art::ArtBackend for ReadyArt {
    fn name(&self) -> &str {
        "Ready art"
    }

    fn generate(
        &self,
        request: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        let result = if request.seed == self.fails {
            Err(anyhow::anyhow!("no luck"))
        } else {
            let mut bytes = Vec::new();
            image::RgbImage::new(40, 30)
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
                .map(|()| crate::art::Generated::from(vec![crate::art::GeneratedImage { bytes }]))
                .map_err(anyhow::Error::from)
        };
        Box::pin(futures::future::ready(result))
    }
}

/// A set of alpha (with real art), beta (whose image fails) and gamma
/// (no art); alpha's tab open. Draws them all in the set's style with
/// "Use the new art right away" `on`, and returns the set's folder.
fn draw_all(on: bool, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta", "gamma"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("card art")).unwrap();
    image::RgbImage::new(64, 48).save(root.join("card art/alpha.png")).unwrap();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\ntype_line = \"Creature\"\nart = \"card art/alpha.png\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.art_backend = Arc::new(ReadyArt { fails: "beta" });
        this.open_path(alpha, window, cx);
    });
    cx.run_until_parked();
    workspace.update_in(cx, |this, window, cx| {
        this.open_style_batch(None, cx);
        this.set_batch_use_now(on, cx);
        this.start_missing_art(window, cx);
    });
    cx.run_until_parked();
    (workspace, cx, dir)
}

/// Each card's result in the batch: the art written, or the error.
fn results(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<(String, Result<String, String>)> {
    workspace.read_with(cx, |this, _| {
        let run = this.batch.run.as_ref().expect("the batch");
        let result = |status: &Status| match status {
            Status::Done(art) => Ok(art.clone()),
            Status::Failed(err) => Err(err.clone()),
            other => Err(format!("{other:?}")),
        };
        run.batch.items.iter().map(|item| (item.name.clone(), result(&item.status))).collect()
    })
}

/// The card file `name`, read.
fn read_card(root: &Path, name: &str) -> card::Card {
    let text = std::fs::read_to_string(root.join("card").join(format!("{name}.toml"))).unwrap();
    card::Card::from_toml(&text).unwrap()
}

/// The art the card file `name` shows.
fn shown_art(root: &Path, name: &str) -> Option<String> {
    card::art_versions::primary_art(root, &read_card(root, name))
}

/// The card file's art lines: `art` and `printed_art`. (Other lines may
/// change meanwhile, as the set's numbering fills in collector numbers.)
fn art_lines(root: &Path, name: &str) -> (Option<String>, Vec<u32>) {
    let card = read_card(root, name);
    (card.art, card.printed_art)
}

#[gpui_kit::test]
fn using_the_new_art_right_away_makes_each_image_the_cards_art(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = draw_all(true, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let results = results(&workspace, cx);
    let art = |name: &str| results.iter().find(|(card, _)| card == name).unwrap().1.clone();
    let (alpha, gamma) = (art("alpha").unwrap(), art("gamma").unwrap());
    assert!(art("beta").is_err(), "{results:?}");
    // Over real art too; the failed card keeps its art (none) as it was.
    assert_eq!(shown_art(&root, "alpha").as_deref(), Some(alpha.as_str()));
    assert_eq!(shown_art(&root, "gamma").as_deref(), Some(gamma.as_str()));
    assert_eq!((art_lines(&root, "beta"), shown_art(&root, "beta")), ((None, vec![]), None));
    // The open tab has it, as a picked version does.
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).contains(&alpha));
    // Each card is one step in the history, with its art line (commits
    // land in the background; other steps, such as numbering, may come
    // between under load).
    cx.run_until_parked();
    let commits = workspace.read_with(cx, |this, _| {
        let history = this.history.clone().unwrap();
        let history = history.lock().unwrap();
        history.log(0, 50).unwrap()
    });
    // The step that took alpha's art line, with its image. Two cards'
    // images may land in one step: each step commits what's written, and
    // gamma's may run once alpha's files are there too.
    let step = commits
        .iter()
        .find(|commit| commit.files.iter().any(|(_, path)| path == &alpha))
        .unwrap_or_else(|| panic!("alpha's step: {:?}", commits.iter().map(|c| &c.entry.message).collect::<Vec<_>>()));
    let files: Vec<&str> = step.files.iter().map(|(_, path)| path.as_str()).collect();
    assert!(step.entry.message.starts_with("Generate art for"), "{}", step.entry.message);
    assert!(files.contains(&"card/alpha.toml") && files.contains(&alpha.as_str()), "{files:?}");
    // By the image backend, for whoever asked.
    assert_eq!(step.entry.who.label(), "You via Agent (Ready art)");
    let card::news::Who::ViaAgent { mark, .. } = &step.entry.who else { unreachable!() };
    assert!(!mark.requested_by.is_empty() && mark.prompt.is_empty(), "{mark:?}");
    // Kept for next time.
    assert!(Session::load(&root).use_new_art);
    workspace.update(cx, |this, cx| {
        this.close_batch_panel(cx);
        this.open_style_batch(None, cx);
    });
    assert!(workspace.read_with(cx, |this, _| this.batch.confirm.as_ref().unwrap().use_now));
}

#[gpui_kit::test]
fn without_it_a_style_batch_only_adds_versions(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = draw_all(false, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let results = results(&workspace, cx);
    let written: Vec<&String> = results.iter().filter_map(|(_, result)| result.as_ref().ok()).collect();
    assert_eq!(written.len(), 2, "{results:?}");
    assert!(written.iter().all(|art| root.join(art).is_file()));
    // The cards' art lines are as they were: alpha shows its art still.
    assert_eq!(art_lines(&root, "alpha"), (Some("card art/alpha.png".into()), vec![]));
    assert_eq!(art_lines(&root, "gamma"), (None, vec![]));
    assert_eq!(shown_art(&root, "alpha").as_deref(), Some("card art/alpha.png"));
    assert!(!Session::load(&root).use_new_art);
}

/// Art that comes when the test says: `n` images but the second, which
/// fails (all of them if `all_fail`).
struct HeldArt {
    go: std::sync::Mutex<Option<futures::channel::oneshot::Receiver<()>>>,
    all_fail: bool,
}

impl crate::art::ArtBackend for HeldArt {
    fn name(&self) -> &str {
        "Held art"
    }

    fn generate(
        &self,
        request: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        let go = self.go.lock().unwrap().take().expect("one job");
        let all_fail = self.all_fail;
        Box::pin(async move {
            go.await.ok();
            let mut generated = crate::art::Generated::default();
            for i in 0..request.n {
                if all_fail || i == 1 {
                    generated.failed.push("no luck".into());
                    continue;
                }
                let mut bytes = Vec::new();
                image::RgbImage::new(40, 30)
                    .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)?;
                generated.images.push(crate::art::GeneratedImage { bytes });
            }
            if generated.images.is_empty() {
                anyhow::bail!("no luck");
            }
            Ok(generated)
        })
    }
}

/// alpha, with real art and a second version, open; Generate 4 from its
/// sidebar with [`HeldArt`]; the user picks version 2 meanwhile.
fn generate_four(
    all_fail: bool,
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("card art")).unwrap();
    image::RgbImage::new(64, 48).save(root.join("card art/alpha.png")).unwrap();
    image::RgbImage::new(64, 48).save(root.join("card art/alpha-2.png")).unwrap();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\ntype_line = \"Creature\"\nart = \"card art/alpha.png\"\n").unwrap();
    let (send, go) = futures::channel::oneshot::channel();
    workspace.update_in(cx, |this, window, cx| {
        this.art_backend = Arc::new(HeldArt { go: std::sync::Mutex::new(Some(go)), all_fail });
        this.open_path(alpha, window, cx);
    });
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    workspace.update_in(cx, |this, window, cx| {
        this.run_card_command(tab.clone(), &crate::card_tab::CardCommand::GenerateArt(4), window, cx);
        let art = "card art/alpha-2.png".to_string();
        this.run_card_command(tab, &crate::card_tab::CardCommand::UseArt(art), window, cx);
    });
    cx.run_until_parked();
    send.send(()).unwrap();
    cx.run_until_parked();
    (workspace, cx, dir)
}

#[gpui_kit::test]
fn generate_four_makes_the_last_image_that_came_the_cards_art(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = generate_four(false, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // Versions 3 to 6 were asked for; 4 failed, so 3, 4 and 5 were written
    // (the images that came take the first numbers) and 5 is shown, over
    // the version picked meanwhile.
    let last = "card art/alpha-5.png";
    assert!(root.join(last).is_file() && !root.join("card art/alpha-6.png").exists());
    assert_eq!(shown_art(&root, "alpha").as_deref(), Some(last));
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).contains(last));
    // One step in the history, with the art line.
    let commits = workspace.read_with(cx, |this, _| {
        let history = this.history.clone().unwrap();
        let history = history.lock().unwrap();
        history.log(0, 10).unwrap()
    });
    let step = commits.iter().find(|commit| commit.entry.message.starts_with("Generate art")).expect("the step");
    let files: Vec<&str> = step.files.iter().map(|(_, path)| path.as_str()).collect();
    assert!(files.contains(&"card/alpha.toml") && files.contains(&last), "{files:?}");
}

#[gpui_kit::test]
fn when_every_image_fails_the_card_keeps_its_art(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = generate_four(true, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // The version picked meanwhile stays (in the tab; it saves later).
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    assert!(text.contains("alpha-2.png") && !text.contains("alpha-3"), "{text}");
    assert!(!root.join("card art/alpha-3.png").exists());
}

#[gpui_kit::test]
fn applying_a_style_sets_it_on_the_filters_cards_in_one_step(cx: &mut TestAppContext) {
    use crate::art_styles_view::ArtStylesEvent;
    let (workspace, cx, _dir) = six_cards(cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let c = card(&workspace, "c", cx);
    std::fs::write(&c, "name = \"c\"\ntype_line = \"Creature\"\nart_style = \"watercolor\"\n").unwrap();
    let a = card(&workspace, "a", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.refresh_entries_from(cx);
        this.open_path(a, window, cx);
    });
    filter_types(&workspace, &["creature"], cx);
    assert_eq!(workspace.read_with(cx, |this, cx| this.style_apply_cards(cx)).0.len(), 5);
    let steps = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |this, _| this.history.clone().unwrap().lock().unwrap().log(0, 50).unwrap())
    };
    workspace.update(cx, |this, cx| this.commit_history(Some("Set up".into()), cx));
    let before = steps(cx).len();
    let apply = |cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| {
            this.run_art_styles_event(&ArtStylesEvent::ApplyToFiltered("watercolor".into()), window, cx)
        });
    };
    apply(cx);
    // The filter changes after: what was set is the filter's cards then.
    filter_types(&workspace, &["instant"], cx);
    let style = |name: &str| read_card(&root, name).art_style;
    for name in ["a", "b", "d", "e"] {
        assert_eq!(style(name).as_deref(), Some("watercolor"), "{name}");
    }
    assert_eq!(style("f"), None);
    // c had it: untouched, and not counted.
    assert_eq!(
        std::fs::read_to_string(&c).unwrap(),
        "name = \"c\"\ntype_line = \"Creature\"\nart_style = \"watercolor\"\n"
    );
    let log = steps(cx);
    assert_eq!(log.len(), before + 1);
    let step = &log[0];
    assert!(step.entry.message.starts_with("Apply art style ") && step.entry.message.ends_with(" to 4 cards"));
    let mut files: Vec<&str> = step.files.iter().map(|(_, path)| path.as_str()).collect();
    files.sort();
    assert_eq!(files, ["card/a.toml", "card/b.toml", "card/d.toml", "card/e.toml"]);
    // Again with nothing to change: a notice, no step.
    filter_types(&workspace, &["creature"], cx);
    apply(cx);
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string());
    assert!(notice.starts_with("All 5 cards already use "), "{notice}");
    assert_eq!(steps(cx).len(), before + 1);
}

/// The art batch starts no next card while the app quits: the card the
/// quit stopped comes back "was stopped" (its CLI killed), and none is
/// drawn in its place, its tasks going on until the app exits.
#[cfg(unix)]
#[gpui_kit::test]
fn the_batch_starts_no_next_card_as_the_app_quits(cx: &mut TestAppContext) {
    let _quit = crate::cli_process::tests::QuitGuard::new();
    let (workspace, cx, _dir) = six_cards(cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(super::tests::NoArt));
    workspace.update_in(cx, |this, window, cx| {
        this.open_style_batch(None, cx);
        this.batch.confirm.as_mut().unwrap().parallel = 1;
        this.start_missing_art(window, cx);
    });
    cx.run_until_parked();
    let counts = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| this.batch.run.as_ref().expect("the batch").batch.counts())
    };
    assert_eq!((counts(&workspace, cx).running, counts(&workspace, cx).pending), (1, 5));
    crate::cli_process::quit();
    workspace.update_in(cx, |this, window, cx| {
        let job = this.art_jobs.first().expect("the first card's job").id;
        assert!(this.batch_job_ended(job, Some(Err("codex was stopped".into())), window, cx));
    });
    cx.run_until_parked();
    let after = counts(&workspace, cx);
    assert_eq!((after.failed, after.running, after.pending), (1, 0, 5), "a card started as the app quit");
}
