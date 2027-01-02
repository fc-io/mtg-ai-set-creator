//! Making card images before a view asks for them, so it shows them in its
//! first frame: [`warm`] queues a set's cards when it opens, and [`prefetch`]
//! makes one card's copy at a view's size when the pointer is over a link
//! to it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use card::{Card, SetMeta};
use card_render::RenderOptions;
use futures::StreamExt as _;
use gpui_kit::*;

use super::cell::{bucket, height_of};
use super::queue::{Class, Spec};
use super::{CardImages, FULL_BUDGET, Shared, draw, keys, log, options_for, pixel_size, store, thumbs};

/// At most this many cards are warmed, in file order.
pub(super) const WARM_CAP: usize = 1000;

/// Starts making the copy of side `face` of `card` at `width` points, as a
/// view that width would ask for, unless memory has it or it's on its way.
/// Cheap enough to call on every hover: its key is made off the UI thread.
pub fn prefetch<'a>(
    card: impl Into<Shared<'a, Card>>,
    set: impl Into<Shared<'a, SetMeta>>,
    root: &Path,
    width: Pixels,
    face: usize,
    scale_factor: f32,
    cx: &mut App,
) {
    let (pw, ph, _) = pixel_size(width, scale_factor);
    let opts = RenderOptions { face, ..options_for(pw) };
    let Some(images) = cx.try_global::<CardImages>() else {
        return;
    };
    // The pointer over cards a grid flings under it: nothing to open.
    if images.0.borrow().flinging() {
        return;
    }
    let (card, set, root) = (card.into().to_arc(), set.into().to_arc(), root.to_path_buf());
    cx.spawn(async move |cx| {
        let key = keys::key_of(cx, card.clone(), set.clone(), root.clone(), opts.clone()).await;
        cx.update(|cx| {
            let Some(images) = cx.try_global::<CardImages>() else {
                return;
            };
            let job = {
                let mut state = images.0.borrow_mut();
                let wanted = (key, pw);
                if state.sized.contains_key(&wanted)
                    || state.pending.contains(&wanted)
                    || state.failed.contains_key(&key)
                {
                    return;
                }
                state.pending.insert(wanted);
                let slot = format!("prefetch:{}", card.name).into();
                state.job(key, opts, (pw, ph), (card, set, root), slot, Class::Prefetch, None)
            };
            job.spawn(cx);
        });
    })
    .detach();
}

/// Marks [`ahead`]'s jobs in the queue, apart from [`warm`]'s.
const AHEAD: u64 = 1 << 63;

/// Makes, in the background, the copies a grid shows next: `cards`, the
/// rows past those it draws in the way it scrolls, `width` points wide,
/// so they're in memory (from their thumbnails, mostly) when they come
/// into view. What's left of the last call's goes: the grid scrolled on.
/// Behind every view's own card in the queue, and never on the last
/// worker ([`super::queue`]).
pub fn ahead(cards: Vec<(Arc<Card>, Arc<SetMeta>, PathBuf)>, width: Pixels, scale_factor: f32, cx: &mut App) {
    let Some(images) = cx.try_global::<CardImages>() else {
        return;
    };
    let group = {
        let mut state = images.0.borrow_mut();
        if let Some(queue) = &state.queue {
            queue.cancel_group(AHEAD | state.ahead_generation);
        }
        // Asked again: not again until these came mid-fling too.
        state.ahead_flung = false;
        state.ahead_generation += 1;
        AHEAD | state.ahead_generation
    };
    if cards.is_empty() {
        return;
    }
    let (pw, ph, _) = pixel_size(width, scale_factor);
    let (cw, ch) = (bucket(pw), height_of(bucket(pw)));
    let opts = options_for(cw);
    cx.spawn(async move |cx| {
        let key_opts = opts.clone();
        let keyed = cx.background_spawn(async move { key_all(cards, &key_opts) }).await;
        cx.update(|cx| {
            let Some(images) = cx.try_global::<CardImages>() else {
                return;
            };
            let jobs: Vec<super::Job> = {
                let mut state = images.0.borrow_mut();
                if AHEAD | state.ahead_generation != group {
                    return;
                }
                // Mid-fling only their thumbnails, if there are any; drawn
                // once the grid is still ([`ahead_again`]).
                let flinging = state.flinging();
                state.ahead_flung = flinging;
                let cached = state.thumbs.is_some() && thumbs::kept(cw);
                let wanted: Vec<_> = keyed
                    .into_iter()
                    .filter(|(_, key)| {
                        let wanted = (*key, pw);
                        !state.sized.contains_key(&wanted)
                            && !state.pending.contains(&wanted)
                            && !state.failed.contains_key(key)
                            && (!flinging || cached && !state.missed.contains(&wanted))
                    })
                    .collect();
                wanted
                    .into_iter()
                    .map(|(what, key)| {
                        let slot = "ahead".into();
                        let mut job = state.job(key, opts.clone(), (pw, ph), what, slot, Class::Background, None);
                        job.ahead = true;
                        job.group = group;
                        job.grid = true;
                        job.cached_only = flinging;
                        job.bucket = (cw, ch);
                        job
                    })
                    .collect()
            };
            for job in jobs {
                job.spawn(cx);
            }
        });
    })
    .detach();
}

