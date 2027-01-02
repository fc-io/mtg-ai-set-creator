//! The cache's choices, without a window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{EntityId, RenderImage, SharedString};
use image::RgbaImage;

use super::keys::KEYS_KEPT;
use super::{
    FULL_BUDGET, KEY_FRESH, SLOT_KEPT, SYNC_BUDGET, Shared, Shown, State, catching, closest_larger, render_image, store,
};

fn state_with_full(key: blake3::Hash, width: u32) -> State {
    let mut full = store::FullImages::new(FULL_BUDGET);
    full.insert(key, Arc::new(RgbaImage::from_pixel(width, width * 4 / 3, image::Rgba([10, 20, 30, 255]))));
    State { full: Some(full), ..Default::default() }
}

fn copy(width: u32) -> Arc<RenderImage> {
    Arc::new(render_image(RgbaImage::new(width, width * 4 / 3)))
}

#[test]
fn a_panic_while_drawing_is_an_error_with_its_message() {
    let err = catching::<()>(|| panic!("no halves")).unwrap_err();
    assert_eq!(err.to_string(), "the renderer panicked: no halves");
    let err = catching::<()>(|| panic!("{} halves", 2)).unwrap_err();
    assert_eq!(err.to_string(), "the renderer panicked: 2 halves");
    assert_eq!(catching(|| Ok(3)).unwrap(), 3);
}

/// What a view drawing `card` gets for its key now, and the views to draw
/// again once the keys asked for are made.
fn draw_key(
    state: &mut State,
    slot: &SharedString,
    card: Shared<card::Card>,
    set: Shared<card::SetMeta>,
    root: &std::path::Path,
    opts: &card_render::RenderOptions,
) -> Option<blake3::Hash> {
    let set = state.keys.sets.id(set, root);
    state.keys.key_for(slot, card, set, opts, state.files_epoch, Some(view(1)))
}

fn view(n: u64) -> EntityId {
    EntityId::from(n)
}

/// A view's key follows its card, set and options, a frame later (made
/// off the UI thread; the view shows what it showed meanwhile), and the
/// set's files once they change, or a moment later.
#[test]
fn a_views_key_follows_what_it_draws_and_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let card = card::Card::from_toml("name = \"Bolt\"\nart = \"card art/bolt.png\"\n").unwrap();
    let set = card::SetMeta::default();
    let opts = card_render::RenderOptions::default();
    let slot: SharedString = "preview:bolt".into();
    let mut state = State::default();
    let first = card_render::cache_key(&card, &set, root, &opts);
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), None, "made off the UI thread");
    assert_eq!(state.keys.make_now(), [view(1)], "the view is drawn again");
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(first));
    assert!(state.keys.make_now().is_empty(), "nothing more to make");

    // The card, the set, the options: a new key, once made.
    let mut edited = card.clone();
    edited.rules_text = Some("Deal 3.".into());
    assert_eq!(state.key_now(&slot, &edited, &set, root, &opts), card_render::cache_key(&edited, &set, root, &opts));
    let renamed = card::SetMeta { name: "Other".into(), ..set.clone() };
    assert_eq!(
        state.key_now(&slot, &card, &renamed, root, &opts),
        card_render::cache_key(&card, &renamed, root, &opts)
    );
    let back = card_render::RenderOptions { face: 1, ..opts.clone() };
    assert_eq!(state.key_now(&slot, &card, &set, root, &back), card_render::cache_key(&card, &set, root, &back));
    assert_eq!(state.key_now(&slot, &card, &set, root, &opts), first);

    // The art file comes: the same until the watcher says so, then the
    // old key while the new one is made.
    image::RgbImage::new(4, 3).save(root.join("card art/bolt.png")).unwrap();
    let drawn = card_render::cache_key(&card, &set, root, &opts);
    assert_ne!(drawn, first);
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(first));
    assert!(state.keys.make_now().is_empty(), "not asked again yet");
    state.files_epoch += 1;
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(first));
    assert_eq!(state.keys.make_now(), [view(1)], "a new key: drawn again");
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(drawn));

    // Without the watcher: once the key is a moment old.
    std::fs::remove_file(root.join("card art/bolt.png")).unwrap();
    state.keys.age(&slot, KEY_FRESH);
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(drawn));
    assert_eq!(state.keys.make_now(), [view(1)]);
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(first));
    // Asked again with nothing changed: the same key, no draw.
    state.keys.age(&slot, KEY_FRESH);
    assert_eq!(draw_key(&mut state, &slot, (&card).into(), (&set).into(), root, &opts), Some(first));
    assert!(state.keys.make_now().is_empty());
}

