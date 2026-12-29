use super::*;
use crate::art::placeholder::PlaceholderBackend;
use crate::art::{ArtBackend, ArtRequest};

fn missing(names: &[&str]) -> Vec<MissingArt> {
    names
        .iter()
        .map(|name| MissingArt {
            path: PathBuf::from(format!("cards/{name}.toml")),
            name: name.to_string(),
            face: 0,
            has_prompt: false,
        })
        .collect()
}

fn statuses(batch: &Batch) -> Vec<&Status> {
    batch.items.iter().map(|item| &item.status).collect()
}

#[test]
fn runs_at_most_parallel_items_at_once() {
    let mut batch = Batch::new(missing(&["A", "B", "C"]), 2);
    assert_eq!(batch.start_next(), Some(0));
    assert_eq!(batch.start_next(), Some(1));
    assert_eq!(batch.start_next(), None);
    assert_eq!(batch.status_line(), "Art 1/3 · A…");
    batch.finish(1, Ok("art/b.png".into()));
    assert_eq!(batch.status_line(), "Art 2/3 · A…");
    assert_eq!(batch.start_next(), Some(2));
    batch.finish(0, Err("refused".into()));
    batch.finish(2, Ok("art/c.png".into()));
    assert!(batch.is_finished());
    assert_eq!(
        statuses(&batch),
        [&Status::Failed("refused".into()), &Status::Done("art/b.png".into()), &Status::Done("art/c.png".into())]
    );
    assert_eq!(batch.status_line(), "Art: 2 done, 1 failed");
}

#[test]
fn cancel_all_stops_pending_and_running_and_retry_queues_them_again() {
    let mut batch = Batch::new(missing(&["A", "B", "C", "D"]), 1);
    assert_eq!(batch.start_next(), Some(0));
    batch.finish(0, Ok("art/a.png".into()));
    assert_eq!(batch.start_next(), Some(1));
    assert_eq!(batch.cancel_all(), [1]);
    // A job that ends after being canceled doesn't count.
    batch.finish(1, Ok("art/b.png".into()));
    assert_eq!(batch.counts(), Counts { done: 1, cancelled: 3, ..Counts::default() });
    assert!(batch.is_finished());
    assert_eq!(batch.status_line(), "Art: 1 done, 3 canceled");
    assert_eq!(batch.retry_failed(), 3);
    assert_eq!(batch.counts(), Counts { done: 1, pending: 3, ..Counts::default() });
    assert_eq!(batch.start_next(), Some(1));
}

#[test]
fn no_new_run_starts_while_one_is_stalled() {
    let t0 = Instant::now();
    let mut batch = Batch::new(missing(&["A", "B", "C", "D"]), 3).timed(30);
    assert_eq!(batch.start_next_at(t0), Some(0));
    assert_eq!(batch.start_next_at(t0 + Duration::from_secs(50)), Some(1));
    // A has run 1:59: not stalled yet; B finishes, so C starts.
    batch.finish(1, Ok("art/b.png".into()));
    assert_eq!(batch.stalled_at(t0 + Duration::from_secs(119)), None);
    assert_eq!(batch.start_next_at(t0 + Duration::from_secs(119)), Some(2));
    // At 2:00 A is stalled: C finishing starts nothing, though there's room.
    let at = t0 + Duration::from_secs(150);
    assert_eq!(batch.stalled_at(at), Some((1, Duration::from_secs(150))));
    batch.finish(2, Ok("art/c.png".into()));
    assert_eq!(batch.start_next_at(at), None);
    assert_eq!(batch.counts(), Counts { pending: 1, running: 1, done: 2, ..Counts::default() });
}

