//! Quick add: a search field in each section's top row
//! (`crate::deck_sections::header` places it). What is typed finds a card
//! of the format's sets, or a basic land (`card::deck_list::search`), shown
//! by the field; Enter adds it to that section, and with a key held to a
//! certain one. The text stays, selected: Enter again adds another, typing
//! starts anew.
//!
//! Undo in the field takes back what Enter just added; once the text is
//! changed after that it is the text's own, as long as it has something to
//! undo, and then the deck's again.
use super::*;
use crate::deck_sections::{Sections as _, header::Quick, hover};
use card::deck_list::search::Match;
use card::decks::To;
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use std::cell::Cell;
use std::rc::Rc;

actions!(deck_view, [QuickAdd, QuickAddToMain, QuickAddToSideboard, QuickAddToInterest]);

/// The field's key context, around the text box's own.
const CONTEXT: &str = "QuickAdd";
/// The card shown, in points at 100%, and the lines under it.
const CARD: f32 = 250.;
const LINES: f32 = 78.;
const LEAST_CARD: f32 = 90.;
/// A line of where the keys add to.
const HINT: f32 = 17.;
/// Between it and the field, and the window's edge.
const GAP: f32 = 4.;
const MARGIN: f32 = 8.;
const TALL: f32 = 1039. / 744.;

pub(crate) fn bind_keys(cx: &mut App) {
    // Over the text box's own of the same keys.
    let field = Some("QuickAdd > Input");
    cx.bind_keys([
        KeyBinding::new("secondary-f", QuickAdd, Some("Constructed")),
        KeyBinding::new("shift-enter", QuickAddToSideboard, field),
        KeyBinding::new("alt-enter", QuickAddToInterest, field),
        // ⌃ on a Mac too, where ⌘ does the same.
        KeyBinding::new("secondary-enter", QuickAddToMain, field),
        KeyBinding::new("ctrl-enter", QuickAddToMain, field),
    ]);
}

/// The fields of the three sections.
#[derive(Default)]
pub(super) struct Fields(HashMap<Part, Field>);

struct Field {
    input: Entity<InputState>,
    found: Vec<Match>,
    /// Which of them shows.
    at: usize,
    /// How many times Enter added, and undo took back, since the text was
    /// changed.
    added: usize,
    undone: usize,
    /// What went to another section last.
    went: Option<(u32, Part)>,
    /// Where it was drawn last.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// It is to be scrolled into sight.
    reveal: Rc<Cell<bool>>,
    _changes: Subscription,
}

/// A section in the midst of a sentence.
fn named(part: Part) -> &'static str {
    match part {
        Part::Main => "main deck",
        Part::Sideboard => "sideboard",
        Part::Interest => "cards of interest",
    }
}

