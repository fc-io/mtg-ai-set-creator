//! A collection's `collection.toml`, as a page: its name (Enter renames it,
//! and its folder) and where its files are: the Preview of the file's tab
//! (`card_tab/play.rs`), whose TOML is beside it, and a button to its
//! Collection overview. Its sets are its
//! format's ([`super::FormatPage`]).
use card::play::{COLLECTION_FILE, COLLECTIONS_DIR, Collection, Library};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;

use super::format_page::heading;
use crate::theme;
use crate::zoom::pt;

/// Enter in the name box.
pub(crate) struct RenameTo(pub(crate) String);
/// Its Collection Overview button.
pub(crate) struct ShowOverview;

pub struct CollectionPage {
    library: Library,
    folder: String,
    name: Option<Entity<InputState>>,
    /// The name the box was last filled with.
    filled: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<RenameTo> for CollectionPage {}
impl EventEmitter<ShowOverview> for CollectionPage {}

impl CollectionPage {
    pub(crate) fn new(library: Library, folder: &str, _: &mut Context<Self>) -> Self {
        Self { library, folder: folder.to_owned(), name: None, filled: None, _subscriptions: Vec::new() }
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    fn collection(&self) -> Option<Collection> {
        self.library.collection(&self.folder).ok()
    }

    pub(crate) fn collection_name(&self) -> String {
        self.collection().map_or_else(|| self.folder.clone(), |collection| collection.name)
    }

    /// The collection's folder is `new` now, if it was `old`.
    pub(crate) fn refolder(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if self.folder == old {
            self.folder = new.to_owned();
        }
        self.filled = None;
        cx.notify();
    }

    /// The box, holding the name as it is now: filled anew when that is
    /// changed elsewhere, not over what is being typed.
    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input = match &self.name {
            Some(input) => input.clone(),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Collection name"));
                self._subscriptions.push(cx.subscribe(&input, |_, input, event: &InputEvent, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        let name = input.read(cx).value().trim().to_owned();
                        if !name.is_empty() {
                            cx.emit(RenameTo(name));
                        }
                    }
                }));
                self.name = Some(input.clone());
                input
            }
        };
        let name = self.collection_name();
        if self.filled.as_ref() != Some(&name) {
            input.update(cx, |input, cx| input.set_value(name.clone(), window, cx));
            self.filled = Some(name);
        }
        input
    }
}

impl Render for CollectionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = self.ensure_input(window, cx);
        let c = theme::colors(cx);
        let collection = self.collection();
        let folder = &self.folder;
        let place = format!("{COLLECTIONS_DIR}/{folder}/ in the Play library");
        let mut page = heading(&self.collection_name(), COLLECTION_FILE, &place, cx);
        if let Some(error) = collection.as_ref().and_then(|c| c.error.clone()) {
            page = page.child(div().text_color(c.error).child(error));
        }
        page = page
            .child(div().text_color(c.text_muted).child("Name (Enter renames the collection and its folder)"))
            .child(
                div()
                    .debug_selector(|| "collection-page-name".into())
                    .max_w(pt(420.))
                    .child(Input::new(&input).small()),
            );
        if let Some(written) = collection.as_ref().and_then(|c| c.written.clone()) {
            page = page.child(div().text_color(c.text_muted).child(format!(
                "Its name in {COLLECTION_FILE} is {written}. Another collection here is called that, so this one has a \
                 number on this computer."
            )));
        }
        page = page.child(
            div().text_color(c.text_muted).child("Its decks are in decks/, and the sets they may use in format.toml."),
        );
        let overview = crate::ui::small_button("collection-page-overview", "Collection Overview", cx)
            .debug_selector(|| "collection-page-overview".into())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ShowOverview)));
        page = page.child(div().flex().flex_row().child(overview));
        div().id("collection-page").size_full().overflow_y_scroll().bg(c.editor_background).child(page)
    }
}
