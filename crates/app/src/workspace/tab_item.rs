//! The kinds of tab the workspace can open and the paths that identify them.

use super::*;

/// What a tab shows.
#[derive(Clone)]
pub enum TabItem {
    /// A TOML file: a card, or `set.toml`.
    Card(Entity<CardTab>),
    /// An image, such as a card's art.
    Image(PathBuf),
    /// The set page (`set.toml` in the tree): its numbers against its goals.
    Overview(Entity<SetOverview>),
    /// Every card ([`set_views`]).
    Cards(Entity<crate::cards_view::CardsView>),
    /// Every lint and flagged card ([`set_views`]).
    Issues(Entity<crate::issues_view::IssuesView>),
    /// The Creature or Mana cost overview ([`set_views`]).
    Compare(Entity<crate::compare_view::CompareView>),
    /// What the app deleted, to restore ([`archive`]).
    Archive(Entity<crate::archive_view::ArchiveView>),
    /// The cards added, changed and archived, day by day ([`news`]).
    News(Entity<crate::news_view::NewsView>),
    /// The set's symbol and alternative designs.
    SetSymbol(Entity<crate::symbol_view::SymbolView>),
    /// The whole set's history ([`timeline`]).
    Timeline(Entity<crate::history_timeline::HistoryTimeline>),
    /// The app's settings ([`settings`]).
    Settings(Entity<crate::settings_view::SettingsView>),
    /// The card filter ([`filters`]).
    Filters(Entity<crate::filters::FiltersView>),
    /// Files changed on both sides of a sync ([`github`]).
    Resolve(Entity<crate::github::resolve::ResolveView>),
    /// Every prompt the app sends to an AI, read-only ([`ai_prompts`]).
    AiPrompts(Entity<crate::ai_prompts::view::AiPromptsView>),
    /// The app's license and its open-source credits ([`licenses`]).
    Licenses(Entity<crate::licenses_view::LicensesView>),
    /// The set's art styles ([`art_styles`]).
    ArtStyles(Entity<crate::art_style_creator::ArtStyleCreator>),
    /// The set's keywords ([`keywords`]).
    Keywords(Entity<crate::keywords_view::KeywordsView>),
    /// What to print, its setup, and Print ([`print_page`]).
    Print(Entity<crate::print_page::PrintPage>),
    /// Connecting an AI or GitHub ([`setup`]).
    Setup(Entity<crate::setup::SetupView>),
    /// A collection's card overview, in Constructed ([`constructed`]).
    FormatCards(Entity<crate::constructed_view::FormatCards>),
    Decks(Entity<crate::constructed_view::DecksOverview>),
    Games(Entity<crate::game_view::GameView>),
    /// A set's Draft Lobby, overviews and events, in Limited ([`limited`]).
    Limited(Entity<limited::LimitedPage>),
}

impl TabItem {
    /// The file tab, if it is one.
    pub(super) fn as_card(&self) -> Option<&Entity<CardTab>> {
        match self {
            TabItem::Card(tab) => Some(tab),
            _ => None,
        }
    }

    pub(super) fn path<'a>(&'a self, cx: &'a App) -> &'a Path {
        match self {
            TabItem::Card(tab) => tab.read(cx).path(),
            TabItem::Image(path) => path,
            TabItem::Overview(overview) => overview.read(cx).path(),
            TabItem::Cards(view) => view.read(cx).path(),
            TabItem::Issues(view) => view.read(cx).path(),
            TabItem::Compare(view) => view.read(cx).path(),
            TabItem::Archive(view) => view.read(cx).path(),
            TabItem::News(view) => view.read(cx).path(),
            TabItem::SetSymbol(view) => view.read(cx).path(),
            TabItem::Timeline(view) => view.read(cx).path(),
            TabItem::Settings(view) => view.read(cx).path(),
            TabItem::Filters(view) => view.read(cx).path(),
            TabItem::Resolve(view) => view.read(cx).path(),
            TabItem::AiPrompts(view) => view.read(cx).path(),
            TabItem::Licenses(view) => view.read(cx).path(),
            TabItem::ArtStyles(view) => view.read(cx).path(),
            TabItem::Keywords(view) => view.read(cx).path(),
            TabItem::Print(view) => view.read(cx).path(),
            TabItem::Setup(view) => view.read(cx).path(),
            TabItem::FormatCards(view) => view.read(cx).path(),
            TabItem::Decks(view) => view.read(cx).path(),
            TabItem::Games(view) => view.read(cx).tab_path(),
            TabItem::Limited(page) => page.read(cx).path(),
        }
    }
}
