//! Paste Deck List… and Import Deck…: another program's deck list (a
//! Cockatrice `.cod`, or text) made into a new deck of a format. Pasted, it
//! has a text box; from a file, the file's name. Beside it is what it will
//! become: the deck's name, its counts, and the lines that need the person
//! (a card several of the format's sets have, a name none of them has).
//! Nothing is written until Create Deck, which makes one new deck, one step
//! in the library's history ([`Library::new_deck_from_in`]).
//!
//! Reading and matching are `card::deck_list`'s; the format's cards are
//! read in the background when the dialog opens.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use card::SetMeta;
use card::deck_list::{self, Catalog, Choices, Draft, Found, Pick, Row, matching};
use card::decks::{Part, split_key};
use card::play::{Format, Library, Pool};
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;
use crate::ui::{note, small_button};

/// The most lines needing the person that are drawn; the rest are counted.
const MAX_SHOWN: usize = 60;

pub enum ImportEvent {
    /// The deck was made: its key, and what was capped or left out.
    Created(String, Vec<String>),
    Dismiss,
}

impl EventEmitter<ImportEvent> for DeckImport {}

/// The format's cards, read.
#[derive(Default)]
struct Known {
    pool: Pool,
    sets: BTreeMap<String, SetMeta>,
    catalog: Catalog,
}

impl Known {
    fn read(library: &Library, format: &Format) -> Known {
        let (sets, _) = library.sets();
        let pool = Pool::load_unstamped(&sets, &format.sets);
        let metas = sets.roots_of(&format.sets).into_iter();
        let metas: BTreeMap<String, SetMeta> =
            metas.filter_map(|(code, root)| Some((code, card::project::load_set(&root).ok()?))).collect();
        let catalog = Catalog::new(&pool.cards, &metas);
        Known { pool, sets: metas, catalog }
    }

    /// A card's name, and its set's when `with_set`.
    fn label(&self, key: &str, with_set: bool) -> String {
        let name = self.pool.get(key).map_or_else(|| key.to_owned(), |card| card.full_name());
        let code = split_key(key).map_or("", |(code, _)| code);
        let set = self.sets.get(code).map(|set| set.name.trim()).filter(|name| !name.is_empty()).unwrap_or(code);
        if with_set { format!("{name} ({set})") } else { set.to_owned() }
    }
}

/// Where the list comes from.
enum Source {
    /// The text box.
    Paste(Entity<TextareaState>),
    /// A file: its name and text.
    File(String, deck_list::DeckList),
}

pub struct DeckImport {
    library: Library,
    format: Format,
    /// The folder of the format's decks the deck goes in (`""`: `decks/`).
    dir: String,
    source: Source,
    name: Entity<InputState>,
    /// The name the list gave last: the box follows it until typed in.
    given: String,
    known: Option<Known>,
    choices: Choices,
    /// The list as it stands, matched once the cards are read.
    draft: Option<Draft>,
    /// Why the text is no list, or the deck wasn't made.
    error: Option<String>,
    focus: FocusHandle,
    _reading: Task<()>,
    _inputs: Vec<Subscription>,
}

/// A deck list's file read: its deck's name, without one the file's.
pub fn read_file(path: &Path) -> Result<deck_list::DeckList> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let meta = std::fs::metadata(path).with_context(|| format!("Can't read {name}"))?;
    ensure!(meta.is_file(), "{name} isn't a file.");
    ensure!(meta.len() <= deck_list::MAX_BYTES as u64, "{name} is too large for a deck list.");
    let bytes = std::fs::read(path).with_context(|| format!("Can't read {name}"))?;
    let mut list = deck_list::read(&bytes).with_context(|| format!("Can't import {name}"))?;
    if list.name.is_empty() {
        list.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    }
    Ok(list)
}

