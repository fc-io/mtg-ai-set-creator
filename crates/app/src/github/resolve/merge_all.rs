//! "✦ Let AI Merge All": the files the AI can merge that aren't settled,
//! asked [`AT_ONCE`] at a time. Each answer goes to its file's preview, to
//! accept, edit or reject like a single "✦ Let AI Merge"; a failure shows
//! on its file and the rest go on. Cancel stops the ones running.

use std::collections::{BTreeSet, VecDeque};

/// How many merges run at once (each is an agent CLI on this computer).
pub(super) const AT_ONCE: usize = 2;

/// A Merge All under way: file indexes waiting, running, and how many
/// there were.
pub(super) struct MergeAll {
    waiting: VecDeque<usize>,
    running: BTreeSet<usize>,
    total: usize,
}

impl MergeAll {
    pub(super) fn new(files: Vec<usize>) -> Self {
        Self { total: files.len(), waiting: files.into(), running: BTreeSet::new() }
    }

    /// The next file to ask about, if fewer than [`AT_ONCE`] are running.
    pub(super) fn next(&mut self) -> Option<usize> {
        if self.running.len() >= AT_ONCE {
            return None;
        }
        let ix = self.waiting.pop_front()?;
        self.running.insert(ix);
        Some(ix)
    }

    /// File `ix` is answered (or was settled another way meanwhile).
    pub(super) fn finished(&mut self, ix: usize) {
        self.running.remove(&ix);
        self.waiting.retain(|waiting| *waiting != ix);
    }

    pub(super) fn running(&self) -> impl Iterator<Item = usize> + '_ {
        self.running.iter().copied()
    }

    pub(super) fn is_done(&self) -> bool {
        self.waiting.is_empty() && self.running.is_empty()
    }

    /// "Merging 2 of 5…": the last file started, of all.
    pub(super) fn label(&self) -> String {
        let started = self.total - self.waiting.len();
        format!("✦ Merging {} of {}…", started.max(1), self.total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_two_at_a_time_in_order() {
        let mut all = MergeAll::new(vec![0, 2, 3, 5]);
        assert_eq!(all.next(), Some(0));
        assert_eq!(all.next(), Some(2));
        assert_eq!(all.next(), None);
        assert_eq!(all.label(), "✦ Merging 2 of 4…");
        all.finished(2);
        assert_eq!(all.next(), Some(3));
        assert_eq!(all.label(), "✦ Merging 3 of 4…");
        // A file settled by hand before its turn leaves the queue.
        all.finished(5);
        all.finished(0);
        assert_eq!(all.next(), None);
        assert!(!all.is_done());
        all.finished(3);
        assert!(all.is_done());
    }
}
