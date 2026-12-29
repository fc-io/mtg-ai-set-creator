//! What goes with the deck preview's sections: in the sidebar right of it,
//! where a card's tab has its commands, the last card hovered, large, with
//! its type line, rules text, set and how many the deck holds
//! ([`DeckView::render_side_card`]), and under it ([`DeckView::render_side`])
//! the legality and the usual limits as quiet hints that never block
//! anything, the deck's commands and its facts (counts, the mana curve,
//! colors, lands); above the sections, what became of the person's edits,
//! and the sample hand. The deck's notes are only in its TOML.
use super::*;
use crate::card_tab::sidebar;
use crate::deck_sections::hover;
use card::deck_list::Found;
use card::stats::ColorGroup;
use gpui_kit::prelude::FluentBuilder as _;

/// What the facts panel shows of the open deck.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeckFacts {
    pub main: usize,
    pub sideboard: usize,
    pub lands: usize,
    pub creatures: usize,
    /// Spells by mana value, 0 to 6+.
    pub curve: [usize; 7],
    /// Spells by color, WUBRG then colorless; a multicolor spell in each.
    pub colors: [usize; 6],
    pub hints: Vec<String>,
    /// Cards outside the format's sets ([`card::play::legality`]).
    pub illegal: Vec<card::play::Illegal>,
}

/// The most hints listed; the rest are counted.
const HINTS: usize = 4;

/// A card's sides' type lines and rules text as the card is drawn: in
/// the set's language, keyword reminders added.
fn card_text(card: &card::Card, set: &card::SetMeta) -> Vec<(String, String)> {
    let shown = card::lang::shown::with_shown_rules(card, set);
    let shown = card::keywords::with_reminders(&shown, &set.keywords);
    shown
        .face_cards()
        .iter()
        .map(|face| {
            let cost = face.mana_cost.as_deref().unwrap_or_default();
            (format!("{cost}  {}", set.locale.type_line(face)), set.locale.rules(face).to_owned())
        })
        .collect()
}

impl DeckFacts {
    /// Those of `deck`, saved as the key `key`, its cards read from `pool`
    /// and its legality judged by `collection`.
    pub(crate) fn of(
        key: &str,
        deck: &DeckFile,
        sets: &Sets,
        pool: &Pool,
        collection: Option<&Collection>,
    ) -> DeckFacts {
        let mut facts = DeckFacts {
            main: deck.main_count(),
            sideboard: deck.sideboard_count(),
            lands: deck.basics.total(),
            ..DeckFacts::default()
        };
        for line in deck.lines(Part::Main).0 {
            let n = line.count as usize;
            let Some(card) = pool.get(&line.key()) else { continue };
            if card::stats::is_land(card) {
                facts.lands += n;
                continue;
            }
            if card::stats::is_creature(card) {
                facts.creatures += n;
            }
            facts.curve[card.mana_value().min(6) as usize] += n;
            let colors = card.colors();
            if colors.is_empty() {
                facts.colors[5] += n;
            }
            for color in colors {
                facts.colors[color as usize] += n;
            }
        }
        facts.hints = card::play::DeckSummary::in_format(key, deck, sets, pool, collection.map(|c| &c.format)).hints;
        if let Some(collection) = collection {
            let names = |key: &str| pool.get(key).map(|card| card.name.clone());
            facts.illegal = card::play::legality(deck, collection, names);
        }
        facts
    }
}

impl DeckView {
    /// The open deck's.
    pub(crate) fn facts(&self) -> Option<DeckFacts> {
        let open = self.open.as_ref()?;
        Some(DeckFacts::of(&open.stem, &open.deck, &self.sets, &self.pool, self.collection.as_ref()))
    }

    /// The sets the open deck names that aren't on this computer, by name.
    pub(crate) fn missing_sets(&self) -> Vec<String> {
        let Some(open) = self.open.as_ref() else { return Vec::new() };
        let unknown = Collection::default();
        self.collection.as_ref().unwrap_or(&unknown).format.missing_sets(&open.deck, &self.sets)
    }

    /// Those of them that are real Magic sets, by the collection's word: the
    /// code here and at Scryfall.
    pub(crate) fn missing_magic_sets(&self) -> Vec<(String, String)> {
        let (Some(open), Some(collection)) = (&self.open, &self.collection) else { return Vec::new() };
        let gone = super::deck_codes(&open.deck).into_iter();
        gone.filter(|code| self.sets.get(code).is_none_or(card::play::KnownSet::is_missing))
            .filter_map(|code| collection.format.magic_set(&code).map(str::to_owned).map(|scryfall| (code, scryfall)))
            .collect()
    }

