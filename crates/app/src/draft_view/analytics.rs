//! Set analytics: what the set's saved drafts say of its cards, and the
//! Balance test ([`super::batch`]), which needs none. Every card named
//! opens in an editor.
//!
//! A draft that can't be read stops this page's rankings and the Pick
//! order's ([`Unread`]): neither ranks on a sample smaller than it looks.
use super::review::{SOURCES, rank_figures, shown_filter};
use super::{pages::*, *};
use ranking::Row;

/// Why the set's drafts aren't ranked.
pub(super) struct Unread {
    /// Each file that can't be read, and why.
    files: Vec<String>,
}

impl Unread {
    /// What stopped [`store::load`] with `err`.
    pub(super) fn of(root: &Path, err: &anyhow::Error) -> Self {
        let mut files: Vec<String> = store::unreadable(root)
            .into_iter()
            .map(|(name, why)| {
                let when = stamp(name.trim_end_matches(".json"));
                let when = if name.starts_with(&when) { String::new() } else { format!(" ({when})") };
                format!("drafts/{name}{when}: {}", why.root_cause())
            })
            .collect();
        if files.is_empty() {
            files.push(format!("drafts/: {}", err.root_cause()));
        }
        Self { files }
    }

    #[cfg(test)]
    pub(super) fn said(&self) -> &[String] {
        &self.files
    }
}

impl DraftView {
    /// The set's cards in `filter`'s pick order, worked out once for the
    /// history as it is.
    pub(super) fn ranked(&self, filter: Filter) -> std::rc::Rc<Vec<Row>> {
        self.order.ranks(filter, || ranking::rank(&self.history, filter))
    }

    /// The card a row ranks, as the drafts dealt it.
    pub(super) fn row_card(&self, r: &Row) -> &card::Card {
        self.legacy.card(&self.history[r.draft_index].deal, &r.stem)
    }

    pub(super) fn row_name(&self, r: &Row) -> String {
        crate::card_names::locale(&self.set).full_name(self.row_card(r))
    }

    /// Opens the set's card `stem` in an editor.
    pub(super) fn open_card(&mut self, stem: &str, cx: &mut Context<Self>) -> Result<()> {
        let path = card::card_ids::card_path(&self.root, stem)
            .ok_or_else(|| anyhow::anyhow!("Card no longer in this set."))?;
        cx.emit(DraftEvent::Open(path));
        Ok(())
    }

    /// A card's name, which opens it.
    pub(super) fn card_link(
        &self,
        id: impl Into<ElementId>,
        name: String,
        stem: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let stem = stem.to_owned();
        button(cx, id, name, false, move |v, cx| v.open_card(&stem, cx)).test_support().into_any_element()
    }

    /// Whose picks count, on both pages.
    pub(super) fn source_switch(&self, cx: &Context<Self>) -> Div {
        let filter = shown_filter(self.filter);
        row().children(SOURCES.into_iter().enumerate().map(|(i, (f, label))| {
            button(cx, ("filter", i), label, filter == f, move |v, _| {
                v.filter = f;
                v.order.show_top();
                Ok(())
            })
            .test_support()
        }))
    }

    /// Which drafts can't be read, in place of a ranking.
    pub(super) fn unread_panel(&self, cx: &Context<Self>) -> Option<Div> {
        let unread = self.unread.as_ref()?;
        let title = match unread.files.len() {
            1 => "A saved draft can’t be read".to_owned(),
            n => format!("{n} saved drafts can’t be read"),
        };
        let files = unread.files.iter().enumerate().map(|(i, file)| {
            div().id(("unread-draft", i)).text_color(theme::colors(cx).error).child(file.clone()).test_support()
        });
        Some(panel(cx).child(heading(title)).children(files).child(note(
            "Nothing is ranked meanwhile: an order without these picks would look complete. Restore the file from the \
             set’s history or move it out of drafts/, and the ranking is back. A draft saved by a newer version of \
             the app needs that version.",
            cx,
        )))
    }

    pub(super) fn analytics(&self, cx: &Context<Self>) -> Div {
        let page = stack().gap_3().child(ui::page_heading("Set analytics", self.set.name.clone(), cx));
        if let Some(unread) = self.unread_panel(cx) {
            return page.child(unread).child(self.batch_panel(cx));
        }
        let filter = shown_filter(self.filter);
        let ranked = self.ranked(filter);
        let page = page
            .child(self.source_switch(cx))
            .child(self.top_colors(filter, cx))
            .child(self.batch_panel(cx))
            .child(self.designer_insights(&ranked, cx));
        if ranked.is_empty() {
            return page.child(note("Sealed contributes deck colors but has no pick comparisons.", cx));
        }
        let mut rows: Vec<&Row> = ranked.iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.built - r.played));
        let rows = rows.into_iter().enumerate().map(|(i, r)| {
            let name = format!("{}. {}{}", i + 1, self.row_name(r), if r.provisional { " *" } else { "" });
            row().child(self.card_link(("rank", i), name, &r.stem, cx)).child(note(rank_figures(r, filter), cx))
        });
        page.child(heading("Most often left in the sideboard"))
            .child(note(super::pick_order::SAMPLE, cx))
            .children(rows)
    }

    /// The colors of the finished decks of `filter`'s drafters.
    fn top_colors(&self, filter: Filter, cx: &Context<Self>) -> Div {
        let mut colors = std::collections::BTreeMap::<String, usize>::new();
        for d in self.history.iter().filter(|d| d.complete() && !d.excluded) {
            for b in (0..d.seats()).filter_map(|s| d.latest(s)) {
                if !matches!(
                    (&b.source, filter),
                    (Source::Human, Filter::Human | Filter::Both) | (Source::Llm(_), Filter::Llm | Filter::Both)
                ) {
                    continue;
                }
                let key = draft::insights::colors(d, &b.main, 1);
                *colors.entry(if key.is_empty() { "Colorless".into() } else { key }).or_default() += 1;
            }
        }
        let el = panel(cx).child(heading("Top colors by finished deck"));
        if colors.is_empty() {
            return el.child(note("No finished decks for this group yet.", cx));
        }
        el.child(colors.into_iter().map(|(s, n)| format!("{s}  {n}")).collect::<Vec<_>>().join("   ·   "))
    }
}