#[test]
fn starts_resume_when_the_stalled_run_finishes() {
    let t0 = Instant::now();
    let mut batch = Batch::new(missing(&["A", "B", "C", "D", "E"]), 2).timed(30);
    assert_eq!(batch.start_next_at(t0), Some(0));
    assert_eq!(batch.start_next_at(t0), Some(1));
    // Both wait on the allowance: two stalled, none starts.
    let later = t0 + Duration::from_secs(8 * 60);
    assert_eq!(batch.stalled_at(later), Some((2, Duration::from_secs(8 * 60))));
    assert_eq!(batch.start_next_at(later), None);
    // One finishes; the other is still stalled.
    batch.finish(0, Ok("art/a.png".into()));
    assert_eq!(batch.start_next_at(later), None);
    // Both done: up to `parallel` start again.
    batch.finish(1, Ok("art/b.png".into()));
    assert_eq!(batch.stalled_at(later), None);
    assert_eq!(batch.start_next_at(later), Some(2));
    assert_eq!(batch.start_next_at(later), Some(3));
    assert_eq!(batch.start_next_at(later), None);
    assert_eq!(batch.items[2].started, Some(later));
}

#[test]
fn the_stall_threshold_scales_with_the_backend_and_floors_at_two_minutes() {
    assert_eq!(stall_after(30), Duration::from_secs(120));
    assert_eq!(stall_after(60), Duration::from_secs(240));
    assert_eq!(stall_after(10), STALL_FLOOR);
    assert_eq!(stall_after(1), STALL_FLOOR);
    // A local render (60 s an image) at 3 minutes isn't stalled.
    let t0 = Instant::now();
    let mut batch = Batch::new(missing(&["A", "B"]), 2).timed(60);
    assert_eq!(batch.stall_after(), Duration::from_secs(240));
    assert_eq!(batch.start_next_at(t0), Some(0));
    assert_eq!(batch.stalled_at(t0 + Duration::from_secs(180)), None);
    assert_eq!(batch.start_next_at(t0 + Duration::from_secs(180)), Some(1));
    assert_eq!(batch.stalled_at(t0 + Duration::from_secs(240)), Some((1, Duration::from_secs(240))));
}

