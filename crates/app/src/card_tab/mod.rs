//! A tab on one text file: a card in `card/`, a print run, an art style,
//! Markdown, or other TOML such as `set.toml` ([`kind`] says which views
//! each has). A card shows as a printed card (the preview) or as its TOML
//! in an editor; other TOML only as TOML. Edits write the file by themselves, [`AUTOSAVE_DELAY`]
//! after the last keystroke, as forska's buffers do; the preview follows
//! the text, keeping the last card that parsed while the TOML is invalid,
//! and draws it [`PREVIEW_DELAY`] after the last keystroke (`card_image`
//! keeps the last image until the new one is ready).

use crate::zoom::pt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use card::{Card, project};
use gpui_kit::component::input::{EditorState, InputEvent as EditorInputEvent, TabSize};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::project::Project;
use crate::theme;
use crate::workspace::resize;
use card::platform::Text;
use editor::render_code_editor;

mod art_style_menu;
mod art_versions;
mod card_parts;
mod completion;
mod editor;
mod fit;
mod flag;
mod goals_preview;
mod history_view;
mod keyword_preview;
pub mod kind;
mod lints;
mod lore;
mod markdown_view;
pub mod overlay;
mod play;
pub mod review_view;
pub mod rotation;
mod run_config;
mod run_config_view;
mod run_drag;
mod run_fields;
mod run_header;
mod run_list;
mod run_menu;
mod run_preview;
mod run_read;
mod run_state;
mod set_preview;
pub mod sheet_zoom;
pub mod sidebar;
mod sides;
mod style_preview;
mod toolbar;
pub mod zoom;

pub use art_style_menu::ArtStyleChoices;
pub use art_versions::{ArtBackendInfo, ArtBackendName, PendingArt};
pub use history_view::ago;
pub use kind::TabKind;
pub use play::PlayTab;
/// The print setup's controls, for the Print page ([`crate::print_page`]).
pub(crate) use run_config::{Control, print_section};
pub(crate) use run_menu::{Row, RunAction, apply as apply_run_action};
pub use run_state::CardPick;
pub use sidebar::CardCommand;

/// How long after the last edit the file is written: forska's and Zed's
/// `autosave.after_delay` default.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);
/// How long after the last keystroke the preview draws the card again.
pub const PREVIEW_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardView {
    /// A card's preview; the Print Run tab's List.
    Preview,
    /// The Print Run tab's Preview: the pages as they print.
    Sheet,
    Toml,
    /// The file's versions and their diffs ([`history_view`]).
    History,
    /// A card's or deck's review thread ([`review_view`]).
    Review,
    /// A print run's or booster file's configuration page
    /// ([`run_config_view`]), opened by the header's cog button.
    Configure,
}

/// Whether the tab's file is on disk as the editor has it.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveState {
    Saved,
    Pending,
    Failed(String),
}

/// Why a tab's file, there, couldn't be taken in to edit
/// ([`CardTab::unreadable`]).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Unreadable {
    /// Not UTF-8 text: shown with what isn't replaced, read-only.
    NotUtf8 { line: usize },
    /// Held by another program past the UI thread's moment: read again
    /// off it ([`CardTab::read_off_ui`]).
    Held,
    /// Not read at all: why.
    Failed(String),
}

impl Unreadable {
    fn of(err: &std::io::Error) -> Self {
        match card::platform::is_held(err) {
            true => Self::Held,
            false => Self::Failed(err.to_string()),
        }
    }

    /// What is so of the file, after its name ("bjara.toml isn't UTF-8
    /// text…"), and what to do.
    fn said(&self) -> String {
        match self {
            Self::NotUtf8 { line } => format!(
                "isn't UTF-8 text (line {line}): it is shown read-only, with what isn't UTF-8 as \u{fffd}, and \
                 nothing is saved over it. Save it as UTF-8 in another editor, and it opens here"
            ),
            Self::Held => "is held by another program (a cloud folder updating it?): shown empty until it can be \
                           read, and nothing is saved over it"
                .into(),
            Self::Failed(err) => format!("couldn't be read ({err}): shown empty, and nothing is saved over it"),
        }
    }
}

