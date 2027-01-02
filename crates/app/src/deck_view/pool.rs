//! Where a deck builder's cards come from: its collection's shared pool
//! (`crate::shared_pool`), taken whole once read, with the other sets its
//! deck names read here, and what is made of them for every open deck of
//! the collection ([`super::indexes`]).

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

use super::{DeckView, Look, indexes};
use crate::shared_pool::{self, SharedPool};

impl DeckView {
    /// Its collection's shared pool: asked for the first time its cards
    /// are, then the same until the deck is another collection's.
    fn shared_pool(&mut self, cx: &mut Context<Self>) -> Entity<SharedPool> {
        let folder = self.key().and_then(|key| card::play::split_key(key)).map(|(folder, _)| folder.to_owned());
        let folder = folder.unwrap_or_default();
        if let Some((shared, _)) = &self.shared
            && shared.read(cx).folder() == folder
        {
            return shared.clone();
        }
        let shared = shared_pool::of(&self.library, &folder, cx);
        let observed = cx.observe(&shared, |this, shared, cx| {
            let shared = shared.read(cx);
            let Some(pool) = shared.complete().filter(|_| !shared.busy()) else { return };
            if std::mem::take(&mut this.waiting) || this.base.as_ref().is_none_or(|base| !Arc::ptr_eq(base, pool)) {
                this.take_pool(cx);
            }
        });
        self.shared = Some((shared.clone(), observed));
        shared
    }

    /// Whether the pool has the sets the deck draws on, and no others.
    pub(super) fn pool_is_wanted(&self) -> bool {
        let mut have = self.pool.codes().to_vec();
        have.sort();
        have == self.wanted_codes()
    }

    /// Reads the pool again: its collection's shared pool looks for changed
    /// cards (unless a read of it is under way, or the view has no pool
    /// yet), and once it is done the view takes it ([`Self::take_pool`]).
    pub(crate) fn load_pool(&mut self, cx: &mut Context<Self>) {
        if self.open.is_none() {
            return;
        }
        let shared = self.shared_pool(cx);
        if self.pool_loaded {
            shared.update(cx, |shared, cx| shared.refresh(cx));
        }
        let ready = shared.read(cx).complete().is_some() && !shared.read(cx).busy();
        match ready {
            true => self.take_pool(cx),
            false => self.waiting = true,
        }
    }

    /// Takes its collection's shared pool as it is, whole, off the main
    /// thread: the other sets its deck names read again if they changed,
    /// and what is made of the whole (made once for every deck of it).
    fn take_pool(&mut self, cx: &mut Context<Self>) {
        let shared = self.shared_pool(cx);
        let (base, shared_looks) = {
            let shared = shared.read(cx);
            let Some(base) = shared.complete().cloned() else { return };
            (base, shared.looks().clone())
        };
        self.base = Some(base.clone());
        let present = self.library.sets().0;
        let source_format = self.collection.as_ref().map(|collection| collection.format.clone());
        let codes = self.wanted_codes();
        let format = self.collection.as_ref().map(|collection| collection.format.sets.clone());
        let had = self.extras.clone();
        let task = cx.background_spawn(async move {
            let sets = present.for_format(source_format.as_ref());
            let format_sets = format.as_deref().unwrap_or_default();
            let named: Vec<String> = codes.iter().filter(|code| !format_sets.contains(code)).cloned().collect();
            let extras = match had.codes() == named && !had.is_stale(&sets) {
                true => had,
                false => Arc::new(had.reload(&sets, &named)),
            };
            let pool = if named.is_empty() { base } else { Arc::new(base.with(&extras)) };
            let mut looks: HashMap<String, Look> = HashMap::new();
            for (code, root) in sets.roots_of(&codes) {
                let meta = match shared_looks.get(&code).filter(|(at, _)| *at == root) {
                    Some((_, meta)) => (**meta).clone(),
                    None => card::project::load_set(&root).unwrap_or_default(),
                };
                looks.insert(code, Look { root, meta });
            }
            let made = indexes::of(&pool, &looks, format.as_deref());
            (pool, extras, looks, made, sets)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, extras, looks, made, sets) = task.await;
            this.update(cx, |this, cx| {
                this.sets = sets;
                let old = (
                    std::mem::replace(&mut this.pool, pool),
                    std::mem::replace(&mut this.catalog, made.catalog.clone()),
                    std::mem::replace(&mut this.names, made.names.clone()),
                    std::mem::replace(&mut this.basic_lands, made.basics.clone()),
                );
                // What the last hold on goes off the UI thread.
                cx.background_spawn(async move { drop(old) }).detach();
                this.extras = extras;
                this.looks = looks;
                (0..5).for_each(|index| this.roll_land(index));
                this.pool_loaded = true;
                this.loading = None;
                this.find_again(cx);
                cx.notify();
            })
            .ok();
        }));
    }
}