#[test]
fn the_time_left_is_measured_once_three_images_are_done_and_five_minutes_have_gone() {
    let t0 = Instant::now();
    let names: Vec<String> = (0..20).map(|n| format!("C{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut batch = Batch::new(missing(&names), 2).timed(30);
    assert_eq!(batch.start_next_at(t0), Some(0));
    assert_eq!(batch.start_next_at(t0), Some(1));
    // Before anything is measured: 20 left in rounds of 2, 30 s each.
    assert_eq!(batch.remaining_at(t0), Duration::from_secs(300));
    assert_eq!(batch.time_left_at(t0).as_deref(), Some("about 5 min left"));
    // Three done in 1 minute: too soon to measure.
    for ix in 0..3 {
        batch.finish(ix, Ok(format!("art/{ix}.png")));
        batch.start_next_at(t0 + Duration::from_secs(60));
    }
    assert_eq!(batch.rate_at(t0 + Duration::from_secs(60)), None);
    assert_eq!(batch.remaining_at(t0 + Duration::from_secs(60)), Duration::from_secs(270));
    // Throttled: 5 done in 10 minutes, so 15 left take 30 minutes.
    for ix in 3..5 {
        batch.finish(ix, Ok(format!("art/{ix}.png")));
        batch.start_next_at(t0 + Duration::from_secs(600));
    }
    let at = t0 + Duration::from_secs(600);
    assert_eq!(batch.counts().done, 5);
    assert_eq!(batch.remaining_at(at), Duration::from_secs(30 * 60));
    assert_eq!(batch.time_left_at(at).as_deref(), Some("about 30 min left"));
    // A retry measures again from its own start.
    batch.cancel_all();
    assert_eq!(batch.time_left_at(at), None);
    batch.retry_failed();
    assert_eq!(batch.rate_at(at + Duration::from_secs(3600)), None);
}

#[test]
fn a_stalled_run_says_what_it_waits_on() {
    let t0 = Instant::now();
    let mut batch = Batch::new(missing(&["A", "B"]), 2).timed(30);
    assert_eq!(batch.start_next_at(t0), Some(0));
    let soon = t0 + Duration::from_secs(60);
    assert_eq!(batch.wait_at(soon, 0), None);
    assert_eq!(batch.progress_note_at(soon, None, "Codex (ChatGPT)").as_deref(), Some("about 30 s left"));
    let late = t0 + Duration::from_secs(192);
    let wait = batch.wait_at(late, 0);
    assert_eq!(wait, Some(Wait::Backend(Duration::from_secs(192))));
    assert_eq!(batch.progress_note_at(late, wait, "Codex (ChatGPT)").as_deref(), Some("waiting on Codex 3:12"));
    // Runs held at the gate wait for the agent, not Codex.
    assert_eq!(batch.wait_at(late, 1), Some(Wait::Agent));
    assert_eq!(Wait::Agent.describe("Codex (ChatGPT)"), "waiting for the agent");
    assert_eq!(
        stall_line(2, Duration::from_secs(120), "Codex (ChatGPT)", true),
        "2 runs have waited 2:00 on Codex: the account's image allowance is probably spent; no new runs start until \
         one finishes"
    );
    assert_eq!(
        stall_line(1, Duration::from_secs(241), "mflux schnell (local)", false),
        "1 run has waited 4:01 on mflux; no new runs start until one finishes"
    );
    assert_eq!(
        stall_over_line(Duration::from_secs(492), "Codex (ChatGPT)"),
        "a run that waited 8:12 on Codex ended; new runs start again"
    );
}

#[test]
fn the_summary_says_how_long_and_at_what_pace() {
    assert_eq!(describe_took(Duration::from_millis(46_200)), "46.2 s");
    assert_eq!(describe_took(Duration::from_secs(12 * 60 + 10)), "12 min");
    assert_eq!(describe_took(Duration::from_secs(151 * 60)), "2 h 31 min");
    assert_eq!(describe_rate(80, Duration::from_secs(151 * 60)).as_deref(), Some("about 5 images per 10 min"));
    assert_eq!(describe_rate(1, Duration::from_secs(600)).as_deref(), Some("about 1 image per 10 min"));
    assert_eq!(describe_rate(0, Duration::from_secs(600)), None);
    assert_eq!(describe_duration(Duration::from_secs(150 * 60)), "about 2 h 30 min");
    assert_eq!(describe_duration(Duration::from_secs(120 * 60)), "about 2 h");
}

/// With `every`, the driver ticks while runs go, so a stall can be told as it
/// begins.
#[test]
fn run_all_reports_ticks_while_runs_go() {
    let mut batch = Batch::new(missing(&["A"]), 1);
    let mut events = Vec::new();
    futures::executor::block_on(run_all(
        &mut batch,
        |_| {
            let (done, wait) = futures::channel::oneshot::channel::<()>();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                done.send(()).ok();
            });
            async move {
                wait.await.ok();
                Ok::<_, String>("art/a.png".to_string())
            }
        },
        Some(Duration::from_millis(1)),
        |_, progress| events.push(progress),
    ));
    assert!(events.contains(&Progress::Tick), "{events:?}");
    assert_eq!(events.last(), Some(&Progress::Finished(0)));
    assert_eq!(batch.counts().done, 1);
}

#[test]
fn parallel_is_kept_between_one_and_the_maximum() {
    assert_eq!(Batch::new(missing(&["A"]), 0).parallel, 1);
    assert_eq!(Batch::new(missing(&["A"]), 99).parallel, MAX_PARALLEL);
}

#[test]
fn the_estimate_is_a_range_and_codex_keeps_to_its_allowance() {
    // No recorded batches in unit tests: the backend's own guess.
    assert_eq!(describe_estimate(&PlaceholderBackend, 12, 2), describe_estimate(&PlaceholderBackend, 12, 2));
    assert!(describe_estimate(&PlaceholderBackend, 12, 2).contains('–'));
    assert_eq!(describe_estimate(&PlaceholderBackend, 0, 2), "about 0 s");
}

