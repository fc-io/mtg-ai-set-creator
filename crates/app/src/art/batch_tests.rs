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
    // A job that ends after being cancelled doesn't count.
    batch.finish(1, Ok("art/b.png".into()));
    assert_eq!(batch.counts(), Counts { done: 1, cancelled: 3, ..Counts::default() });
    assert!(batch.is_finished());
    assert_eq!(batch.status_line(), "Art: 1 done, 3 cancelled");
    assert_eq!(batch.retry_failed(), 3);
    assert_eq!(batch.counts(), Counts { done: 1, pending: 3, ..Counts::default() });
    assert_eq!(batch.start_next(), Some(1));
}

#[test]
fn parallel_is_kept_between_one_and_the_maximum() {
    assert_eq!(Batch::new(missing(&["A"]), 0).parallel, 1);
    assert_eq!(Batch::new(missing(&["A"]), 99).parallel, MAX_PARALLEL);
}

#[test]
fn estimates_rounds_of_parallel_images() {
    assert_eq!(estimate(12, 30, 2), Duration::from_secs(180));
    assert_eq!(estimate(3, 30, 2), Duration::from_secs(60));
    assert_eq!(describe_duration(Duration::from_secs(60)), "about 60 s");
    assert_eq!(describe_duration(Duration::from_secs(180)), "about 3 min");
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
            prompt: name.clone(),
            aspect: 1.35,
            n: 1,
            seed: name.clone(),
            frame: card::Frame::Blue,
        });
        let (running, most) = (running.clone(), most.clone());
        async move {
            use std::sync::atomic::Ordering::SeqCst;
            most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
            let images = images.await;
            running.fetch_sub(1, SeqCst);
            match images {
                _ if fails => Err("no image".to_string()),
                Ok(images) if images.len() == 1 && !images[0].bytes.is_empty() => Ok(format!("art/{name}.png")),
                Ok(_) => Err("wrong count".into()),
                Err(err) => Err(err.to_string()),
            }
        }
    };
    let mut reports = Vec::new();
    futures::executor::block_on(run_all(&mut batch, &mut job, |batch, ix| {
        reports.push((ix, batch.items[ix].status.clone()))
    }));
    assert_eq!(reports.len(), 4);
    assert_eq!(batch.counts(), Counts { done: 3, failed: 1, ..Counts::default() });
    assert_eq!(batch.items[2].status, Status::Failed("no image".into()));
    assert!(most.load(std::sync::atomic::Ordering::SeqCst) <= 2);

    assert_eq!(batch.retry_failed(), 1);
    futures::executor::block_on(run_all(&mut batch, &mut job, |_, _| {}));
    assert_eq!(batch.counts(), Counts { done: 4, ..Counts::default() });
    assert_eq!(batch.items[2].status, Status::Done("art/Fails.png".into()));
}

#[test]
fn the_set_page_strip_says_how_far_the_batch_is() {
    let mut batch = Batch::new(missing(&["A", "B", "C", "D"]), 1);
    assert_eq!(batch.fraction(), 0.);
    assert_eq!(batch.start_next(), Some(0));
    assert_eq!(batch.progress_line(), "Drawing art 1/4 · A…");
    batch.finish(0, Ok("art/a.png".into()));
    assert_eq!(batch.start_next(), Some(1));
    batch.finish(1, Err("refused".into()));
    assert_eq!(batch.start_next(), Some(2));
    assert_eq!(batch.progress_line(), "Drawing art 3/4 · C…");
    assert_eq!(batch.fraction(), 0.5);
    batch.cancel_all();
    assert_eq!(batch.fraction(), 1.);
    assert_eq!(batch.progress_line(), "Art: 1 done, 1 failed, 2 cancelled");
    assert_eq!(batch.retry_failed(), 3);
    assert_eq!(batch.fraction(), 0.25);
}
