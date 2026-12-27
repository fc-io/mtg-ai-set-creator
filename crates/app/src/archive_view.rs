//! The Archive tab (Set ▸ Archive…): what the app deleted, newest first
//! (`card::archive`, in `<set>/.mtg/archive/`), each with a thumbnail (the
//! image, or the card drawn), its name, where it was and when it went.
//! Restore puts it back (cards optionally reopen in a tab), Delete for
//! good moves it to the macOS Trash, and "Empty Archive…" does that to
//! all of them after asking. The workspace carries these out
//! ([`ArchiveEvent`]) and calls [`ArchiveView::reload`] after each change.
//! The entries' details are selectable text ([`crate::selectable`]).

use crate::zoom::pt;
use std::path::{Path, PathBuf};

use card::Card;
use card::archive::{Archive, Entry, Kind};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::project::Project;
use crate::selectable;
use crate::theme;
use crate::ui::small_button;

const THUMB_WIDTH: Pixels = px(96.);
/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/archive";

pub enum ArchiveEvent {
    /// Restore the entry; open its tab too (cards).
    Restore { id: String, open: bool },
    /// Move the entry to the macOS Trash.
    DeleteForGood(String),
    /// Ask, then move every entry to the Trash.
    Empty,
}

pub struct ArchiveView {
    project: Entity<Project>,
    path: PathBuf,
    entries: Vec<Entry>,
    /// Archived cards, parsed, for their thumbnails.
    cards: Vec<Option<Card>>,
    text: crate::selectable::Pane,
}

/// What the archive holds: its entries, newest first, and each archived
/// card parsed, for its thumbnail.
#[derive(Clone, Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub cards: Vec<Option<Card>>,
}

impl Listing {
    /// Reads the set's archive (every entry and archived card).
    pub fn read(root: &std::path::Path) -> Listing {
        let archive = Archive::new(root);
        let entries = archive.list();
        let cards = entries
            .iter()
            .map(|entry| {
                (entry.kind == Kind::Card)
                    .then(|| std::fs::read_to_string(archive.file_path(entry)).ok())
                    .flatten()
                    .and_then(|text| Card::from_toml(&text).ok())
            })
            .collect();
        Listing { entries, cards }
    }
}

impl Listing {
    /// Reads the Play library's archive for Constructed: its decks (its
    /// deleted games are on the Games page), none drawn as a card.
    pub fn read_decks(root: &std::path::Path) -> Listing {
        let mut entries = Archive::new(root).list();
        entries.retain(card::play::is_deck_entry);
        let cards = vec![None; entries.len()];
        Listing { entries, cards }
    }
}

impl EventEmitter<ArchiveEvent> for ArchiveView {}

impl ArchiveView {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let path = project.read(cx).root.join(TAB_FILE);
        let mut view =
            Self { project, path, entries: Vec::new(), cards: Vec::new(), text: crate::selectable::Pane::new(cx) };
        view.reload(cx);
        view
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// The entries it lists.
    #[cfg(test)]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Reads the archive again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let listing = Listing::read(&self.project.read(cx).root);
        self.set_listing(listing, cx);
    }

    /// Shows `listing`, read in the background.
    pub fn set_listing(&mut self, listing: Listing, cx: &mut Context<Self>) {
        self.entries = listing.entries;
        self.cards = listing.cards;
        cx.notify();
    }

    /// Entry `ix`'s picture: its card, its image, or its kind. `set`,
    /// `root` and `archive` are the project's, read once for every entry.
    fn thumbnail(
        &self,
        ix: usize,
        (set, root, archive): (&card::SetMeta, &Path, &Archive),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let entry = &self.entries[ix];
        let file = archive.file_path(entry);
        let thumb = crate::zoom::scaled(THUMB_WIDTH, cx);
        let frame = div().w(thumb).h(thumb * 1.4).flex_none().flex().items_center().justify_center();
        if let Some(card) = &self.cards[ix] {
            let slot = format!("archive:{}", entry.id);
            return frame.child(crate::card_image::view(card, set, root, thumb, slot, window, cx)).into_any_element();
        }
        if card::art_versions::is_image(&file) {
            return frame
                .child(crate::live_image::file_img(file, cx).size_full().object_fit(ObjectFit::Contain))
                .into_any_element();
        }
        frame
            .rounded(pt(4.))
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .child(entry.file_name().rsplit('.').next().unwrap_or_default().to_uppercase())
            .into_any_element()
    }
}