/// Art written over in place, with no watcher to say so (a set the
/// watcher doesn't follow): a grid's card is drawn again with it once its
/// key is a moment old, and only the card whose art changed.
#[test]
fn art_changed_in_place_draws_the_card_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let set = Arc::new(card::SetMeta::default());
    let cards: Vec<Arc<card::Card>> = ["Bolt", "Shock"].map(|name| Arc::new(card::Card::named(name))).to_vec();
    for name in ["Bolt", "Shock"] {
        image::RgbImage::new(4, 3).save(root.join(format!("card art/{name}.png"))).unwrap();
    }
    let opts = card_render::RenderOptions::default();
    let mut state = State::default();
    let slots: Vec<SharedString> = ["cards:bolt", "cards:shock"].map(SharedString::from).to_vec();
    let keys = |state: &mut State| -> Vec<Option<blake3::Hash>> {
        (0..2).map(|ix| draw_key(state, &slots[ix], (&cards[ix]).into(), (&set).into(), root, &opts)).collect()
    };
    keys(&mut state);
    state.keys.make_now();
    let before = keys(&mut state);
    std::thread::sleep(Duration::from_millis(20));
    image::RgbImage::new(6, 5).save(root.join("card art/Bolt.png")).unwrap();
    for slot in &slots {
        state.keys.age(slot, KEY_FRESH);
    }
    assert_eq!(keys(&mut state), before, "the old image until the new key comes");
    assert_eq!(state.keys.make_now(), [view(1)]);
    let after = keys(&mut state);
    assert_ne!(after[0], before[0], "Bolt's art changed");
    assert_eq!(after[0], Some(card_render::cache_key(&cards[0], &set, root, &opts)));
    assert_eq!(after[1], before[1]);
}

/// A grid's shared cards and sets are known by address: a format's
/// hundreds of sets each keep their id, a set shared anew (a reload) that
/// is the same keeps it, and a set is its folder's.
#[test]
fn shared_sets_keep_their_ids() {
    let mut state = State::default();
    let sets: Vec<(std::path::PathBuf, Arc<card::SetMeta>)> = (0..500)
        .map(|n| {
            let set = card::SetMeta { name: format!("Set {n}"), ..Default::default() };
            (std::path::PathBuf::from(format!("/sets/{n}")), Arc::new(set))
        })
        .collect();
    let ids: Vec<u64> = sets.iter().map(|(root, set)| state.keys.sets.id(set.into(), root)).collect();
    let again: Vec<u64> = sets.iter().map(|(root, set)| state.keys.sets.id(set.into(), root)).collect();
    assert_eq!(ids, again, "none pushed out by the others");
    assert_eq!(state.keys.sets.len(), 500);
    let reloaded = Arc::new((*sets[3].1).clone());
    assert_eq!(state.keys.sets.id((&reloaded).into(), &sets[3].0), ids[3]);
    assert_eq!(state.keys.sets.id((&*sets[3].1).into(), &sets[3].0), ids[3], "lent, compared by value");
    assert_ne!(state.keys.sets.id((&sets[3].1).into(), &sets[4].0), ids[3], "another folder");
    assert_eq!(state.keys.sets.len(), 501);
}