impl DeckView {
    fn make_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick.0.is_empty() {
            return;
        }
        for part in Part::ALL {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Quick add").clean_on_escape());
            let changes = cx.subscribe(&input, move |v, _, event: &InputEvent, cx| {
                match event {
                    InputEvent::Change => v.find_typed(part, cx),
                    InputEvent::Focus => v.selecting.focus = Some(part),
                    _ => {}
                }
                cx.notify();
            });
            let field = Field {
                input,
                found: Vec::new(),
                at: 0,
                added: 0,
                undone: 0,
                went: None,
                bounds: Default::default(),
                reveal: Default::default(),
                _changes: changes,
            };
            self.quick.0.insert(part, field);
        }
    }

    /// Looks for what is typed in `part`'s field. In memory, some
    /// milliseconds for all of Magic's cards (`card::deck_list::search`).
    fn find_typed(&mut self, part: Part, cx: &App) {
        let Some(field) = self.quick.0.get_mut(&part) else { return };
        field.found = self.names.search(&field.input.read(cx).value());
        (field.at, field.added, field.undone, field.went) = (0, 0, 0, None);
    }

    /// The cards were read again: what is typed finds them, the card shown
    /// staying if it is there.
    pub(super) fn find_again(&mut self, cx: &App) {
        for field in self.quick.0.values_mut() {
            let shown = field.found.get(field.at).map(|found| found.slot.clone());
            field.found = self.names.search(&field.input.read(cx).value());
            field.at = field.found.iter().position(|found| Some(&found.slot) == shown.as_ref()).unwrap_or(0);
        }
    }

    /// The section whose field is typed in.
    pub(super) fn quick_part(&self, window: &Window, cx: &App) -> Option<Part> {
        let focused = |field: &Field| field.input.focus_handle(cx).is_focused(window);
        self.quick.0.iter().find(|(_, field)| focused(field)).map(|(part, _)| *part)
    }

    /// The key: to the field of the section that fills the window, or else
    /// the one last used, its text selected.
    pub(crate) fn go_to_quick_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.make_fields(window, cx);
        let part = self.eyes.expanded().or(self.selecting.focus).unwrap_or(Part::Main);
        let Some(field) = self.quick.0.get(&part) else { return };
        field.reveal.set(true);
        field.input.update(cx, |input, cx| input.focus(window, cx));
        select_text(window, cx);
        cx.notify();
    }

    /// The card `found` is: a basic land, the format's own if it has one.
    fn quick_card(&self, found: &Match) -> Slot {
        match found.slot {
            Slot::Basic(index) => self.picked_lands()[index].clone(),
            Slot::Card(_) => found.slot.clone(),
        }
    }

    /// Enter: adds the card shown to `to`.
    fn quick_add(&mut self, part: Part, to: Part, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.quick.0.get(&part).and_then(|field| field.found.get(field.at)).cloned() else {
            return;
        };
        self.acting();
        let slots = vec![self.quick_card(&found); found.count as usize];
        let result = self.add_group(&slots, to, To::Own(self.drawn(to)), cx);
        if let Some(field) = self.quick.0.get_mut(&part) {
            field.went = None;
            if result.is_ok() {
                (field.added, field.undone) = (field.added + 1, 0);
                field.went = (to != part).then_some((found.count, to));
            }
        }
        if let Err(err) = result {
            self.error = Some(format!("{err:#}"));
        }
        select_text(window, cx);
        cx.notify();
    }

    fn quick_step(&mut self, part: Part, down: bool, cx: &mut Context<Self>) {
        let Some(field) = self.quick.0.get_mut(&part) else { return };
        let last = field.found.len().saturating_sub(1);
        field.at = if down { (field.at + 1).min(last) } else { field.at.saturating_sub(1) };
        field.went = None;
        cx.stop_propagation();
        cx.notify();
    }

    fn quick_undo(&mut self, part: Part, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.quick.0.get_mut(&part) else { return };
        let (from, to) = match redo {
            false => (&mut field.added, &mut field.undone),
            true => (&mut field.undone, &mut field.added),
        };
        if *from > 0 {
            (*from, *to) = (*from - 1, *to + 1);
            field.went = None;
            cx.stop_propagation();
            self.step_back(redo, cx);
            return;
        }
        // The text's, if that changes it.
        let (input, was) = (field.input.clone(), field.input.read(cx).value());
        cx.defer_in(window, move |v, _, cx| {
            if input.read(cx).value() == was {
                v.step_back(redo, cx);
            }
        });
    }

    /// `part`'s field, as large as what it is put in, for its top row.
    pub(super) fn quick_field(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) -> Option<Quick> {
        self.make_fields(window, cx);
        let focused = self.quick_part(window, cx) == Some(part);
        let field = self.quick.0.get(&part)?;
        let c = theme::colors(cx);
        let (bounds, reveal) = (field.bounds.clone(), field.reveal.clone());
        let (this, scroll) = (cx.weak_entity(), self.scroll());
        let measure = move |now: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let moved = bounds.replace(Some(now)) != Some(now);
            let view = scroll.bounds();
            let hidden = now.top() < view.top() || now.bottom() > view.bottom();
            let reveal = reveal.take() && hidden && view.size.height > px(0.);
            if reveal {
                // A little under the upper edge.
                let offset = scroll.offset();
                scroll.set_offset(point(offset.x, offset.y + view.top() + px(24.) - now.top()));
            }
            if focused && (moved || reveal) {
                let this = this.clone();
                window.defer(cx, move |_, cx| {
                    this.update(cx, |_, cx| cx.notify()).ok();
                });
            }
        };
        let icon = svg().path(IconName::Search.path()).flex_none().size(pt(12.)).text_color(c.icon_muted);
        let input = Input::new(&field.input).xsmall().h(relative(1.)).prefix(icon);
        let input = input.aria_label(format!("Quick add to {}", named(part)));
        let el = div()
            .id(SharedString::from(format!("quick-add-{}", Self::part_id(part))))
            .key_context(CONTEXT)
            .relative()
            .size_full()
            .rounded(pt(4.))
            .bg(c.panel_background)
            .child(canvas(measure, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .child(input)
            // Neither a box's start nor the end of typing, by its icon too.
            .on_mouse_down(MouseButton::Left, crate::deck_sections::header::stay_in(&field.input))
            .capture_action(cx.listener(move |v, _: &Enter, window, cx| {
                cx.stop_propagation();
                v.quick_add(part, part, window, cx);
            }))
            .on_action(cx.listener(move |v, _: &QuickAddToMain, window, cx| v.quick_add(part, Part::Main, window, cx)))
            .on_action(
                cx.listener(move |v, _: &QuickAddToSideboard, window, cx| {
                    v.quick_add(part, Part::Sideboard, window, cx)
                }),
            )
            .on_action(
                cx.listener(move |v, _: &QuickAddToInterest, window, cx| v.quick_add(part, Part::Interest, window, cx)),
            )
            .capture_action(cx.listener(move |v, _: &MoveUp, _, cx| v.quick_step(part, false, cx)))
            .capture_action(cx.listener(move |v, _: &MoveDown, _, cx| v.quick_step(part, true, cx)))
            .capture_action(cx.listener(move |v, _: &Undo, window, cx| v.quick_undo(part, false, window, cx)))
            .capture_action(cx.listener(move |v, _: &Redo, window, cx| v.quick_undo(part, true, window, cx)))
            .capture_action(cx.listener(move |v, _: &Escape, window, cx| {
                // With text in it the box clears itself.
                let empty = v.quick.0.get(&part).is_none_or(|field| field.input.read(cx).value().is_empty());
                if empty {
                    cx.stop_propagation();
                    v.keys.clone().focus(window, cx);
                    cx.notify();
                }
            }));
        let input = field.input.clone();
        Some(Quick { focused, input, field: el.test_support().into_any_element() })
    }

    /// The card found, by the field that is typed in.
    pub(super) fn quick_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let part = self.quick_part(window, cx)?;
        let field = self.quick.0.get(&part)?;
        let typed = field.input.read(cx).value().trim().to_owned();
        if typed.is_empty() {
            return None;
        }
        let (by, view, z) = (field.bounds.get()?, window.viewport_size(), crate::zoom::get(cx));
        let c = theme::colors(cx);
        let lines = |el: Div| el.p(pt(8.)).flex().flex_col().gap(pt(3.)).text_size(theme::TEXT_UI_SM_SIZE);
        // Below the field, or over it where only that has the room.
        let below = f32::from(view.height - by.bottom()) - GAP - MARGIN;
        let above = f32::from(by.top()) - GAP - MARGIN;
        let (body, wide, under) = match field.found.get(field.at) {
            Some(found) => {
                let slot = self.quick_card(found);
                let (card, look) = self.slot_card(&slot)?;
                let side = if card.sides() > 1 { found.face.min(1) } else { 0 };
                let lies = hover::lies(&card, side);
                let (across, down) = if lies { (TALL, 1.) } else { (1., TALL) };
                let (wanted, mut text) = (CARD * z, LINES * z);
                // As many lines as the keys' names take, if they have the room.
                let hint = quick_hint(part);
                let hint_high = HINT * z * if cfg!(target_os = "macos") { 1. } else { 2. };
                let hinted = wanted * down + text + hint_high <= below.max(above);
                if hinted {
                    text += hint_high;
                }
                let under = wanted * down + text <= below || below >= above;
                let high = (if under { below } else { above } - text) / down;
                let most = (f32::from(view.width) - 2. * MARGIN - 16. * z - 2.) / across;
                let each = wanted.min(high).min(most).max(LEAST_CARD * z).floor();
                let image = crate::card_image::play::view_side_turned(
                    &card,
                    &look.meta,
                    &look.root,
                    px(each),
                    side,
                    u8::from(lies),
                    image_slot(&slot, side),
                    window,
                    cx,
                );
                // Its name under the picture, seen until that is drawn.
                let name = crate::card_names::locale(&look.meta).full_name(&card);
                let name = div().absolute().top(pt(10.)).left(pt(12.)).right(pt(12.)).child(name);
                let image = div().relative().child(name).child(image);
                let el = lines(div()).child(image).children(self.quick_lines(part, field, found, cx));
                let hint = div().debug_selector(|| "quick-hint".into()).text_color(c.text_placeholder).child(hint);
                let el = el.children(hinted.then_some(hint));
                (el, each * across + 16. * z + 2., under)
            }
            None => {
                let text = match (self.pool_loaded, &self.collection) {
                    (false, _) => "Reading the cards…".to_owned(),
                    (_, Some(collection)) => format!("No card in {}'s sets is called “{typed}”", collection.name),
                    (_, None) => format!("No card is called “{typed}”"),
                };
                let wide = (220. * z).min(f32::from(view.width) - 2. * MARGIN);
                (lines(div()).text_color(c.text_muted).child(text), wide, below >= 60. * z || below >= above)
            }
        };
        // Ends where the field does, which grows to the left too.
        let left = (f32::from(by.right()) - wide).min(f32::from(view.width) - MARGIN - wide).max(MARGIN);
        let (corner, top) =
            if under { (Anchor::TopLeft, by.bottom() + px(GAP)) } else { (Anchor::BottomLeft, by.top() - px(GAP)) };
        let shown = body
            .id("quick-preview")
            .w(px(wide))
            .rounded(pt(6.))
            .border_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .text_color(c.text)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .test_support();
        Some(deferred(anchored().anchor(corner).position(point(px(left), top)).child(shown)).with_priority(1))
    }

    /// How many the deck has, which of those found it is, its set if another
    /// one has a card of that name, and what Enter did or will do.
    fn quick_texts(&self, part: Part, field: &Field, found: &Match) -> Vec<(&'static str, String)> {
        // Of a basic land, every printing's.
        let of = |part| match (&self.open, &found.slot) {
            (None, _) => 0,
            (Some(open), Slot::Basic(index)) => open.deck.land_counts(part, &self.pool.cards)[*index],
            (Some(open), slot) => open.counts.stack(part, slot),
        };
        let others = Part::ALL.into_iter().filter(|&other| other != part && of(other) > 0);
        let held = std::iter::once(part).chain(others);
        let held = held.map(|part| format!("{} in {}", of(part), named(part))).collect::<Vec<_>>().join(" · ");
        let mut out = vec![("quick-held", held), ("quick-place", format!("{} of {}", field.at + 1, field.found.len()))];
        if let Slot::Card(key) = &found.slot
            && let Some(card) = self.pool.get(key)
            && let Some(preset) = self.collection.as_ref().and_then(|c| c.format.preset())
            && let Some(status) = preset.status(&card.name)
        {
            out.push(("quick-legality", format!("{} · {}", preset.name, status.label())));
        }
        out.extend(self.quick_set(field, found).map(|set| ("quick-set", set)));
        out.extend(match field.went {
            Some((1, to)) => Some(("quick-went", format!("Added to {}", named(to)))),
            Some((n, to)) => Some(("quick-went", format!("Added {n} to {}", named(to)))),
            None => (found.count > 1).then(|| ("quick-adds", format!("Enter adds {}", found.count))),
        });
        out
    }

    fn quick_lines(&self, part: Part, field: &Field, found: &Match, cx: &App) -> Vec<AnyElement> {
        let c = theme::colors(cx);
        let mut lines = self.quick_texts(part, field, found).into_iter().map(|(id, text)| {
            let line = div().debug_selector(move || id.into()).child(text);
            match id {
                "quick-held" => line.flex_1().min_w_0(),
                "quick-legality" => line.text_color(c.error).font_weight(FontWeight::SEMIBOLD),
                "quick-went" => line.text_color(c.text_accent).font_weight(FontWeight::SEMIBOLD),
                "quick-adds" => line,
                _ => line.text_color(c.text_muted),
            }
        });
        let first = div().flex().gap(pt(8.)).children(lines.by_ref().take(2));
        std::iter::once(first).chain(lines).map(IntoElement::into_any_element).collect()
    }

    /// The set of the card `found`, when others found have its name.
    fn quick_set(&self, field: &Field, found: &Match) -> Option<String> {
        let Slot::Card(key) = &found.slot else { return None };
        let card = self.pool.get(key)?;
        let same = field.found.iter().filter(|other| match &other.slot {
            Slot::Card(key) => self.pool.get(key).is_some_and(|other| other.name == card.name),
            Slot::Basic(_) => false,
        });
        if same.count() < 2 {
            return None;
        }
        // A single set can also have several printings of one card.
        let (code, look) = match self.set_tag(&found.slot) {
            Some(code) => self.looks.get_key_value(code)?,
            None => self.looks.iter().next()?,
        };
        let name = &look.meta.name;
        let number = card.collector_number.as_deref().filter(|n| !n.trim().is_empty());
        let number = number.map(|n| format!(" {n}")).unwrap_or_default();
        Some(if name.is_empty() { format!("{code}{number}") } else { format!("{name} ({code}{number})") })
    }
}