pub struct CardTab {
    path: PathBuf,
    project: Entity<Project>,
    /// What Constructed adds to the tab of a deck or a collection ([`play`]).
    play: Option<play::PlayState>,
    editor: Entity<EditorState>,
    /// The last text that parsed, as a card; `None` until one does.
    card: Option<Card>,
    /// The card the preview draws: [`Self::card`], [`PREVIEW_DELAY`]
    /// behind while typing.
    preview_card: Option<Card>,
    /// The side the preview shows: 0 the front, 1 a double-faced card's
    /// back ([`CardTab::flip`]).
    side: usize,
    /// Whether the preview shows both sides when they fit ([`sides`]).
    sides_state: sides::SidesState,
    /// How far the preview is turned, in quarter turns clockwise
    /// ([`rotation`]); the tab's own, not saved.
    turns: u8,
    /// The preview drawn in English though the set is in another
    /// language (the toolbar's EN/SV toggle); the tab's own, not saved.
    english: bool,
    /// The face the sidebar's art versions and card parts are for, on a
    /// card whose faces aren't sides (a split card's halves); a
    /// double-faced card's follows [`Self::side`] ([`CardTab::sidebar_face`]).
    art_face: usize,
    preview_task: Option<Task<()>>,
    /// Why the editor's text doesn't parse.
    parse_error: Option<String>,
    /// When the card's lints were last worked out (Unix seconds): on every
    /// change that parses ([`crate::lint_freshness`]).
    lints_checked: Option<i64>,
    /// Redraws now and then, so "checked 2 min ago" moves on.
    _tick: Option<Task<()>>,
    view: CardView,
    /// The versions of the card's art on disk, for the sidebar.
    art_versions: Vec<card::art_versions::ArtVersion>,
    /// Lints about the card's art, read from disk with its versions.
    art_lints: Vec<card::lint::Lint>,
    /// Art being generated for the card, shown after its versions.
    pending_art: Vec<PendingArt>,
    /// The art prompt "Generate art" draws, as a face and the prompt's
    /// index, picked when the face has several (`art_style_menu.rs`).
    art_prompt_pick: (usize, usize),
    /// The card's template part overrides, for the sidebar.
    parts: card_parts::PartsState,
    /// The art or part version (a path in the project) whose delete
    /// button was clicked, awaiting "Move to Archive", and its label.
    confirm_delete: Option<(String, SharedString)>,
    /// A print run as last parsed ([`run_state`]).
    run: Option<run_state::RunState>,
    /// Its reads in the background ([`run_read`]).
    run_reads: run_read::RunReads,
    /// What the last Generate couldn't do (no basic lands, …).
    run_notes: Vec<String>,
    /// The number fields ([`run_fields`]).
    run_inputs: run_fields::FieldInputs,
    /// The configuration page's way back ([`run_config_view`]).
    config: run_config_view::ConfigState,
    /// The List's collapsed groups.
    collapsed: std::collections::HashSet<usize>,
    /// The group "Add a card…" adds to.
    add_target: usize,
    /// The Print Run tab's Preview: hover ([`run_preview`]).
    sheet: run_preview::SheetState,
    /// A copy being dragged in the List or Preview ([`run_drag`]).
    drag: run_drag::DragState,
    /// The file's versions in the set's history ([`history_view`]).
    history: history_view::HistoryState,
    /// The card's review thread ([`review_view`]).
    review: review_view::ReviewState,
    /// The History view's diff, selectable.
    history_text: crate::selectable::Pane,
    /// The lints' messages, selectable.
    lint_text: crate::selectable::Pane,
    /// A card's linked lore pages, a lore page's referencing cards ([`lore`]).
    lore: lore::LoreState,
    /// A lore page's references being read.
    lore_task: Option<Task<()>>,
    /// An art style file as last parsed, and its Preview ([`style_preview`]).
    style_entry: Option<card::art_styles::StyleEntry>,
    style_view: Option<Entity<crate::art_styles_view::ArtStylesView>>,
    /// A keyword file as last parsed, and its Preview ([`keyword_preview`]).
    keyword_entry: Option<card::keywords::files::KeywordEntry>,
    keyword_view: Option<Entity<crate::keywords_view::KeywordsView>>,
    /// `goals.toml`'s Preview, the goal settings ([`goals_preview`]).
    goals_view: Option<Entity<crate::goals_view::GoalsView>>,
    /// `set.toml`'s Preview, made the first time it shows.
    set_toml_view: Option<Entity<crate::set_toml_view::SetTomlView>>,
    /// Whether the art backend is shown a style's reference images.
    takes_references: bool,
    /// The workspace, whose art batch the style's Preview shows.
    workspace: Option<WeakEntity<crate::workspace::Workspace>>,
    /// The file's text as last read or written.
    disk_text: String,
    /// The file was deleted outside the app: the tab keeps its text but
    /// doesn't write it (which would bring the file back) until the file
    /// comes back or [`Self::restore`] is clicked.
    deleted: bool,
    save: SaveState,
    /// Whether the tab has written its file, so "Saved" means a write,
    /// not merely an open.
    wrote: bool,
    save_task: Option<Task<()>>,
    /// The tab menu's "Make Tab Read-Only": the TOML view takes no edits.
    read_only: bool,
    /// Why the file, there when the tab opened, couldn't be read
    /// ([`Self::unreadable`]).
    unreadable: Option<Unreadable>,
    /// Reading the file again off the UI thread, after the UI thread found
    /// it held by another program ([`Self::read_off_ui`]).
    reread: Option<Task<()>>,
    /// Counts the tab's writes and its reloads in place: a read off the UI
    /// thread started before either is out of date when it comes back.
    reads: u64,
    /// Whether the person typed since the tab last wrote its file (rather
    /// than the agent or a command setting its text, [`Self::set_text`]).
    typed: bool,
    /// The tab's body as last drawn ([`fit`]).
    measured: fit::Measured,
    /// The sidebar toggle asked for the sidebar in a pane too narrow for
    /// it ([`CardTab::toggle_sidebar`]).
    sidebar_forced: bool,
    _subscriptions: Vec<Subscription>,
}

