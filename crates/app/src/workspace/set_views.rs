//! The set's views of its cards: the set page (Set overview,
//! [`crate::set_overview`]), Cards ([`crate::cards_view`]), the
//! Creature and Mana cost overviews ([`crate::compare_view`]), Issues
//! ([`crate::issues_view`]) and News ([`crate::news_view`]), all reading one [`SetCards`] the
//! workspace keeps for the open set. Together with Play Mode
//! ([`crate::draft_view`]) they are "virtual" entries of the
//! file tree, right under `set.toml`: no file on disk (their paths,
//! `.set-overview`, `.mtg/cards`, …, are only names, as the other pages'
//! are), so never synced, archived or in the history; their menus only
//! open them. All except Play Mode open as tabs kept in `session.toml`.

use std::path::{Path, PathBuf};

use card::filter::ColorMode;
use card::stats::ColorGroup;
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::cards_view::{self, CardsView};
use crate::compare_view::{CompareView, Kind};
use crate::constructed_view::DECKS_TAB_FILE;
use crate::issues_view::{self, IssuesView};
use crate::project::Entry;
use crate::set_cards::SetCards;
use crate::set_overview::{CardsFocus, OverviewEvent, SetOverview};
use crate::shown_cards::ShownCards;

actions!(workspace, [OpenCards, OpenCreatures, OpenPlayLimited, OpenPlayConstructed, OpenManaCosts, OpenIssues]);

/// A virtual entry of the file tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Virtual {
    /// The set page.
    Overview,
    Cards,
    Creatures,
    Drafts,
    ManaCosts,
    Issues,
    /// The cards added, changed and archived, day by day.
    News,
    SetSymbol,
    /// A collection's card overview, in Constructed's tree
    /// ([`super::constructed`]); never a set's.
    FormatCards,
    /// A collection's table of its decks, there too.
    Decks,
}

impl Virtual {
    /// The top-level pages under set.toml, in tree order.
    pub const ALL: [Virtual; 7] = [
        Virtual::Cards,
        Virtual::Creatures,
        Virtual::Issues,
        Virtual::ManaCosts,
        Virtual::Drafts,
        Virtual::News,
        Virtual::Overview,
    ];

    pub fn rel(self) -> &'static str {
        match self {
            Virtual::Overview => crate::set_overview::TAB_FILE,
            // In its collection's folder.
            Virtual::Cards | Virtual::FormatCards => cards_view::TAB_FILE,
            Virtual::Decks => DECKS_TAB_FILE,
            Virtual::Creatures => Kind::Creatures.tab_file(),
            Virtual::Drafts => crate::draft_view::TAB_FILE,
            Virtual::ManaCosts => Kind::ManaCosts.tab_file(),
            Virtual::Issues => issues_view::TAB_FILE,
            Virtual::News => crate::news_view::TAB_FILE,
            Virtual::SetSymbol => crate::symbol_view::TAB_FILE,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Virtual::Overview => "Set overview",
            Virtual::Cards | Virtual::FormatCards => "Cards overview",
            Virtual::Decks => "Collection overview",
            Virtual::Creatures => Kind::Creatures.title(),
            Virtual::Drafts => "Play Limited",
            Virtual::ManaCosts => Kind::ManaCosts.title(),
            Virtual::Issues => "Issues",
            Virtual::News => "Set News",
            Virtual::SetSymbol => "Set symbol overview",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            // As `set.toml`'s row had it, when it opened the set page.
            Virtual::Overview => "⚙",
            Virtual::Cards | Virtual::FormatCards => "▦",
            Virtual::Decks => "☰",
            Virtual::Creatures => "⚔",
            Virtual::Drafts => "▥",
            Virtual::ManaCosts => "◈",
            Virtual::Issues => "⚠",
            Virtual::News => "✦",
            Virtual::SetSymbol => "✹",
        }
    }

    /// Which virtual entry `path` is, in the set at `root`, of those this
    /// build shows.
    pub fn of(root: &Path, path: &Path) -> Option<Virtual> {
        Virtual::ALL
            .into_iter()
            .chain([Virtual::SetSymbol])
            .find(|v| root.join(v.rel()) == path)
            .or_else(|| collection_view(root, path).map(|(_, v)| v))
    }
}

/// The collection folder whose overview `path` is, in the Play library at
/// `root`, and which: `collections/<folder>/.mtg/cards`, or its decks'.
pub(super) fn collection_view(root: &Path, path: &Path) -> Option<(String, Virtual)> {
    let dir = path.strip_prefix(root.join(card::play::COLLECTIONS_DIR)).ok()?;
    let mut parts = dir.components();
    let folder = parts.next()?.as_os_str().to_str()?;
    let views = [Virtual::FormatCards, Virtual::Decks, Virtual::Creatures, Virtual::ManaCosts].into_iter();
    views.filter(|v| parts.as_path() == Path::new(v.rel())).map(|v| (folder.to_owned(), v)).next()
}