/// Whether a grid that didn't scroll to another row should ask [`ahead`]
/// again: its last rows ahead came while it flung, and it is still now.
pub fn ahead_again(cx: &App) -> bool {
    cx.try_global::<CardImages>().is_some_and(|images| {
        let state = images.0.borrow();
        state.ahead_flung && !state.flinging()
    })
}

type Ahead = (Arc<Card>, Arc<SetMeta>, PathBuf);

/// Each card's key at `opts`, each set's files and metadata looked at once.
fn key_all(cards: Vec<Ahead>, opts: &RenderOptions) -> Vec<(Ahead, blake3::Hash)> {
    let mut sets: std::collections::HashMap<(PathBuf, usize), (card_render::KeyFiles, card_render::SetKey)> =
        Default::default();
    cards
        .into_iter()
        .map(|(card, set, root)| {
            let (files, set_key) = sets
                .entry((root.clone(), Arc::as_ptr(&set) as usize))
                .or_insert_with(|| (card_render::KeyFiles::new(&root), card_render::set_key(&set)));
            let key = card_render::cache_key_with(&card, &set, *set_key, files, opts);
            ((card, set, root), key)
        })
        .collect()
}

/// [`prefetch`] of the card in the file at `path`, if it parses.
pub fn prefetch_file(path: &Path, set: &SetMeta, root: &Path, width: Pixels, scale_factor: f32, cx: &mut App) {
    let Some(card) = std::fs::read_to_string(path).ok().and_then(|text| Card::from_toml(&text).ok()) else {
        return;
    };
    prefetch(&card, set, root, width, 0, scale_factor, cx);
}

/// Goes through the set at `root` in the background, for cards shown
/// `width` points wide: queues every card at background priority
/// ([`super::queue`], several drawn at once, behind what views ask for),
/// drawing those the disk cache doesn't have yet and loading renders into
/// memory while there is room (a quarter of the budget is left for what
/// views ask for), so a card opened or scrolled to later shows at once.
/// Opening another set drops what's left of it.
pub fn warm(root: PathBuf, set: SetMeta, width: Pixels, scale_factor: f32, cx: &mut App) {
    let Some(images) = cx.try_global::<CardImages>() else {
        return;
    };
    let (generation, disk, log_on, queue) = {
        let mut state = images.0.borrow_mut();
        if let Some(queue) = &state.queue {
            queue.cancel_group(state.warm_generation);
        }
        state.warm_generation += 1;
        (state.warm_generation, state.disk.clone(), state.log, state.queue.clone())
    };
    let Some(queue) = queue else {
        return;
    };
    let (pw, _, _) = pixel_size(width, scale_factor);
    let opts = options_for(pw);
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let started = Instant::now();
        let (read_root, read_set, read_opts) = (root.clone(), set.clone(), opts.clone());
        // Their keys too: the first loads and fingerprints the template,
        // tens of milliseconds the window shouldn't wait for as it opens.
        let cards = executor
            .spawn_with_priority(Priority::Low, async move { keyed_cards(&read_root, &read_set, &read_opts) })
            .await;
        // Whether memory has room for more: renders on disk are loaded
        // only while it has.
        let room = Arc::new(AtomicBool::new(true));
        let (send, mut made) = futures::channel::mpsc::unbounded();
        let queued = cx.update(|cx| {
            let images = cx.try_global::<CardImages>()?;
            let mut state = images.0.borrow_mut();
            if state.warm_generation != generation {
                return None;
            }
            let (w, h) = opts.size();
            let full = state.full.as_mut()?;
            room.store(full.has_room(w as usize * h as usize * 4, FULL_BUDGET / 4), Ordering::Relaxed);
            let mut queued = 0;
            for (card, key) in &cards {
                let key = *key;
                if full.contains(&key) {
                    continue;
                }
                let (card, set, root, opts, disk) =
                    (card.clone(), set.clone(), root.clone(), opts.clone(), disk.clone());
                let (send, room) = (send.clone(), room.clone());
                let spec = Spec { class: Class::Background, key: Some(key), heavy: opts.scale >= 2, group: generation };
                queue.push(spec, None, move || {
                    let load = room.load(Ordering::Relaxed);
                    let _ = send.unbounded_send((key, warm_one(&card, &set, &root, &opts, disk.as_deref(), key, load)));
                });
                queued += 1;
            }
            Some(queued)
        });
        drop(send);
        let Some(queued) = queued else {
            return;
        };
        if log_on {
            log(format_args!("warming {} cards: {queued} queued", cards.len()));
        }
        // Each card as it's done; the stream ends when the last job ran or
        // was dropped (another set opened, or a view drew that card).
        let (mut drawn, mut loaded) = (0, 0);
        while let Some((key, warmed)) = made.next().await {
            drawn += warmed.drawn as usize;
            let Some(full) = warmed.full else { continue };
            let kept = cx.update(|cx| {
                let images = cx.try_global::<CardImages>()?;
                let mut state = images.0.borrow_mut();
                let cache = state.full.as_mut()?;
                let (w, h) = opts.size();
                let bytes = w as usize * h as usize * 4;
                if !cache.has_room(bytes, FULL_BUDGET / 4) {
                    room.store(false, Ordering::Relaxed);
                    return None;
                }
                cache.insert(key, Arc::new(full));
                room.store(cache.has_room(bytes, FULL_BUDGET / 4), Ordering::Relaxed);
                Some(())
            });
            loaded += kept.is_some() as usize;
        }
        if log_on {
            log(format_args!(
                "warmed {} cards in {} ms: {drawn} drawn, {loaded} loaded into memory",
                cards.len(),
                started.elapsed().as_millis()
            ));
        }
    })
    .detach();
}