    /// The view's width: its tab's room for it (the window's before the
    /// first frame).
    fn room(&self, window: &Window) -> f32 {
        match self.width {
            w if w > 1. => w,
            _ => f32::from(window.viewport_size().width),
        }
    }

    /// What went wrong and what became of the edits, above the sections as
    /// the editor's own banners are.
    fn banners(&self, cx: &mut Context<Self>) -> Div {
        let c = theme::colors(cx);
        let mut all = stack().gap_0();
        let line = || row().px_3().py_1p5().gap_3().border_b_1().border_color(c.border_variant);
        let line = move || line().text_size(theme::TEXT_UI_SM_SIZE);
        if let Some(error) = &self.error {
            let mut line = line().bg(c.error.opacity(0.15)).child(div().flex_1().min_w_0().child(error.clone()));
            // A close held for edits that can't be saved: close anyway,
            // keeping them in the archive.
            if self.close_refused {
                let close = ui::small_button("close-anyway", "Close Anyway", cx).py_1().px_2().flex_none();
                line = line.child(close.on_click(cx.listener(|v, _, window, cx| v.close_anyway(window, cx))));
            }
            all = all.child(line);
        }
        if let Some(notice) = &self.notice {
            // The text wraps in a narrow pane, the button beside it.
            let text = div().flex_1().min_w_0().text_color(c.text_accent).child(notice.clone());
            let mut line = line().child(text);
            // A deck deleted elsewhere, nothing edited here.
            let deleted = self.open.as_ref().is_some_and(|open| open.gone == Some(Gone::Deleted));
            if deleted {
                line = line.child(button(cx, "restore-open", "Restore", false, |v, cx| v.restore_open(cx)).flex_none());
            }
            all = all.child(line);
        }
        // Someone else's collection, or a set that moved: its cards can't be
        // drawn, and stay in the deck.
        let missing = self.missing_sets();
        if !missing.is_empty() {
            let sets = missing.join(", ");
            let text = match missing.len() {
                1 => format!("The set {sets} isn't on this computer. Its cards stay in the deck."),
                _ => format!("Sets that aren't on this computer: {sets}. Their cards stay in the deck."),
            };
            let warn: Hsla = rgb(0xdec184).into();
            let text = div().flex_1().min_w_0().text_color(warn).child(text);
            let mut line = line().debug_selector(|| "deck-missing-sets".into()).child(text);
            for (ix, (code, scryfall)) in self.missing_magic_sets().into_iter().enumerate() {
                let label = format!("Add {code} from Scryfall…");
                let add = button(cx, ("add-magic-set", ix), label, false, move |_, cx| {
                    cx.emit(DeckEvent::AddMagicSet { scryfall: scryfall.clone(), code: code.clone() });
                    Ok(())
                });
                line = line.child(add.flex_none().debug_selector(|| "add-magic-set".into()));
            }
            all = all.child(line);
        }
        all
    }

    /// The legality first (a card the collection doesn't allow, in red), then
    /// the hints: a card's lints' place.
    fn side_lints(&self, facts: &DeckFacts, cx: &Context<Self>) -> Option<Div> {
        if facts.illegal.is_empty() && facts.hints.is_empty() {
            return None;
        }
        let c = theme::colors(cx);
        let mut list = stack().gap_1().px_2();
        for (i, illegal) in facts.illegal.iter().enumerate().take(HINTS) {
            let line =
                div().text_size(theme::TEXT_UI_SM_SIZE).text_color(c.error).child(format!("⚠ {}", illegal.message));
            list = list.child(line.id(("illegal", i)));
        }
        if facts.illegal.len() > HINTS {
            list = list
                .child(note(format!("· and {} more not legal in this collection", facts.illegal.len() - HINTS), cx));
        }
        // Cards with only a name that the collection has by now.
        for (ix, (key, found)) in self.match_offers().into_iter().enumerate().take(HINTS) {
            list = list.child(self.match_offer(ix, &key, &found, cx));
        }
        // Names no set of the format has: where to look for them.
        let names = self.names_only();
        if !names.is_empty() {
            let label = if names.len() == 1 { "Find Sets With This Card…" } else { "Find Missing Cards…" };
            let find = super::button(cx, "find-missing", label, false, |v, cx| {
                cx.emit(DeckEvent::FindSets(v.names_only()));
                Ok(())
            });
            list = list
                .child(div().flex().flex_row().child(find.debug_selector(|| "find-missing".into())))
                .child(note("Their names are looked up at Scryfall.", cx));
        }
        for hint in facts.hints.iter().take(HINTS) {
            list = list.child(note(format!("· {hint}"), cx));
        }
        if facts.hints.len() > HINTS {
            list = list.child(note(format!("· and {} more", facts.hints.len() - HINTS), cx));
        }
        Some(side_section("Checks", list, cx))
    }