/// The symbol page lives with its SVGs; other pages follow set.toml.
pub(super) fn with_virtual_rows(root: &Path, mut entries: Vec<Entry>, symbols_open: bool) -> Vec<Entry> {
    let symbols = root.join(card::set_symbol::DIR);
    if symbols_open && let Some(at) = entries.iter().position(|e| e.is_dir && e.path == symbols) {
        let depth = entries[at].depth + 1;
        entries.insert(at + 1, Entry { path: root.join(Virtual::SetSymbol.rel()), depth, is_dir: false });
    }
    let set_file = root.join(card::project::SET_FILE);
    let at = entries.iter().position(|entry| entry.path == set_file).map_or(entries.len(), |ix| ix + 1);
    for (offset, v) in Virtual::ALL.into_iter().enumerate() {
        entries.insert(at + offset, Entry { path: root.join(v.rel()), depth: 0, is_dir: false });
    }
    entries
}

/// `filter` showing only a skeleton cell's cards: the color group (a mono
/// color exactly, multicolor, colorless or land), the rarity and the
/// type, if one; the rest of the filter cleared. Card's mana cost only (the
/// default), as the skeleton counts: each card once, by its front's type.
pub(super) fn cell_filter(
    group: usize,
    rarity: usize,
    kind: Option<card::stats::CardType>,
) -> card::filter::CardFilter {
    let mut filter = card::filter::CardFilter::default();
    match ColorGroup::ALL[group] {
        ColorGroup::Multicolor => filter.multicolor = true,
        ColorGroup::Colorless => filter.colorless = true,
        ColorGroup::Land => filter.land = true,
        _ => {
            filter.colors = ["W", "U", "B", "R", "G"][group].to_string();
            filter.color_mode = ColorMode::Exactly;
        }
    }
    let rarity = card::design::TARGET_RARITIES[rarity];
    filter.rarities = vec![format!("{rarity:?}").to_lowercase()];
    if let Some(kind) = kind
        && kind != card::stats::CardType::Other
    {
        filter.types = vec![kind.key().to_string()];
    }
    filter
}

impl Workspace {
    /// The open set's cards, read when first asked for.
    pub(super) fn set_cards(&mut self, cx: &mut Context<Self>) -> Entity<SetCards> {
        if let Some((set_cards, _)) = &self.set_cards {
            return set_cards.clone();
        }
        let project = self.project.clone();
        let set_cards = cx.new(|cx| SetCards::new(project, cx));
        // The tree's Issues count follows.
        let subscription = cx.observe(&set_cards, |_, _, cx| cx.notify());
        self.set_cards = Some((set_cards.clone(), subscription));
        set_cards
    }

    /// The open set's cards that the card filter lets through, worked out
    /// when first asked for.
    pub(super) fn shown_cards(&mut self, cx: &mut Context<Self>) -> Entity<ShownCards> {
        if let Some(shown) = &self.shown_cards {
            return shown.clone();
        }
        let set_cards = self.set_cards(cx);
        let filters = self.filters.clone();
        let shown = cx.new(|cx| ShownCards::new(set_cards, filters, cx));
        self.shown_cards = Some(shown.clone());
        shown
    }

    /// The tree's Issues count, while the set's cards are read.
    pub(super) fn issue_badge(&self, cx: &App) -> Option<(usize, card::lint::Severity)> {
        let (set_cards, _) = self.set_cards.as_ref()?;
        issues_view::badge(set_cards.read(cx).counts())
    }

    /// A tab on a virtual entry of the tree, if `path` is one.
    pub(super) fn new_virtual_item(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        if self.is_game_path(path) {
            return self.new_games_item(path, window, cx);
        }
        if let Some((folder, view)) = collection_view(&self.root(cx), path) {
            return match view {
                Virtual::Creatures => self.new_collection_compare(&folder, Kind::Creatures, window, cx),
                Virtual::ManaCosts => self.new_collection_compare(&folder, Kind::ManaCosts, window, cx),
                Virtual::FormatCards => self.new_format_cards(&folder, window, cx),
                Virtual::Decks => self.new_decks_overview(&folder, window, cx),
                _ => None,
            };
        }
        Some(match Virtual::of(&self.root(cx), path)? {
            Virtual::Overview => self.new_overview(window, cx),
            Virtual::Cards => self.new_cards_view(window, cx),
            Virtual::Creatures => self.new_compare_view(Kind::Creatures, window, cx),
            Virtual::Drafts => return None, // A separate window, never a tab.
            Virtual::ManaCosts => self.new_compare_view(Kind::ManaCosts, window, cx),
            Virtual::Issues => self.new_issues_view(window, cx),
            Virtual::News => self.new_news(window, cx),
            Virtual::SetSymbol => self.new_set_symbol(window, cx),
            Virtual::FormatCards | Virtual::Decks => return None,
        })
    }

