//! The set's views of its cards: the set page (Set overview,
//! [`crate::set_overview`]), Cards ([`crate::cards_view`]), the
//! Creature and Mana cost overviews ([`crate::compare_view`]), Issues
//! ([`crate::issues_view`]) and News ([`crate::news_view`]), all reading one [`SetCards`] the
//! workspace keeps for the open set. They are "virtual" entries of the
//! file tree, right under `set.toml`: no file on disk (their paths,
//! `.set-overview`, `.mtg/cards`, …, are only names, as the other pages'
//! are), so never synced, archived or in the history; their menus only
//! open them. Each opens as one tab, kept in `session.toml`.

use std::path::{Path, PathBuf};

use card::filter::ColorMode;
use card::stats::ColorGroup;
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::cards_view::{self, CardsView};
use crate::compare_view::{CompareView, Kind};
use crate::issues_view::{self, IssuesView};
use crate::project::Entry;
use crate::set_cards::SetCards;
use crate::set_overview::{CardsFocus, OverviewEvent, SetOverview};

actions!(workspace, [OpenCards, OpenCards2, OpenCreatures, OpenManaCosts, OpenIssues]);

/// A virtual entry of the file tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Virtual {
    /// The set page.
    Overview,
    Cards,
    /// Cards overview with the compact, complete filter bar: dev builds
    /// only ([`Virtual::shown`]).
    Cards2,
    Creatures,
    ManaCosts,
    Issues,
    /// The cards added, changed and archived, day by day.
    News,
}

impl Virtual {
    pub const ALL: [Virtual; 7] = [
        Virtual::Overview,
        Virtual::Cards,
        Virtual::Cards2,
        Virtual::Creatures,
        Virtual::ManaCosts,
        Virtual::Issues,
        Virtual::News,
    ];

    /// The entries this build shows: Cards overview 2 only in a dev build
    /// ([`crate::build_info::dev_pages`]).
    pub fn shown() -> impl Iterator<Item = Virtual> {
        let dev = crate::build_info::dev_pages();
        Virtual::ALL.into_iter().filter(move |v| dev || *v != Virtual::Cards2)
    }

    pub fn rel(self) -> &'static str {
        match self {
            Virtual::Overview => crate::set_overview::TAB_FILE,
            Virtual::Cards => cards_view::TAB_FILE,
            Virtual::Cards2 => cards_view::TAB_FILE_2,
            Virtual::Creatures => Kind::Creatures.tab_file(),
            Virtual::ManaCosts => Kind::ManaCosts.tab_file(),
            Virtual::Issues => issues_view::TAB_FILE,
            Virtual::News => crate::news_view::TAB_FILE,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Virtual::Overview => "Set overview",
            Virtual::Cards => "Cards overview",
            Virtual::Cards2 => "Cards overview 2",
            Virtual::Creatures => Kind::Creatures.title(),
            Virtual::ManaCosts => Kind::ManaCosts.title(),
            Virtual::Issues => "Issues",
            Virtual::News => "Set News",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            // As `set.toml`'s row had it, when it opened the set page.
            Virtual::Overview => "⚙",
            Virtual::Cards | Virtual::Cards2 => "▦",
            Virtual::Creatures => "⚔",
            Virtual::ManaCosts => "◈",
            Virtual::Issues => "⚠",
            Virtual::News => "✦",
        }
    }

    /// Which virtual entry `path` is, in the set at `root`, of those this
    /// build shows.
    pub fn of(root: &Path, path: &Path) -> Option<Virtual> {
        Virtual::shown().find(|v| root.join(v.rel()) == path)
    }
}

/// The tree's rows with the virtual entries right under `set.toml` (at the
/// end, if there is no `set.toml` among them).
pub(super) fn with_virtual_rows(root: &Path, mut entries: Vec<Entry>) -> Vec<Entry> {
    let set_file = root.join(card::project::SET_FILE);
    let at = entries.iter().position(|entry| entry.path == set_file).map_or(entries.len(), |ix| ix + 1);
    for (offset, v) in Virtual::shown().enumerate() {
        entries.insert(at + offset, Entry { path: root.join(v.rel()), depth: 0, is_dir: false });
    }
    entries
}