impl DeckImport {
    /// The dialog for a list into the folder `dir` of `format`'s decks:
    /// pasted, or `file`'s (its name and list, [`read_file`]).
    pub fn new(
        library: Library,
        format: Format,
        dir: String,
        file: Option<(String, deck_list::DeckList)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Imported Deck"));
        let mut inputs = Vec::new();
        let source = match file {
            Some((file, list)) => Source::File(file, list),
            None => {
                let hint = "4 Shock\n2 Owl (SWE) 12\n\nSideboard\n1 Troll";
                let text = cx.new(|cx| TextareaState::new(window, cx).placeholder(hint).rows(18));
                inputs.push(cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::Change = event {
                        this.refresh(window, cx);
                    }
                }));
                text.update(cx, |text, cx| text.focus(window, cx));
                Source::Paste(text)
            }
        };
        let reading = {
            let (library, format) = (library.clone(), format.clone());
            let read = cx.background_spawn(async move { Known::read(&library, &format) });
            cx.spawn_in(window, async move |this, cx| {
                let known = read.await;
                this.update_in(cx, |this, window, cx| {
                    this.known = Some(known);
                    this.refresh(window, cx);
                })
                .ok();
            })
        };
        let mut this = DeckImport {
            library,
            format,
            dir,
            source,
            name,
            given: String::new(),
            known: None,
            choices: Choices::new(),
            draft: None,
            error: None,
            focus: cx.focus_handle(),
            _reading: reading,
            _inputs: inputs,
        };
        if let Source::File(..) = this.source {
            this.focus.focus(window, cx);
        }
        this.refresh(window, cx);
        this
    }

    /// Reads the list again and looks its cards up.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let list = match &self.source {
            Source::File(_, list) => Some(Ok(list.clone())),
            Source::Paste(text) => {
                let text = text.read(cx).value();
                (!text.trim().is_empty()).then(|| deck_list::parse(&text))
            }
        };
        self.draft = match (list, &self.known) {
            (None, _) => None,
            (Some(Err(err)), _) => {
                self.error = Some(format!("{err:#}"));
                None
            }
            (Some(Ok(list)), known) => {
                let name = list.name.clone();
                if name != self.given {
                    // The name typed in the box stays.
                    if self.name.read(cx).value().as_ref() == self.given {
                        self.name.update(cx, |input, cx| input.set_value(name.clone(), window, cx));
                    }
                    self.given = name;
                }
                known.as_ref().map(|known| Draft::new(list, &known.catalog, &self.choices))
            }
        };
        cx.notify();
    }

    /// Puts `text` in the box, as pasting does.
    #[cfg(any(test, feature = "screenshot"))]
    pub fn paste(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Source::Paste(input) = &self.source {
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        }
        self.refresh(window, cx);
    }

    /// What the dialog says under and over its preview.
    #[cfg(test)]
    pub fn says(&self) -> (Option<String>, Option<String>) {
        (self.waits_for(), self.error.clone())
    }

    /// Takes `pick` for every line called `name`.
    fn choose(&mut self, name: &str, pick: Option<Pick>, window: &mut Window, cx: &mut Context<Self>) {
        let name = matching::normal(name);
        match pick {
            Some(pick) => self.choices.insert(name, pick),
            None => self.choices.remove(&name),
        };
        self.refresh(window, cx);
    }

    /// Why Create Deck can't be pressed; `None` when it can.
    fn waits_for(&self) -> Option<String> {
        let Some(draft) = &self.draft else {
            return Some(match (&self.error, &self.source) {
                (Some(_), _) => "There is no deck in this list yet.".into(),
                (None, _) if self.known.is_none() => "Reading the format's cards…".into(),
                _ => "Paste a deck list first.".into(),
            });
        };
        match draft.unchosen()[..] {
            [] => None,
            [one] => Some(format!("Choose which {one} it is.")),
            [one, ..] => Some(format!("Choose which {one} it is, and {} more.", draft.unchosen().len() - 1)),
        }
    }

    /// Create Deck: one new deck, never over another.
    pub fn create(&mut self, cx: &mut Context<Self>) {
        if self.waits_for().is_some() {
            return;
        }
        let Some(draft) = &self.draft else { return };
        let (deck, capped) = draft.deck();
        let typed = self.name.read(cx).value().trim().to_owned();
        let name = if typed.is_empty() { deck.name.clone() } else { typed };
        match self.library.new_deck_from_in(&self.format.folder, &self.dir, &name, &deck) {
            Ok((key, _)) => {
                let read = draft.list.problems.iter().map(|problem| problem.message.clone());
                cx.emit(ImportEvent::Created(key, read.chain(capped).collect()));
            }
            Err(err) => {
                self.error = Some(format!("{err:#}"));
                cx.notify();
            }
        }
    }

    /// The buttons to choose with for a line, and what it becomes without.
    fn render_row(&self, ix: usize, row: &Row, known: &Known, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let (keys, ask, with_set) = match &row.found {
            Found::Choose(keys) => (keys.as_slice(), "In several sets. Which one?".to_owned(), false),
            Found::Missing(close) if close.is_empty() => {
                (&[][..], "Not in the format's sets: will be added as a card with only a name.".to_owned(), true)
            }
            Found::Missing(close) => (close.as_slice(), "Not in the format's sets. Did you mean…".to_owned(), true),
            _ => return div(),
        };
        let alternate_art = {
            let mut sets: Vec<String> = keys.iter().map(|key| known.label(key, false)).collect();
            sets.dedup();
            sets.len() < keys.len()
        };
        let button = |id: usize, label: String, on: bool| {
            small_button(("import-pick", ix * 100 + id), label.clone(), cx)
                .debug_selector(move || format!("import-pick {label}"))
                .when(on, |el| {
                    el.text_color(colors.text_accent)
                        .border_color(colors.border_focused)
                        .bg(colors.ghost_element_selected)
                })
        };
        let mut buttons = div().flex().flex_row().flex_wrap().gap_1();
        for (n, key) in keys.iter().enumerate() {
            let mut label = known.label(key, with_set);
            // Two cards of one name in one set: by their files.
            if !with_set && alternate_art {
                label = format!("{label}: {}", split_key(key).map_or(key.as_str(), |(_, id)| id));
            }
            let pick = Pick::Card(key.clone());
            let on = row.pick.as_ref() == Some(&pick);
            let name = row.entry.name.clone();
            buttons = buttons.child(button(n, label, on).on_click(cx.listener(move |this, _, window, cx| {
                this.choose(&name, Some(pick.clone()), window, cx);
            })));
        }
        if matches!(&row.found, Found::Missing(close) if !close.is_empty()) {
            let name = row.entry.name.clone();
            buttons = buttons.child(
                button(keys.len(), "Only the name".into(), row.is_missing())
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(&name, None, window, cx))),
            );
        }
        let line = row.entry.line.map(|line| format!("line {line}")).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .py_1()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1().child(format!("{} {}", row.entry.count, row.entry.name)))
                    .child(note(line, cx)),
            )
            .child(note(ask, cx))
            .when(!keys.is_empty(), |el| el.child(buttons))
    }

    fn render_preview(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let mut out = div().flex().flex_col().flex_1().min_w_0().gap_2();
        out = out.child(note("Name", cx)).child(Input::new(&self.name));
        let into = if self.dir.is_empty() { String::new() } else { format!(" ▸ {}", self.dir.replace('/', " ▸ ")) };
        out = out.child(note(format!("In {}{into}", self.format.name), cx));
        if let Some(error) = &self.error {
            out = out.child(div().text_color(colors.error).child(error.clone()));
        }
        let (Some(draft), Some(known)) = (&self.draft, &self.known) else { return out };
        let counts = Part::ALL.into_iter().filter(|&part| part == Part::Main || draft.count(part) > 0);
        let counts: Vec<String> = counts.map(|part| format!("{}: {}", part.title(), draft.count(part))).collect();
        out = out.child(div().debug_selector(|| "import-counts".into()).child(counts.join(" · ")));
        let attention = draft.attention();
        let mut rows = div().id("import-rows").flex().flex_col().flex_1().min_h_0().overflow_y_scroll();
        for problem in &draft.list.problems {
            let line = problem.line.map(|line| format!("Line {line}: ")).unwrap_or_default();
            rows = rows.child(div().py_1().text_color(colors.text_accent).child(format!("{line}{}", problem.message)));
        }
        for (ix, row) in attention.iter().take(MAX_SHOWN).enumerate() {
            rows = rows.child(self.render_row(ix, row, known, cx));
        }
        if attention.len() > MAX_SHOWN {
            rows = rows.child(note(format!("And {} more", attention.len() - MAX_SHOWN), cx));
        }
        let say = match (attention.len(), draft.list.problems.is_empty()) {
            (0, true) => "Every card is in the format's sets.".to_owned(),
            (0, false) => "Every card is in the format's sets. Not read as written:".to_owned(),
            (n, _) => format!("{} to look at:", crate::ui::count(n, "card", "cards")),
        };
        out.child(note(say, cx)).child(rows)
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "escape" => cx.emit(ImportEvent::Dismiss),
            "enter" if keys.modifiers.secondary() => self.create(cx),
            "enter" if matches!(self.source, Source::File(..)) => self.create(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for DeckImport {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let waits = self.waits_for();
        let title = match &self.source {
            Source::Paste(_) => "Paste Deck List".to_owned(),
            Source::File(name, _) => format!("Import {name}"),
        };
        let pasted = match &self.source {
            Source::Paste(text) => Some(
                div()
                    .debug_selector(|| "import-text".into())
                    .w(px(330.))
                    .flex_none()
                    .child(crate::textarea_keys::textarea(text)),
            ),
            Source::File(..) => None,
        };
        let wide = pasted.is_some();
        let body = div().flex().flex_row().gap_4().h(px(430.)).children(pasted).child(self.render_preview(cx));
        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(note(waits.clone().unwrap_or_default(), cx)))
            .child(
                small_button("import-cancel", "Cancel", cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Dismiss))),
            )
            .child(
                small_button("import-create", "Create Deck", cx)
                    .debug_selector(|| "import-create".into())
                    .when(waits.is_some(), |el| el.opacity(0.5))
                    .when(waits.is_none(), |el| {
                        el.border_color(colors.border_focused).bg(colors.ghost_element_selected)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            );
        div()
            .id("deck-import-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(60.))
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .child(
                div()
                    .debug_selector(|| "deck-import".into())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(if wide { 780. } else { 480. }))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .bg(colors.panel_background)
                    .border_1()
                    .border_color(colors.border)
                    .rounded(px(8.))
                    .shadow_lg()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(body)
                    .child(buttons),
            )
    }
}