/// " · with 2 art versions": the files archived with an entry's own.
fn with_files(with: &[String]) -> String {
    if with.is_empty() { String::new() } else { format!(" · with {}", card::card_bundle::describe_files(with)) }
}

impl Render for ArchiveView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let now = card::archive::now();
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let archive = Archive::new(&root);
        let this = &*self;
        let rows: Vec<AnyElement> = (0..this.entries.len())
            .map(|ix| {
                let entry = &this.entries[ix];
                let thumb = this.thumbnail(ix, (&set, &root, &archive), window, cx);
                let name = entry.card.clone().unwrap_or_else(|| entry.file_name().to_string());
                let id = entry.id.clone();
                let text_id = |part: &str| SharedString::from(format!("archived-{part}-{id}"));
                let is_card = entry.kind == Kind::Card;
                let fixed = match entry.fixups.len() {
                    0 => String::new(),
                    1 => format!(" · changed {}", entry.fixups[0].file),
                    n => format!(" · changed {n} files"),
                };
                div()
                    .id(SharedString::from(format!("archived-{}", entry.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .child(thumb)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(theme::TEXT_UI_SIZE)
                                    .text_color(colors.text)
                                    .child(selectable::text(text_id("name"), name)),
                            )
                            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(
                                selectable::text(
                                    text_id("was"),
                                    format!(
                                        "{} · was {}{}",
                                        entry.kind.label(),
                                        entry.original,
                                        with_files(&entry.with)
                                    ),
                                ),
                            ))
                            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                                selectable::text(
                                    text_id("deleted"),
                                    format!("deleted {}{fixed}", crate::card_tab::ago(entry.deleted_at, now)),
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                small_button(SharedString::from(format!("restore-{id}")), "Restore", cx)
                                    .debug_selector({
                                        let id = id.clone();
                                        move || format!("restore {id}")
                                    })
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |_, _, _, cx| {
                                            cx.emit(ArchiveEvent::Restore { id: id.clone(), open: false })
                                        }
                                    })),
                            )
                            .when(is_card, |el| {
                                let id = id.clone();
                                el.child(
                                    small_button(
                                        SharedString::from(format!("restore-open-{id}")),
                                        "Restore and Open",
                                        cx,
                                    )
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(ArchiveEvent::Restore { id: id.clone(), open: true })
                                    })),
                                )
                            })
                            .child(
                                small_button(SharedString::from(format!("trash-{id}")), "Delete for Good", cx)
                                    .text_color(colors.error)
                                    .on_click(
                                        cx.listener(move |_, _, _, cx| {
                                            cx.emit(ArchiveEvent::DeleteForGood(id.clone()))
                                        }),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let count = rows.len();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .h(pt(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Archive"))
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(match count {
                        0 => "empty".to_string(),
                        n => crate::ui::count(n, "item", "items"),
                    }))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(".mtg/archive · Delete for Good goes to the macOS Trash"),
                    )
                    .when(count > 0, |el| {
                        el.child(
                            small_button("empty-archive", "Empty Archive…", cx)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(ArchiveEvent::Empty))),
                        )
                    }),
            )
            .child(
                div()
                    .id("archive-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(count == 0, |el| {
                        el.child(
                            div()
                                .p_4()
                                .text_size(theme::TEXT_UI_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("Nothing archived. Deleting a card, an art version or any file puts it here, ready to restore."),
                        )
                    })
                    .child(self.text.region(div().id("archive-entries").children(rows))),
            )
    }
}