#[cfg(test)]
impl DeckView {
    pub(super) fn quick_hint_of(part: Part) -> String {
        quick_hint(part)
    }

    pub(super) fn quick_text(&self, part: Part, cx: &App) -> String {
        self.quick.0.get(&part).map(|field| field.input.read(cx).value().to_string()).unwrap_or_default()
    }

    /// The card shown by the field typed in, and the lines' texts.
    pub(super) fn quick_shown(&self, window: &Window, cx: &App) -> (Option<Slot>, Vec<String>) {
        let Some(part) = self.quick_part(window, cx) else { return Default::default() };
        let field = &self.quick.0[&part];
        let Some(found) = field.found.get(field.at) else { return Default::default() };
        (Some(self.quick_card(found)), self.quick_texts(part, field, found).into_iter().map(|line| line.1).collect())
    }
}

/// The keys that add to the other sections than `part`, as the system
/// writes them: `⇧↵ sideboard · ⌥↵ interest`.
fn quick_hint(part: Part) -> String {
    let keys = [
        ("shift-enter", Part::Sideboard, "sideboard"),
        ("alt-enter", Part::Interest, "interest"),
        ("ctrl-enter", Part::Main, "main"),
    ];
    let others = keys.into_iter().filter(|&(_, to, _)| to != part);
    others.map(|(keys, _, name)| format!("{} {name}", crate::keys::label(keys))).collect::<Vec<_>>().join(" · ")
}

/// Names a card's picture. Each its own: until one is drawn, a slot shows
/// what it showed last, and another card there isn't what Enter adds.
pub(super) fn image_slot(slot: &Slot, side: usize) -> String {
    format!("quick-add-{}-{side}", DeckView::slot_key(slot))
}

/// Selects what the focused text box has, once it is drawn.
fn select_text(window: &mut Window, cx: &mut App) {
    window.defer(cx, |window, cx| window.dispatch_action(Box::new(SelectAll), cx));
}