impl CardTab {
    /// A tab on `path`, read from disk; card files open on the preview. A
    /// file not there opens empty, to be written; one there that can't be
    /// read (not UTF-8, not readable, not downloaded from a cloud folder,
    /// not a regular file) opens empty too, but says why, takes no edits
    /// and never saves over the file ([`Self::unreadable`]).
    #[cfg(test)]
    pub fn open(path: PathBuf, project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::open_with(path, project, None, window, cx)
    }

    /// [`Self::open`], with `play`'s Preview when it is a deck or a collection
    /// of the Play library.
    pub fn open_with(
        path: PathBuf,
        project: Entity<Project>,
        play: Option<PlayTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let read = card::platform::read_text_lossy(&path);
        // Held by another program past the UI thread's moment: read again
        // off it, below.
        let held = read.as_ref().is_err_and(card::platform::is_held);
        let (text, unreadable) = match read {
            Ok(Text::Utf8(text)) => (text, None),
            Ok(Text::NotUtf8 { lossy, line }) => (lossy, Some(Unreadable::NotUtf8 { line })),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (String::new(), None),
            Err(err) => (String::new(), Some(Unreadable::of(&err))),
        };
        let is_toml = path.extension().is_some_and(|ext| ext == "toml");
        let editor = cx.new(|cx| {
            let editor = EditorState::new(window, cx);
            let mut editor = if is_toml { editor.language("toml") } else { editor };
            if TabKind::of(&path) == TabKind::Card {
                editor.lsp_mut().completion_provider =
                    Some(std::rc::Rc::new(completion::CardCompletions(project.clone())));
            }
            editor
                .tab_size(TabSize { tab_size: 2, hard_tabs: false })
                .soft_wrap(true)
                .line_number(true)
                .default_value(text.clone())
        });
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::handle_editor_event),
            cx.observe(&project, |_, _, cx| cx.notify()),
        ];
        let play = play.map(|play| play::PlayState::new(play, cx));
        let preview = play.is_some() || TabKind::of(&path).opens_on_preview(&text);
        let mut tab = Self {
            path,
            project,
            play,
            editor,
            card: None,
            preview_card: None,
            side: 0,
            sides_state: Default::default(),
            turns: 0,
            english: false,
            art_face: 0,
            preview_task: None,
            parse_error: None,
            lints_checked: None,
            _tick: None,
            view: if preview { CardView::Preview } else { CardView::Toml },
            art_versions: Vec::new(),
            art_lints: Vec::new(),
            pending_art: Vec::new(),
            art_prompt_pick: (0, 0),
            parts: Default::default(),
            confirm_delete: None,
            run: None,
            run_reads: Default::default(),
            run_notes: Vec::new(),
            run_inputs: Default::default(),
            config: Default::default(),
            collapsed: Default::default(),
            add_target: 0,
            sheet: Default::default(),
            drag: Default::default(),
            history: Default::default(),
            review: Default::default(),
            history_text: crate::selectable::Pane::new(cx),
            lint_text: crate::selectable::Pane::new(cx),
            lore: Default::default(),
            lore_task: None,
            style_entry: None,
            style_view: None,
            keyword_entry: None,
            keyword_view: None,
            goals_view: None,
            set_toml_view: None,
            takes_references: true,
            workspace: None,
            disk_text: text.clone(),
            deleted: false,
            save: SaveState::Saved,
            wrote: false,
            save_task: None,
            reread: None,
            reads: 0,
            typed: false,
            read_only: false,
            unreadable,
            measured: Default::default(),
            sidebar_forced: false,
            _subscriptions: subscriptions,
        };
        tab.follow_play(window, cx);
        tab.parse(&text, cx);
        tab.preview_card = tab.card.clone();
        tab.refresh_art_versions(cx);
        tab.refresh_lore(cx);
        tab.refresh_review(cx);
        if held {
            tab.read_off_ui(window, cx);
        }
        if tab.has_review() {
            tab._tick = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(30)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
        tab
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Points the tab at its file's new name after a rename.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path;
    }

    pub fn is_card(&self) -> bool {
        project::is_card_file(&self.path)
    }

    /// What the file is, and so which views the tab has.
    pub fn kind(&self) -> TabKind {
        match self.play_tab() {
            Some(PlayTab::Deck(_)) => TabKind::Deck,
            Some(PlayTab::Collection(_)) => TabKind::Collection,
            Some(PlayTab::Format(_)) => TabKind::Format,
            None => TabKind::of(&self.path),
        }
    }

    /// The card as its text last parsed.
    /// The card the tab's file holds: none when the tab couldn't read its
    /// file ([`Self::file_text`]).
    pub fn card(&self) -> Option<&Card> {
        self.card.as_ref().filter(|_| self.unreadable.is_none())
    }

    pub fn parse_error(&self) -> Option<&str> {
        self.parse_error.as_deref()
    }

    pub fn save_state(&self) -> &SaveState {
        &self.save
    }

    /// Why the tab's file, there when the tab opened, couldn't be read:
    /// the tab shows it empty, takes no edits and saves nothing over the
    /// file, until the file changes and reads.
    pub fn unreadable(&self) -> Option<String> {
        self.unreadable.as_ref().map(Unreadable::said)
    }

    /// Whether the tab has written its file since it opened.
    pub fn has_written(&self) -> bool {
        self.wrote
    }

    /// Whether the tab's file was deleted outside the app.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    /// The tab's text not written after its file was deleted outside the
    /// app (a deleted file isn't written again but by Restore), and whether
    /// the person typed it (else the agent or a command set it): closing
    /// the tab or quitting would drop it (`Workspace::keep_unsaved_of_deleted`).
    pub fn unsaved_of_deleted(&self, cx: &App) -> Option<(String, bool)> {
        (self.deleted && self.save == SaveState::Pending).then(|| (self.shown_text(cx), self.typed))
    }

    /// The tab's unwritten text was kept elsewhere (the archive): nothing
    /// left to write.
    pub fn kept_elsewhere(&mut self) {
        self.save_task = None;
        self.save = SaveState::Saved;
    }

    pub fn view(&self) -> CardView {
        self.view
    }

    /// What the tab's editor shows: for display, and the tab's own use.
    /// Not the file's text when the tab couldn't read its file (then
    /// [`Self::file_text`] is none): never hand it on as the file's.
    pub fn shown_text(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    /// The file's text as the tab has it (its edits, written or not), for
    /// whatever reads or rewrites the file through the tab: none when the
    /// tab couldn't read its file, whose shown text is no text of the file
    /// (empty, or a file that isn't UTF-8 with what isn't replaced), so
    /// nothing worked out from it is written over the file or sent.
    pub fn file_text(&self, cx: &App) -> Option<String> {
        self.unreadable.is_none().then(|| self.shown_text(cx))
    }

    /// The text selected in the card's editor, when any (for the agent:
    /// "this" may mean it).
    pub fn selected_text(&self, cx: &App) -> Option<String> {
        if !self.is_card() || self.unreadable.is_some() {
            return None;
        }
        let text = self.editor.read(cx).selected_text().to_string();
        (!text.trim().is_empty()).then_some(text)
    }

    /// The tab's title: the card's name as the app lists it (in the set's
    /// language, [`crate::card_names`]), or the file's name.
    pub fn title(&self, cx: &App) -> SharedString {
        match self.play_tab() {
            Some(PlayTab::Deck(deck)) => return deck.read(cx).deck_name().into(),
            Some(PlayTab::Collection(page)) => {
                return format!("{} · {}", page.read(cx).collection_name(), card::play::COLLECTION_FILE).into();
            }
            Some(PlayTab::Format(page)) => {
                return format!("{} · {}", page.read(cx).collection_name(), card::play::FORMAT_FILE).into();
            }
            None => {}
        }
        if self.is_run() {
            return match self.run.as_ref().map(|s| s.run.recipe.name.clone()).filter(|n| !n.is_empty()) {
                Some(name) => name.into(),
                None => self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default().into(),
            };
        }
        match &self.card {
            Some(card) if !card.name.is_empty() => {
                crate::card_names::locale(&self.project.read(cx).set).name(card).to_string().into()
            }
            _ => self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default().into(),
        }
    }

    /// The tab's tooltip: its title, with a card's English name after it
    /// when the title is in the set's language ("Jätten från Hesterslid ·
    /// Giant of Hesterslid"), and a deck's folder ("Burn · Aggro/Red").
    pub fn title_tip(&self, cx: &App) -> SharedString {
        let title = self.title(cx);
        let key = self.deck().and_then(|deck| deck.read(cx).key());
        if let Some((_, stem)) = key.and_then(card::play::split_key).filter(|(_, stem)| stem.contains('/')) {
            return format!("{title} · {}", card::decks::dir_of(stem)).into();
        }
        let names = crate::card_names::locale(&self.project.read(cx).set);
        match self
            .card
            .as_ref()
            .filter(|_| self.is_card())
            .and_then(|card| crate::card_names::english_hint(names, card))
        {
            Some(english) => format!("{title} · {english}").into(),
            None => title,
        }
    }

    /// Switches between the preview and the TOML (other TOML, such as
    /// `set.toml`, has no preview); the Print Run tab goes round List,
    /// Preview, TOML.
    pub fn toggle_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match self.view {
            CardView::Preview if self.is_run() => CardView::Sheet,
            CardView::Preview | CardView::Sheet | CardView::Configure => CardView::Toml,
            CardView::Toml | CardView::History | CardView::Review if self.kind().has_preview() => CardView::Preview,
            CardView::Toml | CardView::History | CardView::Review => CardView::Toml,
        };
        self.set_view(view, window, cx);
    }

    pub fn set_view(&mut self, view: CardView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        if view == CardView::History && self.history.selected.is_none() {
            self.select_default_version(cx);
        }
        if view == CardView::Review {
            self.review_opened();
        }
        if view == CardView::Toml {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    pub(crate) fn reload_card_types(&mut self, cx: &mut Context<Self>) {
        let types = &self.project.read(cx).set.card_types;
        for card in self.card.iter_mut().chain(self.preview_card.iter_mut()) {
            card.types = types.clone();
        }
        cx.notify();
    }

    fn parse(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.is_run() {
            self.parse_run(text, cx);
            return;
        }
        if self.kind() == TabKind::ArtStyle {
            self.parse_style(text);
            return;
        }
        if self.kind() == TabKind::Keyword {
            self.parse_keyword(text);
            return;
        }
        if self.kind() == TabKind::Deck {
            self.parse_error = card::decks::DeckFile::parse(text).err().map(|err| format!("{err:#}"));
            return;
        }
        if self.kind() == TabKind::Goals {
            self.parse_error = card::goals::from_toml(text).err().map(|err| describe_error(text, &err));
            return;
        }
        if !self.is_card() {
            let name = self.path.file_name().unwrap_or_default();
            self.parse_error = if self.path.starts_with(self.project.read(cx).root.join(card::card_types::DIR))
                && self.path.extension().is_some_and(|ext| ext == "toml")
            {
                card::card_types::Definition::parse(text).err().map(|e| e.to_string())
            } else if name == project::SET_FILE {
                card::SetMeta::from_toml(text).err().map(|err| err.message().to_string())
            } else if self.path.extension().is_some_and(|ext| ext == "toml") {
                toml::from_str::<toml::Table>(text).err().map(|err| describe_error(text, &err))
            } else {
                None
            };
            return;
        }
        match self.project.read(cx).set.parse_card(text) {
            Ok(card) => {
                self.card = Some(card.clone());
                self.parse_error = None;
                self.lints_checked = Some(card::archive::now());
                if self.preview_task.is_none() {
                    self.preview_card = Some(card);
                }
            }
            Err(err) => self.parse_error = Some(describe_error(text, &err)),
        }
    }

    fn handle_editor_event(
        &mut self,
        editor: &Entity<EditorState>,
        event: &EditorInputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let EditorInputEvent::Change = event {
            self.typed = true;
            let text = editor.read(cx).text().to_string();
            if crate::card_image::logging() {
                crate::card_image::log(format_args!("edit in {}", self.path.display()));
            }
            // Typing: the preview follows once the keys stop for a moment.
            self.preview_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PREVIEW_DELAY).await;
                this.update(cx, |this, cx| {
                    this.preview_task = None;
                    this.preview_card = this.card.clone();
                    this.refresh_lore(cx);
                    cx.notify();
                })
                .ok();
            }));
            self.parse(&text, cx);
            if self.deck().is_some() {
                // The deck's own save writes it; its other tabs follow it.
                self.deck_typed(&text, cx);
                return cx.notify();
            }
            self.refresh_art_versions(cx);
            self.schedule_save(cx);
            cx.emit(CardCommand::Edited);
            cx.notify();
        }
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save = SaveState::Pending;
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            this.update(cx, |this, cx| this.write_now(cx)).ok();
        }));
    }

    /// Writes the editor's text to the file if it differs from what is
    /// there; the tab's close and the app's quit call this too.
    pub fn write_now(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        if let Some(deck) = self.deck() {
            return deck.clone().update(cx, |deck, cx| deck.save_now(cx));
        }
        let text = self.shown_text(cx);
        if self.deleted || (text == self.disk_text && self.save == SaveState::Saved) {
            return;
        }
        if let Some(why) = &self.unreadable {
            let name = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            self.save = SaveState::Failed(format!("{name} {}", why.said()));
            cx.notify();
            return;
        }
        match project::atomic_write(&self.path, &text) {
            Ok(()) => {
                // A read off the UI thread started before has the file as
                // it was: dropped.
                self.reads += 1;
                self.reread = None;
                self.typed = false;
                self.disk_text = text;
                self.save = SaveState::Saved;
                self.wrote = true;
                // Not a version yet: the History tab's "•" until the commit.
                self.history.uncommitted = true;
            }
            Err(err) => self.save = SaveState::Failed(err.to_string()),
        }
        cx.notify();
    }

    /// Takes in the file's text after it changed on disk (another editor,
    /// the agent), unless it is what the tab wrote or the tab has edits
    /// not yet written, which win. A file gone shows as deleted; when it
    /// comes back, the tab follows it again.
    pub fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(deck) = self.deck() {
            return deck.clone().update(cx, |deck, cx| deck.poll_now(cx));
        }
        if self.is_run() {
            // The cards it prints may have changed.
            let text = self.shown_text(cx);
            self.parse_run(&text, cx);
            cx.notify();
        }
        let read = card::platform::read_text_lossy(&self.path);
        if read.as_ref().is_err_and(card::platform::is_held) {
            // Held by another program past the UI thread's moment: read
            // again off it, the tab as it is meanwhile.
            if self.reread.is_none() {
                self.read_off_ui(window, cx);
            }
            return;
        }
        // Read in place: a read off the UI thread started before is older.
        self.reads += 1;
        self.reread = None;
        self.take_read(read, window, cx);
    }

    /// Reads the tab's file off the UI thread, waiting the full moment for
    /// another program to let it go ([`card::platform::read_text_patiently`]),
    /// and takes what it reads in ([`Self::take_read`]). Held still, the tab
    /// stays as it is until the watcher next sees the set change.
    fn read_off_ui(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (path, started) = (self.path.clone(), self.reads);
        let read = cx
            .background_executor()
            .spawn(async move { card::platform::patiently(|| card::platform::read_text_lossy(&path)) });
        self.reread = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            this.update_in(cx, |this, window, cx| {
                this.reread = None;
                // The tab wrote its file, or read it in place, since: what
                // this read is older than what the tab has.
                if this.reads == started {
                    this.take_read(read, window, cx);
                }
            })
            .ok();
        }));
    }

    /// Takes in what reading the tab's file gave ([`Self::reload_from_disk`]).
    fn take_read(&mut self, read: std::io::Result<Text>, window: &mut Window, cx: &mut Context<Self>) {
        let text = match read {
            Ok(Text::Utf8(text)) => text,
            // Not UTF-8 (still, or now): shown read-only, its text as it is
            // now, unless the tab has edits not yet written, which win as
            // ever (written as UTF-8 over it).
            Ok(Text::NotUtf8 { lossy, line }) => {
                if self.unreadable.is_none() && self.save == SaveState::Pending {
                    return;
                }
                self.unreadable = Some(Unreadable::NotUtf8 { line });
                self.deleted = false;
                self.save_task = None;
                self.save = SaveState::Saved;
                self.disk_text = lossy.clone();
                if self.shown_text(cx) != lossy {
                    self.editor.update(cx, |editor, cx| editor.set_value(lossy.clone(), window, cx));
                    self.parse(&lossy, cx);
                    self.refresh_art_versions(cx);
                    self.refresh_lore(cx);
                }
                cx.notify();
                return;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if !self.deleted {
                    self.deleted = true;
                    self.save_task = None;
                    cx.notify();
                }
                return;
            }
            Err(_) => return,
        };
        // It reads now: the disk's text wins over anything the tab was
        // given meanwhile (it never saw the file), and the file is back if
        // it was moved out to be fixed.
        let was_unreadable = self.unreadable.take().is_some();
        if was_unreadable {
            self.deleted = false;
            self.save_task = None;
            self.save = SaveState::Saved;
            self.disk_text = text.clone();
            self.editor.update(cx, |editor, cx| editor.set_value(text.clone(), window, cx));
            self.parse(&text, cx);
            self.refresh_art_versions(cx);
            self.refresh_lore(cx);
            cx.notify();
            return;
        }
        if std::mem::take(&mut self.deleted) {
            cx.notify();
            if self.save == SaveState::Pending {
                // Edits made while it was gone win, as any unwritten edits do.
                self.schedule_save(cx);
                return;
            }
            self.disk_text.clear();
        }
        if text == self.disk_text || self.save == SaveState::Pending {
            return;
        }
        self.disk_text = text.clone();
        if self.shown_text(cx) != text {
            // The caret stays where it was (a renumbered `collector_number`
            // line doesn't move it to the top).
            self.editor.update(cx, |editor, cx| {
                let cursor = editor.cursor_position();
                editor.set_value(text.clone(), window, cx);
                editor.set_cursor_position(cursor, window, cx);
            });
            self.parse(&text, cx);
            self.refresh_art_versions(cx);
            self.refresh_lore(cx);
        }
        cx.notify();
    }

    /// Writes the tab's text back to its deleted file.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        self.deleted = false;
        self.save = SaveState::Pending;
        self.write_now(cx);
    }

    /// Replaces the text, as the agent's edits do, and writes it soon.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
        self.parse(text, cx);
        if self.deck().is_some() {
            self.deck_typed(text, cx);
            return cx.notify();
        }
        self.refresh_art_versions(cx);
        self.refresh_lore(cx);
        self.schedule_save(cx);
        cx.emit(CardCommand::Edited);
        cx.notify();
    }

    /// Shows the text another tab on the same file has (after a split),
    /// without writing it: that tab does.
    pub fn mirror_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
        self.parse(text, cx);
        self.refresh_art_versions(cx);
        self.refresh_lore(cx);
        cx.notify();
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Makes the TOML view take edits or not; the preview is the same.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        cx.notify();
    }

    /// How many ways the preview shows the card ([`Card::views`]): 2 for
    /// a double-faced card, and for a flip card (the second upside down).
    fn sides(&self) -> usize {
        self.preview_card.as_ref().map_or(1, Card::views)
    }

    /// Shows the other side of a double-faced card in the preview, or when
    /// both fit goes round both, the front and the back ([`sides::flip_step`])
    /// (switching to the preview if the TOML is showing).
    pub fn flip(&mut self, cx: &mut Context<Self>) {
        if !self.is_card() || self.sides() < 2 {
            return;
        }
        let fit = self.view == CardView::Preview && self.both_fit(cx);
        (self.sides_state.both, self.side) = sides::flip_step(fit, self.sides_state.both, self.side, self.sides());
        self.view = CardView::Preview;
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// Whether the card has a back side to show: a double-faced card (not
    /// a flip card, whose other half is the card upside down).
    pub fn has_back(&self) -> bool {
        self.is_card() && self.preview_card.as_ref().is_some_and(|card| card.sides() > 1)
    }

    /// What the Card menu enables for this card, as the sidebar does.
    pub fn menu_facts(&self, cx: &App) -> crate::commands::CardFacts {
        let mut facts =
            crate::commands::CardFacts::of(self.card.as_ref(), self.sidebar_face(), self.has_back(), self.shows_back());
        facts.both_fit = self.view == CardView::Preview && self.both_fit(cx);
        facts.shows_both = facts.both_fit && self.sides_state.both;
        facts
    }

    /// Whether the preview shows the back side.
    pub fn shows_back(&self) -> bool {
        self.has_back() && self.side % self.sides() == 1
    }

    /// Whether the card is a flip card (Kamigawa's two halves).
    pub fn is_flip_layout(&self) -> bool {
        self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip)
    }

    /// Turns the preview a quarter, clockwise or not (switching to the
    /// preview if the TOML is showing).
    pub fn rotate(&mut self, clockwise: bool, cx: &mut Context<Self>) {
        if !self.is_card() {
            return;
        }
        self.turns = if clockwise { rotation::clockwise(self.turns) } else { rotation::counterclockwise(self.turns) };
        self.view = CardView::Preview;
        cx.notify();
    }

    /// The faces the sidebar switches between: those with art of their own
    /// ([`Card::face_wants_art`]); just the front for most cards.
    pub fn art_faces(&self) -> Vec<usize> {
        let Some(card) = &self.card else { return vec![0] };
        (0..card.face_count()).filter(|&ix| card.face_wants_art(ix)).collect()
    }

    /// The face the sidebar's art versions, "Generate art" and card parts
    /// work on: the side the preview shows of a double-faced card, else
    /// the face picked in the sidebar.
    pub fn sidebar_face(&self) -> usize {
        let faces = self.art_faces();
        let face = match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side % card.sides().max(1),
            _ => self.art_face,
        };
        if faces.contains(&face) { face } else { 0 }
    }

    /// Picks the face the sidebar works on; a double-faced card's preview
    /// turns to it.
    pub fn set_sidebar_face(&mut self, face: usize, cx: &mut Context<Self>) {
        match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side = face,
            _ => self.art_face = face,
        }
        self.confirm_delete = None;
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// The sidebar's face as a card of its own ([`Card::face`]).
    pub fn sidebar_card(&self) -> Option<Card> {
        self.card.as_ref()?.face(self.sidebar_face())
    }

    /// The set the preview draws with: the project's, in English when the
    /// tab's EN toggle is on.
    pub(super) fn preview_set(&self, cx: &App) -> card::SetMeta {
        let set = &self.project.read(cx).set;
        if self.english && !set.locale.is_english() { set.in_english() } else { set.clone() }
    }

    /// Whether the set is in another language than English, so the
    /// preview can be switched to English.
    pub(super) fn translated_set(&self, cx: &App) -> bool {
        !self.project.read(cx).set.locale.is_english()
    }

    /// Draws the preview in English, or in the set's language again.
    pub(super) fn toggle_english(&mut self, cx: &mut Context<Self>) {
        self.english = !self.english;
        cx.notify();
    }

    fn render_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = self.preview_width(cx);
        let (set, root) = (self.preview_set(cx), self.project.read(cx).root.clone());
        let both = self.both_layout(cx);
        let body = match (&self.preview_card, both) {
            (Some(card), Some(both)) => self.render_both(card, both, window, cx),
            (Some(card), None) => {
                let slot = format!("preview:{}", self.path.display());
                let side = self.side % card.views();
                let slot = format!("{slot}:{side}");
                if self.turns == 0 {
                    let image = crate::card_image::view_side(card, &set, &root, width, side, slot, window, cx);
                    overlay::wrap(image, card, side, &self.path, &root, width, window, cx)
                } else {
                    // The layout overlay is drawn upright only.
                    let turns = self.turns;
                    crate::card_image::view_side_turned(card, &set, &root, width, side, turns, slot, window, cx)
                }
            }
            (None, _) => div()
                .text_color(colors.text_muted)
                .child(format!(
                    "This card's TOML doesn't parse yet; switch to TOML ({}) to fix it.",
                    crate::keys::label("secondary-e")
                ))
                .into_any_element(),
        };
        // The card at its size, centered in a box that is the pane's size or,
        // when the card is larger, the card's, so it scrolls rather than
        // being pushed off the top and left.
        div()
            .id("card-preview")
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .overflow_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex_none()
                    .min_w_full()
                    .min_h_full()
                    .p_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().flex_none().child(body)),
            )
            .into_any_element()
    }
}