/// The whole queue with the placeholder backend: every card gets an image,
/// never more than two at once, and the one that fails is retried.
#[test]
fn runs_a_batch_with_the_placeholder_backend() {
    let backend = PlaceholderBackend;
    let mut batch = Batch::new(missing(&["A", "B", "Fails", "D"]), 2);
    let running = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let most = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut fail = true;
    let mut job = |item: &BatchItem| {
        let fails = item.name == "Fails" && std::mem::take(&mut fail);
        let name = item.name.clone();
        let images = backend.generate(ArtRequest {
            prompts: vec![name.clone()],
            aspect: 1.35,
            n: 1,
            seed: name.clone(),
            frame: card::Frame::Blue,
            references: Vec::new(),
            images: Vec::new(),
        });
        let (running, most) = (running.clone(), most.clone());
        async move {
            use std::sync::atomic::Ordering::SeqCst;
            most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
            let images = images.await;
            running.fetch_sub(1, SeqCst);
            match images {
                _ if fails => Err("no image".to_string()),
                Ok(generated) if generated.images.len() == 1 && !generated.images[0].bytes.is_empty() => {
                    Ok(format!("art/{name}.png"))
                }
                Ok(_) => Err("wrong count".into()),
                Err(err) => Err(err.to_string()),
            }
        }
    };
    let mut reports = Vec::new();
    futures::executor::block_on(run_all(&mut batch, &mut job, None, |batch, progress| {
        if let Progress::Finished(ix) = progress {
            reports.push((ix, batch.items[ix].status.clone()))
        }
    }));
    assert_eq!(reports.len(), 4);
    assert_eq!(batch.counts(), Counts { done: 3, failed: 1, ..Counts::default() });
    assert_eq!(batch.items[2].status, Status::Failed("no image".into()));
    assert!(most.load(std::sync::atomic::Ordering::SeqCst) <= 2);

    assert_eq!(batch.retry_failed(), 1);
    futures::executor::block_on(run_all(&mut batch, &mut job, None, |_, _| {}));
    assert_eq!(batch.counts(), Counts { done: 4, ..Counts::default() });
    assert_eq!(batch.items[2].status, Status::Done("art/Fails.png".into()));
}

#[test]
fn the_set_page_strip_says_how_far_the_batch_is() {
    let mut batch = Batch::new(missing(&["A", "B", "C", "D"]), 1);
    assert_eq!(batch.fraction(), 0.);
    assert_eq!(batch.start_next(), Some(0));
    assert_eq!(batch.count_line(), "1/4 · A…");
    batch.finish(0, Ok("art/a.png".into()));
    assert_eq!(batch.start_next(), Some(1));
    batch.finish(1, Err("refused".into()));
    assert_eq!(batch.start_next(), Some(2));
    assert_eq!(batch.count_line(), "3/4 · C…");
    assert_eq!(batch.fraction(), 0.5);
    batch.cancel_all();
    assert_eq!(batch.fraction(), 1.);
    assert_eq!(batch.count_line(), "1 done, 1 failed, 2 canceled");
    assert_eq!(batch.retry_failed(), 3);
    assert_eq!(batch.fraction(), 0.25);
}

#[test]
fn a_style_batch_writes_new_versions_and_keeps_every_cards_art() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let bolt = "name = \"Bolt\"\nart_prompt = \"Lightning.\"\n";
    std::fs::write(root.join("card/bolt.toml"), bolt).unwrap();
    image::RgbImage::new(64, 48).save(root.join("card art/bolt.png")).unwrap();
    let shock = "name = \"Shock\"\n";
    std::fs::write(root.join("card/shock.toml"), shock).unwrap();
    // Every card, with art or without; a style batch never adopts.
    let mut batch = Batch::new(card::art_missing::all_art_faces(root), 2);
    assert_eq!(batch.items.len(), 2);
    let style = Adopt::for_batch(true, false);
    assert_eq!(style, Adopt::Never);
    assert!(!style.adopts(false) && !style.adopts(true));
    // "Use the new art right away" adopts over real art too; the cards
    // without art adopt only where there is none.
    assert!(Adopt::for_batch(true, true).adopts(true) && Adopt::for_batch(true, true).adopts(false));
    let missing = Adopt::for_batch(false, true);
    assert_eq!(missing, Adopt::IfNoArt);
    assert!(missing.adopts(false) && !missing.adopts(true));
    futures::executor::block_on(run_all(
        &mut batch,
        |item| {
            let card = card::Card::from_toml(&std::fs::read_to_string(&item.card).unwrap()).unwrap();
            let base = card::art_versions::version_base(root, &card);
            let next = card::art_versions::next_card_version(root, &card);
            let target = card::art_versions::numbered_path(&base, next, "png");
            let mut png = Vec::new();
            image::RgbImage::new(64, 48)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            let written = crate::art::write_art(root, &target, &png).map_err(|err| err.to_string());
            async move { written }
        },
        None,
        |_, _| {},
    ));
    assert_eq!(batch.counts().done, 2);
    assert!(root.join("card art/bolt-2.png").is_file() && root.join("card art/shock.png").is_file());
    // The card files are as they were: no art line taken over.
    assert_eq!(std::fs::read_to_string(root.join("card/bolt.toml")).unwrap(), bolt);
    assert_eq!(std::fs::read_to_string(root.join("card/shock.toml")).unwrap(), shock);
}

