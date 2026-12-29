//! The Draft Lobby: everything a new event needs on one page, and the
//! set's unfinished events to go on with. Top to bottom: the set, the
//! format, where its packs come from, the deal, who drafts against you
//! ([`super::setup`]) or what weights Arena's offers ([`super::arena`]),
//! then Start, or why it can't ([`super::blocked`]).
//!
//! A lobby belongs to one set. In a pane that set is given and there is
//! nothing to pick; Play Mode's own window drafts in one set at a time, so
//! there the page has its picker.
use super::pages::{button, heading, note, panel, row, stack, stamp};
use super::*;
use card::draft::supply::ALL_RUNS;
use card::draft::why::PACK_SIZES;
use gpui_kit::prelude::FluentBuilder as _;

/// The formats: each one's title, and what it is.
pub(super) const FORMATS: [(Format, &str, &str); 3] = [
    (Format::Booster, "Booster draft", "You and seven bots, three packs each"),
    (Format::Sealed, "Sealed", "Six boosters, build alone"),
    (Format::Arena, "Arena", "One of three cards, 45 times"),
];

/// A format's title, as the lobby names it.
pub(super) fn title(format: Format) -> &'static str {
    FORMATS.iter().find(|(f, _, _)| *f == format).map_or("", |(_, title, _)| title)
}

/// How wide the page grows.
const WIDTH: f32 = 960.;

/// A row's name, before its choices.
pub(super) fn label(text: &'static str) -> Div {
    div().flex_none().w(pt(96.)).child(text)
}

/// What opening a saved event leads to.
pub(super) fn open_label(d: &Draft) -> &'static str {
    match (d.revealed, d.complete()) {
        (true, _) => "Review",
        (_, true) => "Build deck",
        _ => "Resume",
    }
}

impl DraftView {
    /// `format` chosen: the lobby on it. In the lobby the set, the boosters
    /// and the opponents stay as they were picked.
    pub(super) fn choose_format(&mut self, format: Format, cx: &mut Context<Self>) {
        if self.page != Page::Lobby {
            self.format = format;
            self.navigate(Page::Lobby);
        } else if self.format != format {
            self.format = format;
            // An event still being dealt was of the other format.
            self.epoch += 1;
            self.notice.clear();
            if self.limited().is_some() {
                self.deal_anew();
            }
        }
        cx.notify();
    }

    /// Packs of their own from what is selected; after Same packs, which
    /// have no source, from the set's.
    fn deal_anew(&mut self) {
        if self.selected.is_none() {
            self.selected = self.sources.first().cloned();
        }
        self.prepare(self.new_seed());
    }