/// Past the views' keys kept, the least recently drawn go, not all.
#[test]
fn keys_past_the_limit_drop_the_least_recently_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let set = Arc::new(card::SetMeta::default());
    let opts = card_render::RenderOptions::default();
    let card = Arc::new(card::Card::named("Bolt"));
    let mut state = State::default();
    let slot = |n: usize| SharedString::from(format!("cards:{n}"));
    for n in 0..=KEYS_KEPT {
        draw_key(&mut state, &slot(n), (&card).into(), (&set).into(), dir.path(), &opts);
        if n % 1000 == 0 || n == KEYS_KEPT {
            state.keys.make_now();
        }
    }
    let kept = state.keys.memos.len();
    assert!(kept < KEYS_KEPT && kept > KEYS_KEPT * 3 / 4, "{kept}");
    assert!(!state.keys.memos.contains_key(&slot(0)), "the first drawn went");
    assert!(state.keys.memos.contains_key(&slot(KEYS_KEPT)), "the last stays");
}

/// A view not drawn for a while lets go of its image: off the GPU (it's
/// in no other view), still in memory; one another view shows stays.
#[test]
fn a_view_no_longer_drawn_lets_go_of_its_image() {
    let (a, b) = (blake3::hash(b"a"), blake3::hash(b"b"));
    let mut state = State::default();
    state.insert_sized((a, 100), copy(100));
    state.insert_sized((b, 100), copy(100));
    state.to_drop.clear();
    let dir = tempfile::tempdir().unwrap();
    let set = Arc::new(card::SetMeta::default());
    let card = Arc::new(card::Card::named("Bolt"));
    let opts = card_render::RenderOptions::default();
    for slot in ["gone", "here", "also here"] {
        draw_key(&mut state, &slot.into(), (&card).into(), (&set).into(), dir.path(), &opts);
    }
    state.keys.make_now();
    state.show("gone".into(), (a, 100));
    state.show("here".into(), (b, 100));
    state.show("also here".into(), (a, 100));
    state.keys.age(&"gone".into(), SLOT_KEPT);
    state.keys.age(&"also here".into(), SLOT_KEPT);
    state.sweep();
    assert!(!state.slots.contains_key("gone") && !state.slots.contains_key("also here"));
    assert_eq!(state.to_drop.len(), 1, "a left the GPU");
    assert!(state.slots.contains_key("here"));
    assert!(state.sized.contains_key(&(a, 100)), "a stays in memory");
    state.to_drop.clear();
    state.sweep();
    assert!(state.to_drop.is_empty(), "at most once a second");
}

#[test]
fn closest_larger_prefers_the_nearest_width_at_or_above() {
    assert_eq!(closest_larger(&[200, 720, 1000], 700), Some(720));
    assert_eq!(closest_larger(&[200, 720], 720), Some(720));
    assert_eq!(closest_larger(&[200, 352], 720), None);
}

#[test]
fn a_full_render_in_memory_shows_at_once_and_as_bgra() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 40);
    let slot: SharedString = "preview:a".into();
    let (image, exact) = state.stand_in(key, 30, &slot);
    let image = image.expect("made from the full render");
    assert!(!exact, "the full render's size, not the size wanted");
    assert_eq!(image.as_bytes(0).unwrap()[..4], [30, 20, 10, 255]);
    assert_eq!(state.slots.get(&slot), Some(&(key, 40)));
    // A new frame's budget: the time the first copy took is the real
    // clock's, which a loaded machine stretches past a frame's.
    state.sync_spent = Duration::ZERO;
    // Wider than the full render: that copy is the one wanted.
    let (_, exact) = state.stand_in(key, 60, &"preview:b".into());
    assert!(exact);
    assert!(state.sized.contains_key(&(key, 60)));
}

#[test]
fn the_sync_budget_stops_making_copies_within_a_frame() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 40);
    // A frame that doesn't end while the test runs, however slowly.
    state.sync_frame = Some(Instant::now() + Duration::from_secs(3600));
    state.sync_spent = SYNC_BUDGET;
    assert_eq!(state.stand_in(key, 30, &"preview:a".into()).0.map(|_| ()), None);
}

