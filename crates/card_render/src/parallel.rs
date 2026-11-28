//! Drawing many cards at once. Every render takes its own font system
//! (`text::fonts`) and the template's caches lock only to look up or
//! insert, so renders on different threads don't wait for each other and
//! give the same pixels as one after another.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many cards to draw at once: one per core, leaving one for the rest
/// of the app (the window, or the thread writing files).
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(1).max(1)
}

/// `f` of each of `items`, in order, on up to `threads` threads. Each
/// thread takes the next item as it finishes one, so a slow card doesn't
/// hold up the others.
pub fn map<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = threads.clamp(1, items.len().max(1));
    if threads == 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let ix = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(ix) else { return };
                    let result = f(item);
                    *results[ix].lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                }
            });
        }
    });
    results.into_iter().map(|r| r.into_inner().unwrap_or_else(|e| e.into_inner()).expect("every item done")).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use card::{Card, SetMeta};

    use crate::{RenderOptions, render_with, template::Template};

    #[test]
    fn map_keeps_the_order() {
        let items: Vec<u32> = (0..50).collect();
        assert_eq!(super::map(&items, 7, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(super::map(&[] as &[u32], 4, |n| *n).is_empty());
    }

    fn card(name: &str, rules: &str, frame: &str) -> Card {
        Card::from_toml(&format!(
            "name = \"{name}\"\nmana_cost = \"{{2}}{{G}}\"\ntype_line = \"Creature — Elf\"\n\
             rules_text = \"{rules}\"\nflavor_text = \"Old roots.\"\npower = \"2\"\ntoughness = \"3\"\n\
             frame = \"{frame}\"\nrarity = \"rare\"\nartist = \"Someone\"\n"
        ))
        .unwrap()
    }

    /// The same cards drawn on many threads at once and one after another
    /// are the same bytes, each time.
    #[test]
    fn parallel_renders_are_the_same_bytes_as_serial() {
        let set = SetMeta { name: "Test".into(), code: "TST".into(), ..Default::default() };
        let template = Template::builtin();
        let cards: Vec<Card> = (0..12)
            .map(|i| {
                let frame = ["green", "blue", "red", "black", "white", "artifact"][i % 6];
                card(&format!("Card {i}"), &format!("Flying, trample. {{T}}: Add {{G}}. Draw {i} cards."), frame)
            })
            .collect();
        let opts = RenderOptions::default();
        let draw = |card: &Card| render_with(card, &set, Path::new("."), &template, &opts).unwrap().into_raw();
        let serial: Vec<Vec<u8>> = cards.iter().map(draw).collect();
        for _ in 0..2 {
            let parallel = super::map(&cards, 6, draw);
            for (i, (a, b)) in serial.iter().zip(&parallel).enumerate() {
                assert!(a == b, "card {i} differs when drawn in parallel");
            }
        }
    }
}
