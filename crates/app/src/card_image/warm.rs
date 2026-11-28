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

use super::queue::{Class, Spec};
use super::{CardImages, FULL_BUDGET, Job, draw, log, options_for, pixel_size, store};

/// At most this many cards are warmed, in file order.
pub(super) const WARM_CAP: usize = 1000;

/// Starts making the copy of side `face` of `card` at `width` points, as a
/// view that width would ask for, unless memory has it or it's on its way.
/// Cheap enough to call on every hover.
pub fn prefetch(card: &Card, set: &SetMeta, root: &Path, width: Pixels, face: usize, scale_factor: f32, cx: &mut App) {
    let (pw, ph, _) = pixel_size(width, scale_factor);
    let opts = RenderOptions { face, ..options_for(pw) };
    let key = card_render::cache_key(card, set, root, &opts);
    let Some(images) = cx.try_global::<CardImages>() else {
        return;
    };
    let job = {
        let mut state = images.0.borrow_mut();
        let wanted = (key, pw);
        if state.sized.contains_key(&wanted) || state.pending.contains(&wanted) || state.failed.contains_key(&key) {
            return;
        }
        state.pending.insert(wanted);
        Job {
            key,
            opts,
            size: (pw, ph),
            card: card.clone(),
            set: set.clone(),
            root: root.to_path_buf(),
            full: state.full.as_mut().and_then(|full| full.get(&key)),
            disk: state.disk.clone(),
            slot: format!("prefetch:{}", card.name).into(),
            log: state.log,
            class: super::queue::Class::Prefetch,
        }
    };
    job.spawn(cx);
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
        let read_root = root.clone();
        let cards = executor
            .spawn_with_priority(Priority::Low, async move {
                warm_order(card::project::card_files(&read_root), WARM_CAP)
                    .into_iter()
                    .filter_map(|path| std::fs::read_to_string(&path).ok())
                    .filter_map(|text| Card::from_toml(&text).ok())
                    .collect::<Vec<_>>()
            })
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
            for card in &cards {
                let key = card_render::cache_key(card, &set, &root, &opts);
                if full.contains(&key) {
                    continue;
                }
                let (card, set, root, opts, disk) =
                    (card.clone(), set.clone(), root.clone(), opts.clone(), disk.clone());
                let (send, room) = (send.clone(), room.clone());
                let spec = Spec { class: Class::Background, key: Some(key), heavy: opts.scale >= 2, group: generation };
                queue.push(spec, move || {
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
    if let Some(dir) = disk {
        if let Err(err) = store::save_disk(dir, &key, &image) {
            eprintln!("card image cache: {err:#}");
        }
    }
    Warmed { drawn: true, full: load.then_some(image) }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::warm_order;

    #[test]
    fn warm_goes_through_files_in_order_up_to_the_cap() {
        let paths = ["c.toml", "a.toml", "b.toml"].map(PathBuf::from).to_vec();
        assert_eq!(warm_order(paths.clone(), 2), ["a.toml", "b.toml"].map(PathBuf::from).to_vec());
        assert_eq!(warm_order(paths, 10).len(), 3);
    }
}