#[test]
fn stand_in_prefers_a_larger_copy_then_the_full_render_then_a_smaller_copy() {
    let key = blake3::hash(b"card");
    let mut state = state_with_full(key, 800);
    state.insert_sized((key, 300), copy(300));
    state.insert_sized((key, 1000), copy(1000));
    state.stand_in(key, 720, &"a".into());
    assert_eq!(state.slots[&SharedString::from("a")], (key, 1000));

    state.evict(&(key, 1000));
    state.stand_in(key, 720, &"b".into());
    assert_eq!(state.slots[&SharedString::from("b")], (key, 800), "from the full render");

    let mut state = State::default();
    state.insert_sized((key, 300), copy(300));
    state.stand_in(key, 720, &"c".into());
    assert_eq!(state.slots[&SharedString::from("c")], (key, 300));
}

#[test]
fn a_copy_no_view_shows_leaves_the_gpu_but_stays_in_memory() {
    let (a, b) = (blake3::hash(b"a"), blake3::hash(b"b"));
    let mut state = State::default();
    state.insert_sized((a, 100), copy(100));
    state.insert_sized((b, 100), copy(100));
    state.to_drop.clear();
    state.show("tab".into(), (a, 100));
    state.show("tab".into(), (b, 100));
    assert_eq!(state.to_drop.len(), 1, "a left the GPU");
    assert!(state.sized.contains_key(&(a, 100)), "and is still there to show again");
}

#[test]
fn a_view_waits_then_fades_its_first_image_in_once() {
    let mut state = State::default();
    let slot: SharedString = "preview:a".into();
    let first = state.wait(&slot);
    assert!(state.wait(&slot) >= first, "the same wait");
    let fade = state.arrived(&slot, 100);
    assert!(fade.is_some());
    assert_eq!(state.arrived(&slot, 100), fade, "the same fade while it runs");
    assert!(state.arrived(&"preview:b".into(), 100).is_none(), "no wait, no fade");
}

/// A grid's card drawn at `size`, as the Cards overviews draw it.
fn grid_cell(
    state: &mut State,
    card: &Arc<card::Card>,
    set: &Arc<card::SetMeta>,
    root: &std::path::Path,
    size: (u32, u32),
    slot: &str,
) -> super::cell::Drawn {
    let opts = card_render::RenderOptions::default();
    let view = view(1);
    let cell = super::cell::Cell {
        card: card.into(),
        set: set.into(),
        root,
        opts,
        size,
        turns: 0,
        slot: slot.into(),
        view,
        grid: true,
    };
    state.cell(cell)
}

fn grid_set() -> (tempfile::TempDir, Arc<card::SetMeta>, Vec<Arc<card::Card>>) {
    let dir = tempfile::tempdir().unwrap();
    let set = Arc::new(card::SetMeta::default());
    let cards = (0..60).map(|n| Arc::new(card::Card::named(format!("Card {n}")))).collect();
    (dir, set, cards)
}

/// A grid that is still (just opened) draws its cards at once; one flinging
/// past cards draws none of them, shows their outline at once, and draws
/// the ones it stops at once they have been in view for a moment.
#[test]
fn a_grid_draws_the_cards_it_stops_at_not_those_it_flings_past() {
    use super::cell::DWELL;
    let (dir, set, cards) = grid_set();
    let root = dir.path();
    let mut state = State::default();
    let size = (352, 491);
    let frame = |state: &mut State, rows: std::ops::Range<usize>| -> Vec<super::cell::Drawn> {
        let drawn = rows
            .flat_map(|ix| ix * 6..ix * 6 + 6)
            .map(|ix| grid_cell(state, &cards[ix], &set, root, size, &format!("g:{ix}")));
        let drawn: Vec<_> = drawn.collect();
        state.keys.make_now();
        state.test_clock += Duration::from_millis(16);
        drawn
    };
    // Opened: the first row, then (its keys made) drawn at once.
    frame(&mut state, 0..1);
    let jobs = frame(&mut state, 0..1).into_iter().filter(|drawn| drawn.job.is_some()).count();
    assert_eq!(jobs, 6, "a still grid draws at once");
    assert!(!state.flinging());
    // A fling: the user scrolls, a new row each frame, none drawn.
    for row in 1..6 {
        state.scrolled(view(1));
        frame(&mut state, row..row + 1);
        let drawn = frame(&mut state, row..row + 1);
        assert!(drawn.iter().all(|drawn| drawn.job.is_none()), "row {row} drawn mid-fling");
        assert!(drawn.iter().all(|drawn| matches!(drawn.shown, Shown::Waiting(waited) if waited >= super::HOLD)));
        assert!(drawn.iter().any(|drawn| drawn.dwell.is_some()) || row > 1, "a timer to draw them once they may be");
    }
    assert!(state.flinging());
    // It stops at the last row: drawn once it has been in view for a moment.
    state.test_clock += DWELL;
    let jobs = frame(&mut state, 5..6).into_iter().filter(|drawn| drawn.job.is_some()).count();
    assert_eq!(jobs, 6);
    assert!(!state.flinging());
    // Scrolling slowly, a row at a time: each drawn at once.
    for row in 6..8 {
        state.test_clock += DWELL * 2;
        frame(&mut state, row..row + 1);
        let jobs = frame(&mut state, row..row + 1).into_iter().filter(|drawn| drawn.job.is_some()).count();
        assert_eq!(jobs, 6, "row {row}");
    }
}