    /// Shows the set page, opening its tab if it isn't open.
    pub fn open_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_existing(|tab, _| matches!(tab, TabItem::Overview(_)), window, cx) {
            return;
        }
        let item = self.new_overview(window, cx);
        self.add_tab(item, window, cx);
    }

    /// Shows Cards with `focus`'s cards, opening its tab if it isn't open.
    pub(super) fn open_cards(&mut self, focus: CardsFocus, window: &mut Window, cx: &mut Context<Self>) {
        match focus {
            CardsFocus::Filter => {}
            CardsFocus::Flagged => {
                self.filters.update(cx, |state, cx| state.change(|filter| filter.flagged = true, cx))
            }
            CardsFocus::Cell { group, rarity, kind } => {
                let cell = cell_filter(group, rarity, kind);
                self.filters.update(cx, |state, cx| state.change(|filter| *filter = cell, cx));
            }
        }
        let path = self.root(cx).join(cards_view::TAB_FILE);
        self.open_path(path, window, cx);
    }

    /// Shows the Creature or Mana cost overview, opening its tab if it
    /// isn't open.
    pub(super) fn open_compare(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.root(cx).join(kind.tab_file());
        self.open_path(path, window, cx);
    }

    pub(super) fn open_issues(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.root(cx).join(issues_view::TAB_FILE);
        self.open_path(path, window, cx);
    }

    pub(super) fn new_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let workspace = cx.entity();
        let set_cards = self.set_cards(cx);
        let shown = self.shown_cards(cx);
        let overview = cx.new(|cx| SetOverview::new(set_cards, shown, self.filters.clone(), &workspace, window, cx));
        self.follow_set_view(&overview, window, cx);
        TabItem::Overview(overview)
    }

    pub(super) fn new_cards_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let shown = self.shown_cards(cx);
        let filters = self.filters.clone();
        let view = cx.new(|cx| CardsView::new(set_cards, shown, filters, cx));
        self.follow_set_view(&view, window, cx);
        TabItem::Cards(view)
    }

    pub(super) fn new_compare_view(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let shown = self.shown_cards(cx);
        let filters = self.filters.clone();
        let view = cx.new(|cx| CompareView::new(kind, set_cards, shown, filters, cx));
        self.follow_set_view(&view, window, cx);
        TabItem::Compare(view)
    }

    pub(super) fn new_issues_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let view = cx.new(|cx| IssuesView::new(set_cards, cx));
        self.follow_set_view(&view, window, cx);
        TabItem::Issues(view)
    }

    /// Carries out what a set view asks for.
    fn follow_set_view<V: EventEmitter<OverviewEvent>>(
        &mut self,
        view: &Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self._subscriptions.push(cx.subscribe_in(view, window, |this, _, event: &OverviewEvent, window, cx| {
            this.set_view_event(event, window, cx)
        }));
    }

    pub(super) fn set_view_event(&mut self, event: &OverviewEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            OverviewEvent::Open(path) => self.open_path(path.clone(), window, cx),
            OverviewEvent::OpenReview(path) => self.open_review(path.clone(), window, cx),
            OverviewEvent::EditSet => {
                let path = self.root(cx).join(card::project::SET_FILE);
                self.open_path(path, window, cx)
            }
            OverviewEvent::EditGoals => self.open_goals(window, cx),
            OverviewEvent::OpenCards(focus) => self.open_cards(*focus, window, cx),
            OverviewEvent::OpenIssues => self.open_issues(window, cx),
            OverviewEvent::FillGaps => self.fill_skeleton_gaps(window, cx),
            OverviewEvent::MissingArt => self.open_missing_art(cx),
            OverviewEvent::OpenKeywords(select) => self.open_keywords(select.as_deref(), window, cx),
            OverviewEvent::NewKeyword => self.new_keyword(window, cx),
            OverviewEvent::Progress(action) => self.progress_action(*action, window, cx),
            OverviewEvent::ShowFlagged(on) => {
                let on = *on;
                self.filters.update(cx, |state, cx| state.change(|filter| filter.flagged = on, cx));
            }
            OverviewEvent::ReviewFlagged => self.review_flagged_cards(window, cx),
            OverviewEvent::ReviewTranslations => {
                self.write_all(cx);
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.review_translations(window, cx));
                cx.notify();
            }
            OverviewEvent::FixTerm(path, fix) => self.fix_term(path, fix, window, cx),
            OverviewEvent::FixLints(id) => self.fix_lints(id, window, cx),
            OverviewEvent::QuickFix(id, only) => drop(self.quick_fix_lints(id, only.as_deref(), window, cx)),
            OverviewEvent::Card(action, path) => self.overview_card_action(*action, path.clone(), window, cx),
        }
    }

    /// Asks the agent to fix every card with the lint `id`; its changes
    /// are applied as the answer's always are.
    pub(super) fn fix_lints(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let set_cards = self.set_cards(cx);
        let items: Vec<(PathBuf, String, String)> = set_cards
            .read(cx)
            .issues()
            .iter()
            .filter(|issue| issue.lint.id == id && card::project::is_card_file(&issue.path))
            .map(|issue| (issue.path.clone(), issue.name.clone(), issue.lint.message.clone()))
            .collect();
        if items.is_empty() {
            self.notice = Some(format!("No card has the lint {id}").into());
            cx.notify();
            return;
        }
        // AI prompt: fix-lints
        let prompt = crate::agent::prompt::fix_lints_request(id, &items);
        let shown = match items.len() {
            1 => format!("Fix {id} on {}", items[0].1),
            n => format!("Fix {id} on {n} cards"),
        };
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.ask_shown(&prompt, shown, window, cx));
        cx.notify();
    }

    pub(super) fn set_view_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &OpenCards, window, cx| this.open_cards(CardsFocus::Filter, window, cx)))
            .on_action(cx.listener(|this, _: &OpenPlayLimited, window, cx| {
                this.open_drafts_in(super::drafts::Mode::Limited, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenPlayConstructed, window, cx| {
                this.open_drafts_in(super::drafts::Mode::Constructed, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenIssues, window, cx| this.open_issues(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenCreatures, window, cx| this.open_compare(Kind::Creatures, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenManaCosts, window, cx| this.open_compare(Kind::ManaCosts, window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ColorMode, Entry, Path, Virtual, cell_filter, with_virtual_rows};

    #[test]
    fn the_overviews_sit_right_under_set_toml() {
        let root = Path::new("/set");
        let row = |rel: &str, is_dir| Entry { path: root.join(rel), depth: 0, is_dir };
        let files = || vec![row("card", true), row("goals.toml", false), row("set.toml", false), row("z.md", false)];
        let names = |rows: Vec<Entry>| rows.iter().map(|e| card::paths::rel(root, &e.path)).collect::<Vec<_>>();
        assert_eq!(Virtual::of(root, &root.join(".mtg/cards2")), None);
        let rows = with_virtual_rows(root, files(), false);
        let names = names(rows.clone());
        assert_eq!(
            names,
            [
                "card",
                "goals.toml",
                "set.toml",
                ".mtg/cards",
                ".mtg/creatures",
                ".mtg/issues",
                ".mtg/mana-costs",
                ".mtg/drafts-view",
                ".mtg/news",
                ".set-overview",
                "z.md"
            ]
        );
        assert_eq!(Virtual::of(root, &root.join(".set-overview")), Some(Virtual::Overview));
        assert_eq!(Virtual::of(root, &root.join(".mtg/cards")), Some(Virtual::Cards));
        assert_eq!(Virtual::of(root, &root.join(".mtg/drafts-view")), Some(Virtual::Drafts));
        assert_eq!(Virtual::of(root, &root.join(".mtg/issues")), Some(Virtual::Issues));
        assert_eq!(Virtual::of(root, &root.join("set.toml")), None);
        // No set.toml listed: at the end.
        let rows = with_virtual_rows(root, vec![row("card", true)], false);
        assert_eq!(Virtual::of(root, &root.join(".mtg/news")), Some(Virtual::News));
        assert_eq!(rows.len(), Virtual::ALL.len() + 1);
        assert!(rows[1..].iter().all(|e| Virtual::of(root, &e.path).is_some() && !e.is_dir));
    }

    #[test]
    fn the_overviews_are_in_lexical_order() {
        let labels: Vec<String> = Virtual::ALL.iter().map(|v| v.label().to_lowercase()).collect();
        let mut sorted = labels.clone();
        sorted.sort();
        assert_eq!(labels, sorted);
    }

    #[test]
    fn a_skeleton_cell_filters_its_colour_rarity_and_type() {
        let red_common = cell_filter(3, 0, None);
        assert_eq!((red_common.colors.as_str(), red_common.color_mode), ("R", ColorMode::Exactly));
        assert_eq!(red_common.rarities, ["common"]);
        assert!(red_common.types.is_empty());
        // As the skeleton counts: by the front's type, each card once.
        assert_eq!(red_common.costs, card::filter::CostMode::Card);
        let gold = cell_filter(5, 3, Some(card::stats::CardType::Creature));
        assert!(gold.multicolor && gold.colors.is_empty());
        assert_eq!(
            (gold.rarities.as_slice(), gold.types.as_slice()),
            (&["mythic".to_string()][..], &["creature".to_string()][..])
        );
        assert!(cell_filter(7, 1, None).land);
        assert!(cell_filter(6, 2, None).colorless);
    }
}