/// `filter` showing only a skeleton cell's cards: the colour group (a mono
/// colour exactly, multicolour, colourless or land), the rarity and the
/// type, if one; the rest of the filter cleared.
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
        Some(match Virtual::of(&self.root(cx), path)? {
            Virtual::Overview => self.new_overview(window, cx),
            Virtual::Cards => self.new_cards_view(false, window, cx),
            Virtual::Cards2 => self.new_cards_view(true, window, cx),
            Virtual::Creatures => self.new_compare_view(Kind::Creatures, window, cx),
            Virtual::ManaCosts => self.new_compare_view(Kind::ManaCosts, window, cx),
            Virtual::Issues => self.new_issues_view(window, cx),
            Virtual::News => self.new_news(window, cx),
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
        let overview = cx.new(|cx| SetOverview::new(set_cards, &workspace, window, cx));
        self.follow_set_view(&overview, window, cx);
        TabItem::Overview(overview)
    }

    /// Cards overview, or with `compact_bar` Cards overview 2 (the
    /// compact, complete filter bar; dev builds only).
    pub(super) fn new_cards_view(&mut self, compact_bar: bool, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let filters = self.filters.clone();
        let view = cx.new(|cx| CardsView::new(set_cards, filters, compact_bar, cx));
        self.follow_set_view(&view, window, cx);
        TabItem::Cards(view)
    }

    pub(super) fn new_compare_view(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let filters = self.filters.clone();
        let view = cx.new(|cx| CompareView::new(kind, set_cards, filters, cx));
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

    /// Shows Cards overview 2 (dev builds only), opening its tab if it
    /// isn't open.
    pub(super) fn open_cards2(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::build_info::dev_pages() {
            let path = self.root(cx).join(cards_view::TAB_FILE_2);
            self.open_path(path, window, cx);
        }
    }

    pub(super) fn set_view_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &OpenCards, window, cx| this.open_cards(CardsFocus::Filter, window, cx)))
            .on_action(cx.listener(|this, _: &OpenCards2, window, cx| this.open_cards2(window, cx)))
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
    use crate::build_info::{Channel, TestChannel};

    #[test]
    fn the_overviews_sit_right_under_set_toml() {
        let root = Path::new("/set");
        let row = |rel: &str, is_dir| Entry { path: root.join(rel), depth: 0, is_dir };
        let files = || vec![row("card", true), row("goals.toml", false), row("set.toml", false), row("z.md", false)];
        let names = |rows: Vec<Entry>| rows.iter().map(|e| card::paths::rel(root, &e.path)).collect::<Vec<_>>();
        // A dev build has Cards overview 2 right below Cards overview.
        {
            let _dev = TestChannel::new(Channel::Dev);
            let dev = names(with_virtual_rows(root, files()));
            assert_eq!(dev[4..6], [".mtg/cards", ".mtg/cards2"]);
            assert_eq!(Virtual::of(root, &root.join(".mtg/cards2")), Some(Virtual::Cards2));
        }
        let _release = TestChannel::new(Channel::Stable);
        assert_eq!(Virtual::of(root, &root.join(".mtg/cards2")), None);
        let rows = with_virtual_rows(root, files());
        let names = names(rows.clone());
        assert_eq!(
            names,
            [
                "card",
                "goals.toml",
                "set.toml",
                ".set-overview",
                ".mtg/cards",
                ".mtg/creatures",
                ".mtg/mana-costs",
                ".mtg/issues",
                ".mtg/news",
                "z.md"
            ]
        );
        assert_eq!(Virtual::of(root, &root.join(".set-overview")), Some(Virtual::Overview));
        assert_eq!(Virtual::of(root, &root.join(".mtg/cards")), Some(Virtual::Cards));
        assert_eq!(Virtual::of(root, &root.join(".mtg/issues")), Some(Virtual::Issues));
        assert_eq!(Virtual::of(root, &root.join("set.toml")), None);
        // No set.toml listed: at the end.
        let rows = with_virtual_rows(root, vec![row("card", true)]);
        assert_eq!(Virtual::of(root, &root.join(".mtg/news")), Some(Virtual::News));
        assert_eq!(rows.len(), 7);
        assert!(rows[1..].iter().all(|e| Virtual::of(root, &e.path).is_some() && !e.is_dir));
    }

    #[test]
    fn a_skeleton_cell_filters_its_colour_rarity_and_type() {
        let red_common = cell_filter(3, 0, None);
        assert_eq!((red_common.colors.as_str(), red_common.color_mode), ("R", ColorMode::Exactly));
        assert_eq!(red_common.rarities, ["common"]);
        assert!(red_common.types.is_empty());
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