    /// The open deck's cards with only a name that a set of its collection has
    /// by now.
    pub(crate) fn match_offers(&self) -> Vec<(String, Found)> {
        let Some(open) = &self.open else { return Vec::new() };
        let mut offers = card::deck_list::matches_now(&open.deck, &self.catalog);
        let allowed = |key: &String| self.collection.as_ref().is_none_or(|collection| collection.format.allows(key));
        offers.retain_mut(|(_, found)| match found {
            Found::Card(key) => allowed(key),
            Found::Choose(keys) => {
                keys.retain(allowed);
                match keys.as_slice() {
                    [] => return false,
                    [one] => *found = Found::Card(one.clone()),
                    _ => {}
                }
                true
            }
            Found::Basic(_) => true,
            Found::Missing(_) => false,
        });
        offers
    }

    /// The names of the open deck's cards with only a name that no set of
    /// the collection has.
    pub(crate) fn names_only(&self) -> Vec<String> {
        let Some(open) = &self.open else { return Vec::new() };
        let offered = self.match_offers();
        let left = open.deck.name_only().into_iter().filter(|key| !offered.iter().any(|(offer, _)| offer == key));
        left.filter_map(|key| card::decks::name_of(&key).map(str::to_owned)).collect()
    }

    /// Match Now: the card with only a name `key` becomes `to`.
    pub(crate) fn match_now(&mut self, key: &str, to: &Slot, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.edit(cx, |deck, _| {
            deck.link_name(key, to);
            Ok(())
        })
    }

    /// "Lightning Bolt is in the collection now", with Match Now, or a button
    /// for each set that has one.
    fn match_offer(&self, ix: usize, key: &str, found: &Found, cx: &Context<Self>) -> Div {
        let name = card::decks::name_of(key).unwrap_or(key);
        let choices: Vec<(String, Slot)> = match found {
            Found::Card(to) => vec![("Match Now".into(), Slot::Card(to.clone()))],
            Found::Basic(index) => vec![("Match Now".into(), Slot::Basic(*index))],
            Found::Choose(keys) => keys.iter().map(|to| (format!("Match {to}"), Slot::Card(to.clone()))).collect(),
            Found::Missing(_) => Vec::new(),
        };
        let mut buttons = div().flex().flex_row().flex_wrap().gap_1();
        for (n, (label, to)) in choices.into_iter().enumerate() {
            let (key, selector) = (key.to_owned(), format!("match-now {name} {n}"));
            let act = move |v: &mut DeckView, cx: &mut Context<DeckView>| v.match_now(&key, &to, cx);
            let el = super::button(cx, ("match-now", ix * 100 + n), label, false, act);
            buttons = buttons.child(el.debug_selector(move || selector.clone()));
        }
        stack().gap_1().child(note(format!("· {name} is in the format's sets now."), cx)).child(buttons)
    }