/// Mid-fling a card with a thumbnail on disk asks only for that, never to
/// be drawn; one without has nothing asked for until the grid stops.
#[test]
fn mid_fling_only_thumbnails_are_read() {
    let (dir, set, cards) = grid_set();
    let root = dir.path();
    let mut state = State { thumbs: Some(dir.path().join("thumbs")), ..Default::default() };
    let size = (352, 491);
    for row in 0..3 {
        state.scrolled(view(1));
        for (ix, card) in cards.iter().enumerate().skip(row * 6).take(6) {
            grid_cell(&mut state, card, &set, root, size, &format!("g:{ix}"));
        }
        state.keys.make_now();
        state.test_clock += Duration::from_millis(16);
    }
    let drawn = grid_cell(&mut state, &cards[13], &set, root, size, "g:13");
    let job = drawn.job.expect("its thumbnail asked for");
    assert!(job.cached_only && job.grid);
    assert_eq!(job.run().from, super::job::Source::Missed, "no thumbnail: nothing drawn");
}

/// A grid's card is drawn once per ladder width and its thumbnail kept at
/// that width; a window resized makes each card's copy at its exact width
/// from the thumbnail (or one a step or two wider), without drawing it
/// again. One copy of the card stays in memory.
#[test]
fn a_resized_grid_makes_its_copies_from_the_ladder_thumbnails() {
    use super::cell::{bucket, height_of};
    use super::job::Source;
    let (dir, set, cards) = grid_set();
    let root = dir.path();
    let thumbs = dir.path().join("thumbs");
    let mut state = State { thumbs: Some(thumbs.clone()), ..Default::default() };
    let card = &cards[0];
    let draw = |state: &mut State, width: u32| -> Source {
        let size = (width, height_of(width));
        // The grid is still: asked for at once, once its key is made.
        state.test_clock += Duration::from_millis(300);
        let mut job = grid_cell(state, card, &set, root, size, "g:0").job;
        if job.is_none() {
            state.keys.make_now();
            job = grid_cell(state, card, &set, root, size, "g:0").job;
        }
        let job = job.expect("asked for");
        assert_eq!(job.size, size, "a copy at its own width");
        assert_eq!(job.bucket, (bucket(width), height_of(bucket(width))));
        let arrival = job.arrival();
        let made = job.run();
        let source = made.from;
        state.arrive(arrival.with(made));
        grid_cell(state, card, &set, root, size, "g:0");
        source
    };
    let files = || std::fs::read_dir(&thumbs).map_or(0, |entries| entries.count());
    assert_eq!(draw(&mut state, 340), Source::Render);
    assert_eq!(files(), 1, "its thumbnail, at 356");
    assert_eq!(draw(&mut state, 330), Source::Thumbnail, "the same ladder width");
    assert_eq!(draw(&mut state, 300), Source::Thumbnail, "a step narrower: from the wider thumbnail");
    assert_eq!(files(), 1);
    assert_eq!(draw(&mut state, 400), Source::Render, "wider: drawn");
    assert_eq!(files(), 2);
    assert_eq!(state.sized.len(), 1, "one copy of the card in memory");
}