impl CardTab {
    /// Says the file is gone, with a button to write it back.
    fn render_deleted_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let name = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(colors.border_variant)
            .bg(colors.error.opacity(0.15))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .child(format!(
                "{name} was deleted outside the app. This tab keeps its text but won't \
                 write it unless you restore the file; it follows the file again if it comes back."
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("restore-file")
                    .flex_none()
                    .px_2()
                    .py(px(1.))
                    .rounded(pt(4.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.element_background)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.restore(cx)))
                    .child("Restore file"),
            )
    }
}

/// `err`'s message with its line, as `line 3: expected …`.
fn describe_error(text: &str, err: &toml::de::Error) -> String {
    let message = err.message().trim().to_string();
    match err.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message,
    }
}

impl Focusable for CardTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle(cx)
    }
}

impl Render for CardTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_run() {
            self.sync_run_fields(window, cx);
        }
        let content = match self.view {
            CardView::Preview if self.is_run() => self.render_run_list(window, cx),
            CardView::Preview if self.is_markdown() => self.render_markdown(cx),
            CardView::Preview if self.kind() == TabKind::ArtStyle => self.render_style_preview(cx),
            CardView::Preview if self.kind() == TabKind::Keyword => self.render_keyword_preview(window, cx),
            CardView::Preview if self.kind() == TabKind::Goals => self.render_goals_preview(window, cx),
            CardView::Preview if self.play.is_some() => self.render_play_preview(cx),
            CardView::Preview if self.kind() == TabKind::Set => self.render_set_preview(window, cx),
            // A tab renamed to a file with no preview.
            CardView::Preview if !self.kind().has_preview() => {
                render_code_editor(&self.editor, self.read_only || self.unreadable.is_some(), cx).into_any_element()
            }
            CardView::Preview => self.render_preview(window, cx),
            CardView::Sheet => self.render_run_preview(window, cx),
            CardView::Toml => {
                render_code_editor(&self.editor, self.read_only || self.unreadable.is_some(), cx).into_any_element()
            }
            CardView::History => self.render_history_view(window, cx),
            CardView::Review => self.render_review_view(window, cx),
            CardView::Configure => self.render_run_config(cx),
        };
        let sidebar = self.shows_sidebar(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .when(self.deleted, |el| el.child(self.render_deleted_banner(cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(self.measure(cx))
                    .id("card-tab-body")
                    .on_drag_move(cx.listener(|_, event: &DragMoveEvent<resize::Drag>, window, cx| {
                        if *event.drag(cx) != resize::Drag::CardSidebar {
                            return;
                        }
                        let wanted = f32::from(event.bounds.right() - event.event.position.x);
                        let room = f32::from(event.bounds.size.width);
                        resize::set_shown_sidebar_width(resize::clamp_width(wanted, room, 0.), cx);
                        window.refresh();
                    }))
                    .child(div().flex_1().min_w_0().h_full().child(content))
                    .when(sidebar, |el| {
                        el.child(resize::handle(
                            "card-sidebar-handle",
                            Axis::Horizontal,
                            resize::Drag::CardSidebar,
                            |window, cx| {
                                resize::set_sidebar_width(resize::CARD_SIDEBAR_DEFAULT, cx);
                                window.dispatch_action(Box::new(crate::workspace::SaveWidths), cx);
                                window.refresh();
                            },
                            cx,
                        ))
                        .child(if let Some(deck) = self.deck().cloned() {
                            self.render_deck_sidebar(&deck, window, cx)
                        } else if self.is_card() {
                            self.render_sidebar(cx).into_any_element()
                        } else {
                            self.render_lore_sidebar(cx).into_any_element()
                        })
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_wrong_type_shows_the_field_and_its_line() {
        let text = "name = \"Bear\"\n\n[[faces]]\nname = \"Cub\"\npower = true\n";
        let err = card::Card::from_toml(text).unwrap_err();
        assert_eq!(
            super::describe_error(text, &err),
            "line 5: `power` in [[faces]] table 1 should be text like \"3\" or \"*\", or a number, found `true`"
        );
    }
}