    /// The deck's commands, as a card's are rows there.
    fn side_commands(&self, cx: &mut Context<Self>) -> Div {
        type Row = (&'static str, SharedString, fn() -> Box<dyn Action>);
        // First and only while it isn't flagged, as a card's.
        let flag: Option<Row> = (!self.is_flagged()).then(|| {
            let keys = crate::keys::label("secondary-shift-l").into();
            ("Flag for review…", keys, (|| Box::new(crate::workspace::FlagForReview) as _) as fn() -> _)
        });
        let rows: [Row; 6] = [
            ("Draw Seven", "H".into(), || Box::new(crate::workspace::DrawSeven)),
            ("Play This Deck", "".into(), || Box::new(crate::workspace::PlayThisDeck)),
            ("Duplicate Deck…", "".into(), || Box::new(crate::workspace::DuplicateDeck)),
            ("Rename Deck…", "".into(), || Box::new(crate::workspace::RenameDeck)),
            ("Copy Deck List", "".into(), || Box::new(crate::workspace::CopyDeckList)),
            ("Export to Cockatrice (.cod)…", "".into(), || Box::new(crate::workspace::ExportDeck)),
        ];
        let rows = flag.into_iter().chain(rows);
        let c = theme::colors(cx);
        let rows = rows.map(|(label, keys, action)| {
            sidebar::command_row(label.into(), true, cx)
                .hover(|el| el.bg(c.ghost_element_hover))
                .active(|el| el.bg(c.ghost_element_active))
                .cursor_pointer()
                .on_click(move |_, window, cx| window.dispatch_action(action(), cx))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label))
                .when(!keys.is_empty(), |el| {
                    el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(c.text_placeholder).child(keys))
                })
                .test_support()
        });
        side_section("Deck", div().flex().flex_col().children(rows), cx)
    }

    fn side_facts(&self, facts: &DeckFacts, cx: &App) -> Div {
        let c = theme::colors(cx);
        let max = facts.curve.into_iter().max().unwrap_or(0).max(1) as f32;
        let mut bars = div().flex().gap_1().items_end();
        for (i, n) in facts.curve.into_iter().enumerate() {
            bars = bars.child(
                stack()
                    .flex_1()
                    .items_center()
                    .gap_0p5()
                    .child(note(n.to_string(), cx))
                    .child(div().w_full().h(pt((26. * n as f32 / max).max(2.))).rounded(pt(2.)).bg(if n == 0 {
                        c.border
                    } else {
                        c.text_accent
                    }))
                    .child(note(if i == 6 { "6+".into() } else { i.to_string() }, cx)),
            );
        }
        let mut colors = row().gap_2().flex_wrap();
        for (i, n) in facts.colors.into_iter().enumerate() {
            let group = [
                ColorGroup::White,
                ColorGroup::Blue,
                ColorGroup::Black,
                ColorGroup::Red,
                ColorGroup::Green,
                ColorGroup::Colorless,
            ][i];
            if n > 0 {
                colors = colors.child(
                    row()
                        .gap_1()
                        .child(crate::set_overview::group_dot(group))
                        .child(note(format!("{} {n}", "WUBRGC".as_bytes()[i] as char), cx)),
                );
            }
        }
        if facts.colors.iter().all(|&n| n == 0) {
            colors = colors.child(note("No spells yet", cx));
        }
        let size = div().child(format!("{} cards", facts.main));
        let size = if facts.main == decks_min() { size } else { size.text_color(c.text_muted) };
        let list = stack()
            .gap_2()
            .px_2()
            .child(stack().gap_0p5().child(size).child(note(
                format!(
                    "Sideboard {} · {} · {}",
                    facts.sideboard,
                    ui::count(facts.lands, "land", "lands"),
                    ui::count(facts.creatures, "creature", "creatures")
                ),
                cx,
            )))
            .child(stack().gap_0p5().child(note("Mana curve · spells", cx)).child(bars))
            .child(stack().gap_1().child(note("Spells by color · multicolor in each", cx)).child(colors));
        side_section("Facts", list, cx)
    }

    /// The top of the sidebar, `width` wide: the card last hovered, or
    /// where it will show. No heading: the card says what it is.
    pub(crate) fn render_side_card(
        &self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.open.as_ref()?;
        // The padding (`px_3`), on both sides.
        let inner = width - 2. * 12. * crate::zoom::get(cx) - 2.;
        let card = match self.last_hovered().and_then(|shown| self.card_preview(shown, inner, window, cx)) {
            Some(preview) => preview,
            None => div().child(note("Hover over a card to see it here.", cx)),
        };
        let card = div().id("deck-side-card").flex_none().px_3().pt_3().pb_1().child(card);
        Some(card.test_support().into_any_element())
    }

    /// The sidebar right of the preview, under the card
    /// ([`Self::render_side_card`]).
    pub(crate) fn render_side(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(facts) = self.facts() else { return div().into_any_element() };
        stack()
            .gap_0()
            .children(self.side_lints(&facts, cx))
            .child(self.side_commands(cx))
            .child(self.side_facts(&facts, cx))
            .child(
                sidebar::archive_button(cx)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::workspace::ArchiveDeck), cx))
                    .test_support(),
            )
            .into_any_element()
    }

    fn hand_view(&self, available: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        let gap = 6. * z;
        let width = ((available - gap * 6.) / 7.).floor().clamp(72. * z, 170. * z);
        let mut cards = row().gap(px(gap)).items_start().flex_nowrap();
        for (i, slot) in self.hand.iter().enumerate() {
            let Some((card, look)) = self.slot_card(slot) else { continue };
            let image =
                crate::card_image::view(&card, &look.meta, &look.root, px(width), format!("deck-hand-{i}"), window, cx);
            let under = deck_sections::under::loose(self, slot.clone(), i);
            cards = cards.child(div().id(("hand-card", i)).relative().child(image).child(under).test_support());
        }
        panel(cx)
            .child(
                row()
                    .child(heading(format!("Sample Hand · {}", self.hand.len())))
                    .child(button(cx, "hand-again", "Draw Again", false, |v, _| {
                        v.draw_seven();
                        Ok(())
                    }))
                    .child(button(cx, "hand-close", "Close", false, |v, _| {
                        v.hand.clear();
                        Ok(())
                    })),
            )
            .child(cards)
    }

    /// The card `shown`, `width` wide (both sides of a double-faced card),
    /// with its name, its text and set, and how many copies the deck holds.
    fn card_preview(&self, shown: &Shown, width: f32, window: &mut Window, cx: &mut App) -> Option<Div> {
        let slot = shown.slot();
        let (card, look) = self.slot_card(&slot)?;
        let sides = card.sides().clamp(1, 2);
        // Two sides side by side, or one above the other when that draws
        // them larger and both still fit the window's height with the text.
        let beside = ((width - 6. * (sides - 1) as f32) / sides as f32).floor();
        let room = f32::from(window.viewport_size().height) - 330.;
        let above = (room / 2. / 1.4).floor().min(width);
        let stacked = sides == 2 && above > beside + 12.;
        let each = if stacked { above } else { beside };
        let mut images = div().flex().gap(px(6.)).items_start().when(stacked, |el| el.flex_col().items_center());
        for side in 0..sides {
            let slot_name = format!("deck-preview-{side}");
            images = images.child(crate::card_image::view_side(
                &card,
                &look.meta,
                &look.root,
                px(each),
                side,
                slot_name,
                window,
                cx,
            ));
        }
        let names = crate::card_names::locale(&look.meta);
        let mut info = stack().gap_1().child(heading(names.full_name(&card)));
        for (types, rules) in card_text(&card, &look.meta) {
            info = info.child(note(types, cx)).child(rules);
        }
        let set = match &slot {
            Slot::Card(key) if card::decks::name_of(key).is_some() => {
                "Only a name: not in any of the format's sets".to_owned()
            }
            Slot::Card(key) => card::decks::split_key(key)
                .and_then(|(code, _)| self.sets.get(code))
                .map_or_else(|| self.why_missing(key), |set| set.label()),
            Slot::Basic(_) => "Basic land, added".to_owned(),
        };
        info = info.child(note(set, cx));
        if let Some(open) = &self.open {
            let held: Vec<String> = Part::ALL
                .into_iter()
                .map(|part| (part, open.counts.stack(part, &slot)))
                .filter(|(_, n)| *n > 0)
                .map(|(part, n)| format!("{n} in {}", part.title()))
                .collect();
            let held = if held.is_empty() { "Not in this deck".to_owned() } else { held.join(" · ") };
            info = info.child(note(held, cx));
        }
        Some(stack().gap_3().child(images).child(info))
    }

    /// Without the sidebar, the card under the pointer shows beside it,
    /// while the pointer is on a card.
    fn popup(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let under = self.pointed.now().filter(|_| !self.side)?;
        let (card, look) = self.slot_card(&under.slot)?;
        let card = (&*card, &look.meta, look.root.as_path());
        hover::popup(&cx.weak_entity(), card, under.width, "deck-popup", window, cx)
    }

    /// The card Quick add found, else the one under the pointer.
    fn over(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Deferred> {
        self.quick_preview(window, cx).or_else(|| self.popup(window, cx))
    }

    pub(super) fn builder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let z = crate::zoom::get(cx);
        select::new_pass(self);
        // The deck area's padding and its panels'.
        let available = self.room(window) - 2. * 16. * z - 2. * 12. * z - 4.;
        if self.eyes.expanded().is_some() {
            let of = self.collection.as_ref().map(|collection| collection.name.clone()).unwrap_or_default();
            let (name, said) = ((self.deck_name(), of), self.said.clone());
            let lines = self.banners(cx).flex_none().into_any_element();
            let section = self.areas(available, window, cx);
            let page = deck_sections::expand::page(self, name, said, Some(lines), section, cx);
            return div().size_full().min_h_0().child(page).children(self.over(window, cx));
        }
        let mut scroll = stack().p_4().gap_3();
        if !self.hand.is_empty() {
            scroll = scroll.child(self.hand_view(available, window, cx));
        }
        scroll = scroll.child(self.areas(available, window, cx));
        let middle =
            div().id("deck-scroll").flex_1().min_w_0().min_h_0().overflow_y_scroll().track_scroll(&self.deck_scroll);
        let middle = select::surface(self, middle, scroll.child(div().h(pt(24.))), cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.banners(cx).flex_none())
            .child(middle)
            .children(self.over(window, cx))
    }
}

/// A section of the sidebar under its title, as a card's.
fn side_section(title: &'static str, content: impl IntoElement, cx: &App) -> Div {
    div().flex().flex_col().px_1().child(sidebar::section_header(title, cx)).child(content)
}

fn decks_min() -> usize {
    card::decks::MIN_MAIN
}