    pub(super) fn lobby_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let set = if self.limited().is_some() { self.set.name.clone() } else { "No set yet".into() };
        let mut page = stack().gap_3().max_w(pt(WIDTH)).child(ui::page_heading("Draft Lobby", set, cx));
        for problem in self.play.error.iter().chain(&self.play.problems) {
            page = page.child(note(problem.clone(), cx));
        }
        if !self.in_pane() {
            page = page.child(self.set_picker(cx));
        }
        page = page.child(self.format_cards(cx));
        if self.limited().is_none() {
            return page
                .child(self.no_set(cx))
                .child(self.blocked_start("Can’t start yet: there is no set to play.", cx));
        }
        page = page.children(self.boosters_row(cx)).children(self.sizes_row(cx));
        page = match &self.preview {
            Some(deal) => self.ready(page, deal, cx),
            None => page.child(self.blocked_page(cx)),
        };
        page.children(self.go_on_with(window, cx))
            .when(self.preview.is_some() && self.format == Format::Booster && self.selected.is_some(), |el| {
                el.child(self.batch_panel(cx))
            })
    }

    fn format_cards(&self, cx: &Context<Self>) -> Div {
        let c = theme::colors(cx);
        row().items_stretch().gap_3().children(FORMATS.into_iter().enumerate().map(|(i, (format, title, caption))| {
            let chosen = self.format == format;
            panel(cx)
                .id(("format", i))
                .flex_1()
                .min_w(pt(180.))
                .gap_1()
                .cursor_pointer()
                .hover(|el| el.border_color(c.text_accent))
                .when(chosen, |el| {
                    el.border_color(c.border_focused).bg(c.ghost_element_selected).text_color(c.text_accent)
                })
                .child(heading(title))
                .child(note(caption, cx))
                .on_click(cx.listener(move |v, _, _, cx| v.choose_format(format, cx)))
                .test_support()
        }))
    }

    /// Whether every print run is dealt as one pile.
    fn is_pile(&self) -> bool {
        matches!(&self.selected, Some((name, false)) if name == ALL_RUNS)
    }

    /// The booster files, when there is a choice. One is used without
    /// asking, unless it can't be: then all the print runs may have been
    /// chosen in its place.
    fn boosters_row(&self, cx: &Context<Self>) -> Option<Div> {
        let boosters: Vec<&String> = self.sources.iter().filter(|s| s.1).map(|s| &s.0).collect();
        let pile = self.is_pile();
        if boosters.len() < 2 && (!pile || boosters.is_empty()) {
            return None;
        }
        let mut choices = row().child(label("Boosters"));
        for (i, name) in boosters.into_iter().enumerate() {
            // The booster file itself, not its place in a list that may change.
            let source = (name.clone(), true);
            let active = self.selected.as_ref() == Some(&source);
            choices = choices.child(
                button(cx, ("source", i), name.clone(), active, move |v, _| {
                    v.selected = Some(source.clone());
                    v.prepare(v.new_seed());
                    Ok(())
                })
                .test_support(),
            );
        }
        if pile {
            choices = choices.child(button(cx, "source-pile", "All print runs", true, |_, _| Ok(())));
        }
        Some(choices)
    }

    /// A pile's pack size; Arena offers three cards from any.
    fn sizes_row(&self, cx: &Context<Self>) -> Option<Div> {
        if self.format == Format::Arena || !matches!(self.selected, Some((_, false))) {
            return None;
        }
        Some(row().child(label("Cards per pack")).children(PACK_SIZES.map(|size| {
            button(cx, ("size", size), size.to_string(), self.size == size, move |v, _| {
                v.size = size;
                v.prepare(v.new_seed());
                Ok(())
            })
            .test_support()
        })))
    }

    /// The page from the deal to Start, when there is one.
    fn ready(&self, page: Div, deal: &Deal, cx: &Context<Self>) -> Div {
        let mut page = page.child(self.deal_panel(deal, cx));
        // Only a Booster draft has opponents: the bots you pass packs to.
        // Sealed and Arena are you building a deck, nobody else.
        if self.format == Format::Booster {
            page = page.child(self.opponents(cx));
            if self.bots.is_none() {
                page = page.child(self.set_up_ai(cx));
            } else if self.local {
                page = page.child(note(
                    "Non-LLM bots score cards offline by color, curve and deck fit, and explain each pick. Their picks are labeled Non-LLM.",
                    cx,
                ));
            }
            page = page.child(self.pick_order(deal, cx));
        }
        if self.format == Format::Arena && self.selected.is_some() {
            page = page.child(self.arena_history(cx));
        }
        page.child(note(
            "Packs, picks, strategy notes and decks are saved to drafts/ in the set repository, visible to collaborators.",
            cx,
        ))
        .children((self.format == Format::Booster && !self.local).then(|| self.costs(deal, cx)))
        .child(row().child(button(cx, "start", self.start_label(), true, |v, cx| v.start(cx)).test_support()))
    }

    /// The deal: how many packs, what is left over, its seed, and where the
    /// cards are drawn from.
    fn deal_panel(&self, deal: &Deal, cx: &Context<Self>) -> Div {
        let detail = match deal.format {
            Format::Booster => format!("24 packs × {} cards   ·   {} left over", deal.size(), deal.leftovers),
            Format::Sealed => {
                format!("6 packs × {} cards   ·   {} cards in your pool", deal.size(), 6 * deal.size())
            }
            Format::Arena if self.selected.is_none() => "45 rounds   ·   Original offers, unchanged".into(),
            Format::Arena if self.arena_strength == 0 => "Uniform draw   ·   All cards equally likely".into(),
            Format::Arena if deal.arena_ranked == 0 => "No matching history   ·   All cards equally likely".into(),
            Format::Arena => format!("Matching history for {} of {} cards", deal.arena_ranked, deal.cards.len()),
        };
        let shuffle = if self.selected.is_some() {
            button(cx, "shuffle", "Reshuffle", false, |v, _| {
                v.prepare(Some(chrono::Utc::now().timestamp_micros() as u64));
                Ok(())
            })
        } else {
            // Same packs, dealt before: these are to be kept, or left.
            let label = if deal.format == Format::Arena { "New offers" } else { "New packs" };
            button(cx, "new-deal", label, false, |v, _| {
                v.deal_anew();
                Ok(())
            })
        };
        let info = row()
            .child(heading(deal_title(deal)))
            .child(detail)
            .child(note(format!("Seed {}", deal.seed), cx))
            .child(shuffle.test_support());
        let runs = deal.runs.keys().cloned().collect::<Vec<_>>().join("   +   ");
        let from = match &self.selected {
            Some((_, true)) => format!("Booster file   ·   draws from {runs}"),
            _ if self.is_pile() => format!(
                "All the set’s print runs as one pile, basic lands left out: {runs}. \
                 A booster file gives proper rarity slots (Print ▸ New Boosters…)."
            ),
            _ => runs,
        };
        panel(cx).child(info).child(note(from, cx))
    }

    /// What starting LLM bots sends, and how often.
    fn costs(&self, deal: &Deal, cx: &Context<Self>) -> Div {
        let requests = bots::requests(deal);
        let forced =
            if deal.forced_picks_per_seat() > 0 { " (each pack’s last card is taken without one)" } else { "" };
        let says = format!(
            "Starting sends each opponent’s visible cards and strategy to the provider. {requests} requests including \
             seven builds{forced}, plus any retries. Provider limits and charges may apply."
        );
        div().child(note(says, cx).id("costs").test_support())
    }

    /// The guide on or off, and how much there is to guide by.
    fn pick_order(&self, deal: &Deal, cx: &Context<Self>) -> Div {
        let mut guide = row().child(label("Pick order"));
        for (id, label, enabled) in [("guide", "Human guide · LLM breaks ties", true), ("blind", "Blind draft", false)]
        {
            guide = guide.child(
                button(cx, id, label, self.guided == enabled, move |v, _| {
                    v.guided = enabled;
                    Ok(())
                })
                .test_support(),
            );
        }
        let hint = match self.guided.then(|| self.guide(deal).len()) {
            None => "You and the bots draft without ranks. Your picks still count toward future guides.".into(),
            Some(0) => "No matching picks yet. This draft will help rank cards for the next one.".into(),
            Some(n) => format!(
                "{n} cards ranked. Use the guide on your first pick or when choosing colors. Once settled, favor deck fit."
            ),
        };
        stack().child(guide).child(note(hint, cx))
    }

    /// The set's unfinished events, latest first; nothing without any.
    fn go_on_with(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let section = stack().mt_3().child(heading("Go on with"));
        if self.unread {
            let why = "One of the set's saved drafts can't be read, so its unfinished events aren't shown. You can \
                       still start a new event.";
            return Some(section.child(note(why, cx).id("events-unread").test_support()));
        }
        let events: Vec<&Draft> = self.history.iter().filter(|d| d.unfinished()).collect();
        if events.is_empty() {
            return None;
        }
        let drawn: Vec<bool> = (0..events.len()).map(|ix| self.lobby_rows.near(ix)).collect();
        let mut rows = stack();
        for (i, d) in events.into_iter().enumerate() {
            // The event itself, not its row: the list may change before the click.
            let id = d.id.clone();
            let open = button(cx, ("resume", i), open_label(d), true, move |v, cx| v.open_saved(&id, cx));
            let title = row()
                .child(heading(format!("{}   ·   {}", d.deal.format.label(), d.deal.name)))
                .child(note(stamp(&d.id), cx));
            let card = self.signature(d, i, 40., drawn[i], window, cx);
            rows = rows.child(
                panel(cx)
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(card)
                    .child(stack().flex_1().gap_1().child(title).child(note(progress(d), cx)))
                    .child(open.test_support()),
            );
        }
        Some(section.child(self.lobby_rows.track(rows, drawn, cx.entity_id())))
    }
}

/// How far an unfinished event has come, and against whom.
fn progress(d: &Draft) -> String {
    let n = d.pool(0).len();
    let mut facts = vec![match d.deal.format {
        Format::Sealed => format!("{n} cards in pool"),
        _ => format!("{n} / {} picks", d.deal.picks_per_seat()),
    }];
    if d.has_opponents() {
        facts.push(bots::opponents_label(d));
    }
    if d.complete() && d.latest(0).is_none() {
        facts.push("no build saved".into());
    }
    facts.join("   ·   ")
}

/// What the lobby's deal is called: a Booster draft's packs by their
/// source ("Draft night"); Sealed's pool and Arena's offers as what they
/// are, from that source ("Sealed pool · Draft night").
pub(super) fn deal_title(deal: &Deal) -> String {
    match deal.format {
        Format::Booster => deal.name.clone(),
        Format::Sealed => format!("Sealed pool   ·   {}", deal.name),
        Format::Arena => format!("Arena offers   ·   {}", deal.name),
    }
}

#[cfg(test)]
#[path = "lobby_tests.rs"]
mod tests;