/// A grid's full renders aren't kept in memory, only its copies; a card
/// tab's are.
#[test]
fn a_grids_full_render_is_not_kept_in_memory() {
    let (dir, set, cards) = grid_set();
    let mut state = State { full: Some(store::FullImages::new(FULL_BUDGET)), ..Default::default() };
    let full = Arc::new(RgbaImage::new(744, 1039));
    for (n, grid) in [(0, true), (1, false)] {
        let what = (cards[n].clone(), set.clone(), dir.path().to_path_buf());
        let key = blake3::hash(&[n as u8]);
        let opts = card_render::RenderOptions::default();
        let mut job = state.job(key, opts, (352, 491), what, "s".into(), super::queue::Class::View, None);
        job.grid = grid;
        let made = super::job::Made::fake(RgbaImage::new(352, 491), Some(full.clone()), grid);
        state.arrive(job.arrival().with(made));
    }
    let cache = state.full.as_mut().unwrap();
    assert!(!cache.contains(&blake3::hash(&[0])), "the grid's");
    assert!(cache.contains(&blake3::hash(&[1])), "the card tab's");
}

/// The keys of lent cards (each holds a copy) go once not drawn for a
/// while; those of shared cards once no one holds the card.
#[test]
fn keys_of_lent_cards_not_drawn_and_of_dropped_cards_go() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let set = card::SetMeta::default();
    let opts = card_render::RenderOptions::default();
    let mut state = State::default();
    let lent = card::Card::named("Lent");
    let (kept, dropped) = (Arc::new(card::Card::named("Kept")), Arc::new(card::Card::named("Dropped")));
    draw_key(&mut state, &"lent".into(), (&lent).into(), (&set).into(), root, &opts);
    draw_key(&mut state, &"kept".into(), (&kept).into(), (&set).into(), root, &opts);
    draw_key(&mut state, &"dropped".into(), (&dropped).into(), (&set).into(), root, &opts);
    state.keys.make_now();
    state.keys.sweep(Instant::now(), SLOT_KEPT);
    assert_eq!(state.keys.memos.len(), 3);
    drop(dropped);
    state.keys.age(&"lent".into(), SLOT_KEPT);
    state.keys.age(&"kept".into(), SLOT_KEPT);
    state.keys.sweep(Instant::now(), SLOT_KEPT);
    let left: Vec<&str> = state.keys.memos.keys().map(|slot| slot.as_ref()).collect();
    assert_eq!(left, ["kept"]);
}

/// A grid opened, or its filter changed, draws the cards it shows as soon
/// as their keys are in, however slowly its first frame draws them: cards
/// coming into view without the user scrolling aren't passed in a fling.
#[test]
fn a_grid_opened_or_filtered_draws_its_cards_at_once() {
    let (dir, set, cards) = grid_set();
    let root = dir.path();
    let mut state = State::default();
    let size = (352, 491);
    // A frame drawing cards `from..to`, 2 ms a card (a debug build, a busy
    // row): the jobs it asks for.
    let frame = |state: &mut State, from: usize, to: usize| -> usize {
        let mut jobs = 0;
        for (ix, card) in cards.iter().enumerate().take(to).skip(from) {
            jobs += usize::from(grid_cell(state, card, &set, root, size, &format!("g:{ix}")).job.is_some());
            state.test_clock += Duration::from_millis(2);
        }
        state.keys.make_now();
        state.test_clock += Duration::from_millis(16);
        jobs
    };
    // Opened: the keys asked for, then every card drawn.
    assert_eq!(frame(&mut state, 0, 30), 0, "no key yet");
    assert_eq!(frame(&mut state, 0, 30), 30, "all drawn once their keys are in");
    // The filter changed: other cards in the same place, at once too.
    frame(&mut state, 30, 60);
    assert_eq!(frame(&mut state, 30, 60), 30);
    assert!(!state.flinging());
}
