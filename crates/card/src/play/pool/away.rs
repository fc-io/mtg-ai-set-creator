//! A big set's cards let go of on a thread of their own: freeing a Legacy
//! format's ~100,000 cards takes a good part of a second, which a view that
//! drops the last hold on a pool (its tab closed, a pool read again) must
//! not spend on the UI thread. So for what is made of a set's cards (its
//! rows of a filter index, `crate::filter_index`). Fewer than [`AWAY_FROM`]
//! cards are freed where they are dropped.

use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

/// The fewest cards of a set that are freed on the thread of their own.
pub(crate) const AWAY_FROM: usize = 64;

/// What is freed, and of how many cards it was made.
type Freed = (usize, Box<dyn Send>);

/// What frees them, started the first time something is sent; `None` when
/// no thread could be started (it is freed where it is dropped).
static FREER: OnceLock<Option<std::sync::Mutex<Sender<Freed>>>> = OnceLock::new();

#[cfg(test)]
/// Tests only: of how many cards each thing the thread of their own freed
/// was made, in the order freed.
pub(crate) static AWAY: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Lets go of what was made of `cards` cards, `value`: on the thread of
/// their own when there are many.
pub(crate) fn free<T: Send + 'static>(cards: usize, value: T) {
    if cards < AWAY_FROM {
        return;
    }
    let freer = FREER.get_or_init(|| {
        let (send, take) = channel::<Freed>();
        let started = std::thread::Builder::new().name("pool-free".into()).spawn(move || {
            for (cards, value) in take {
                drop(value);
                #[cfg(test)]
                AWAY.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(cards);
                let _ = cards;
            }
        });
        started.ok().map(|_| std::sync::Mutex::new(send))
    });
    if let Some(send) = freer
        && let Ok(send) = send.lock()
    {
        // Sent, or freed here when the thread is gone.
        let _ = send.send((cards, Box::new(value)));
    }
}