/// The cards [`warm`] goes through ([`warm_order`]) that parse, each with
/// its image's key at `opts`, as a view asks for it.
fn keyed_cards(root: &Path, set: &SetMeta, opts: &RenderOptions) -> Vec<(Card, blake3::Hash)> {
    let set_key = card_render::set_key(set);
    let mut files = card_render::KeyFiles::new(root);
    warm_order(card::project::card_files(root), WARM_CAP)
        .into_iter()
        .filter_map(|path| std::fs::read_to_string(&path).ok())
        .filter_map(|text| Card::from_toml(&text).ok())
        .map(|card| {
            let key = card_render::cache_key_with(&card, set, set_key, &mut files, opts);
            (card, key)
        })
        .collect()
}

/// The card files [`warm`] goes through: the first `cap`, in file order.
pub(super) fn warm_order(mut paths: Vec<PathBuf>, cap: usize) -> Vec<PathBuf> {
    paths.sort();
    paths.truncate(cap);
    paths
}

struct Warmed {
    drawn: bool,
    full: Option<image::RgbaImage>,
}

/// Makes sure the disk cache has `card`; returns its render if `load`.
fn warm_one(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    opts: &RenderOptions,
    disk: Option<&Path>,
    key: blake3::Hash,
    load: bool,
) -> Warmed {
    let on_disk = disk.is_some_and(|dir| store::on_disk(dir, &key));
    if on_disk {
        let full = if load { disk.and_then(|dir| store::load_disk(dir, &key, opts.size())) } else { None };
        return Warmed { drawn: false, full };
    }
    let image = match draw(card, set, root, opts) {
        Ok(image) => image,
        Err(err) => {
            eprintln!("card image {}: could not draw the card: {err:#}", card.name);
            return Warmed { drawn: false, full: None };
        }
    };
    if let Some(dir) = disk
        && let Err(err) = store::save_disk(dir, &key, &image)
    {
        eprintln!("card image cache: {err:#}");
    }
    Warmed { drawn: true, full: load.then_some(image) }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{keyed_cards, warm_order};

    /// What warm queues is keyed as a view of the card at that size asks.
    #[test]
    fn warm_keys_each_card_as_a_view_does() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir(root.join("card")).unwrap();
        for name in ["beta", "alpha"] {
            std::fs::write(
                root.join(format!("card/{name}.toml")),
                format!("name = \"{name}\"\ntype_line = \"Creature\"\n"),
            )
            .unwrap();
        }
        std::fs::write(root.join("card/broken.toml"), "name = ").unwrap();
        let set = card::project::load_set(root).unwrap();
        let opts = super::options_for(720);
        let keyed = keyed_cards(root, &set, &opts);
        let names: Vec<&str> = keyed.iter().map(|(card, _)| card.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"]);
        for (card, key) in &keyed {
            assert_eq!(*key, card_render::cache_key(card, &set, root, &opts));
        }
        assert_ne!(keyed[0].1, keyed[1].1);
    }

    #[test]
    fn warm_goes_through_files_in_order_up_to_the_cap() {
        let paths = ["c.toml", "a.toml", "b.toml"].map(PathBuf::from).to_vec();
        assert_eq!(warm_order(paths.clone(), 2), ["a.toml", "b.toml"].map(PathBuf::from).to_vec());
        assert_eq!(warm_order(paths, 10).len(), 3);
    }
}