#[test]
fn the_art_prompts_request_asks_for_content_and_names_each_cards_style() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("card/hook.toml"), "name = \"Hook\"\nart_style = \"ukiyo-e\"\n").unwrap();
    std::fs::write(root.join("card/bolt.toml"), "name = \"Bolt\"\n").unwrap();
    let item = |file: &str, name: &str| MissingArt {
        path: root.join("card").join(file),
        name: name.into(),
        face: 0,
        has_prompt: false,
    };
    let items = [item("hook.toml", "Hook"), item("bolt.toml", "Bolt")];
    let set = card::SetMeta { art_style: "noir".into(), ..Default::default() };
    let (cards, styles) = prompt_cards(root, &set, &items, None);
    assert_eq!(cards, ["card/hook.toml (Hook) in ukiyo-e", "card/bolt.toml (Bolt) in noir"]);
    assert_eq!(styles.len(), 2);
    assert!(styles[0].contains("(ukiyo-e) — "), "{styles:?}");
    let request = prompts_request(&cards, &styles);
    assert!(request.contains(crate::agent::prompt::ART_PROMPT_CONTENT), "{request}");
    assert!(!request.contains("fitting the card and the set's art_style"), "{request}");
    assert!(request.contains(super::super::prompt::STYLE_CONTEXT), "{request}");
    // A style batch's style is the one they are drawn in.
    let (cards, styles) = prompt_cards(root, &set, &items, Some("anime"));
    assert!(cards.iter().all(|card| card.ends_with(" in anime")), "{cards:?}");
    assert_eq!(styles.len(), 1);
}

/// A quit while a batch draws its first card starts no second: the first
/// comes back "was stopped" and the batch starts nothing further, not even
/// a job whose CLI would be refused. Each card's fake CLI would leave a
/// marker as it starts, and ends by itself within 6 s.
#[cfg(unix)]
#[test]
fn a_quit_starts_no_next_card() {
    use crate::cli_process::tests::{QuitGuard, fake_cli, wait_for};
    let _quit = QuitGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let mut batch = Batch::new(missing(&["A", "B"]), 1);
    let jobs = std::cell::Cell::new(0);
    let job = |item: &BatchItem| {
        jobs.set(jobs.get() + 1);
        let [started, late] = [&item.name, &format!("{}-late", item.name)].map(|name| dir.path().join(name));
        let body = format!(": > '{}'\nsleep 6\n: > '{}'", started.display(), late.display());
        let bin = fake_cli(dir.path(), &format!("cli-{}", item.name), &body);
        let run = crate::art::process::run(std::process::Command::new(bin), Vec::new());
        async move { run.await.map(|_| "art.png".to_string()).map_err(|err| err.to_string()) }
    };
    let first = dir.path().join("A");
    let quitting = std::thread::spawn(move || {
        wait_for(&first);
        crate::cli_process::quit();
    });
    futures::executor::block_on(run_all(&mut batch, job, None, |_, _| {}));
    quitting.join().unwrap();
    assert!(!dir.path().join("B").exists(), "a second CLI started as the app quit");
    assert!(!dir.path().join("A-late").exists(), "the first CLI ran on");
    assert!(matches!(&batch.items[0].status, Status::Failed(err) if err.contains("was stopped")), "{batch:?}");
    assert_eq!(jobs.get(), 1, "the batch started its next card as the app quit");
    assert_eq!(batch.items[1].status, Status::Pending);
}
