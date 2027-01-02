//! Timing of the AI card filter on a big format (`card::fixtures`:
//! `MTG_PERF_SETS` sets of `MTG_PERF_CARDS` cards, 30% reprints), with the
//! classifier stood in for: how many cards it is asked about and in how many
//! messages, against the format's printings (each of which was asked about
//! before reprints were merged), how long the reads take, and Recent AI
//! filters' check of the sets. Ignored; run
//! alone in release:
//!
//! `cargo test --release -p app --bins filters::cache::perf_tests -- --ignored --nocapture`
use super::*;
use crate::agent::play::PlayContext;
use std::time::Instant;

fn size(var: &str, default: usize) -> usize {
    std::env::var(var).ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

#[test]
#[ignore = "timing: run alone in release"]
fn a_big_formats_filter_is_timed() {
    let spec = card::fixtures::Spec::of(size("MTG_PERF_SETS", 200), size("MTG_PERF_CARDS", 300));
    let big = card::fixtures::big_library(&spec);
    let context = AgentContext {
        play: Some(Box::new(PlayContext::of_library(&big.library, Some(&big.collection.folder)).unwrap())),
        ..Default::default()
    };
    let store = Store(Some(big.dir.path().join("filters")));
    let sources = Store::sources(&context).unwrap();
    let best = |what: &str, f: &dyn Fn(&Source)| {
        let times: Vec<f64> = (0..2)
            .map(|_| {
                let started = Instant::now();
                sources.iter().for_each(f);
                started.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        println!("every set {what}: first {:.0} ms, then {:.0} ms", times[0], times[1]);
    };
    best("read and parsed (Source::read)", &|source| drop(source.read().unwrap()));
    best("read and hashed (Source::stamp)", &|source| drop(source.stamp().unwrap()));
    let query = "/filter cards that care about graveyards";
    let choice = Choice::new(Engine::Codex, "");
    for round in ["first search", "again"] {
        let (send, mut recv) = mpsc::unbounded();
        let mut asked = 0;
        let mut messages = 0;
        let started = Instant::now();
        let search = store.search_with(
            &context,
            Request::parse(query, None).unwrap(),
            &choice,
            send,
            async |_, cards, progress| {
                asked = cards.len();
                for _ in cards.chunks(card_filter::BATCH_SIZE) {
                    progress.complete();
                }
                Ok(cards.iter().map(|card| Some(card.name.clone())).collect())
            },
        );
        // Allowed, as a person would for so many messages.
        let listen = async {
            while let Some(event) = futures::StreamExt::next(&mut recv).await {
                if let Event::Confirm { messages: n, reply, .. } = event {
                    messages = n;
                    let _ = reply.send(true);
                }
            }
        };
        let (found, _) = futures::executor::block_on(async { futures::join!(search, listen).0 }).unwrap().unwrap();
        println!(
            "{round}: {:.0} ms; {} printings searched (were {} messages), {asked} cards asked about in {} messages \
             (the approval asked for {messages})",
            started.elapsed().as_secs_f64() * 1000.0,
            found.paths.len(),
            found.paths.len().div_ceil(card_filter::BATCH_SIZE),
            asked.div_ceil(card_filter::BATCH_SIZE),
        );
    }
    // Where a search served from the cache spends its time, phase by phase.
    let ms = |started: Instant| started.elapsed().as_secs_f64() * 1000.0;
    let request = Request::parse(query, None).unwrap();
    let parsed = Query::parse(&request.query);
    let mut shared = reuse::Shared::default();
    let started = Instant::now();
    for source in &sources {
        source.read().unwrap();
    }
    println!("every set read and parsed, just before: {:.0} ms", ms(started));
    let started = Instant::now();
    let parts: Vec<reuse::Prepared> = (Store::sources(&context).unwrap().into_iter())
        .map(|source| store.prepare(source, &request, &choice, &parsed, &mut shared).unwrap())
        .collect();
    let prepare = ms(started);
    let started = Instant::now();
    for part in &parts {
        part.share(&mut shared);
    }
    shared.save().unwrap();
    let share = ms(started);
    let started = Instant::now();
    let portions: Vec<Portion> = parts.into_iter().map(|part| part.finish().unwrap()).collect();
    let finish = ms(started);
    let started = Instant::now();
    let (found, _) = store.report(request.clone(), portions.len(), portions.clone());
    let report = ms(started);
    let started = Instant::now();
    store.record(&found).unwrap();
    let record = ms(started);
    println!(
        "a cached search by phase: prepare (read included) {prepare:.0} ms, share {share:.0} ms, finish {finish:.0} ms, \
         report (with its record) {report:.0} ms, a record alone {record:.0} ms"
    );
    // Recent AI filters: each set's stamp, read once, then from what its
    // files say (this run's, then after a restart the store's).
    for round in ["Recent AI filters, first", "again", "after a restart"] {
        if round == "after a restart" {
            super::stamps::forget();
        }
        let started = Instant::now();
        let rows = store.history(&sources);
        println!(
            "{round}: {:.0} ms ({} entries, {:?})",
            started.elapsed().as_secs_f64() * 1000.0,
            rows.len(),
            rows.first().map(|row| row.status)
        );
    }
}
