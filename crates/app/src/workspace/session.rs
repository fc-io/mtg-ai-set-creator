//! The tabs open in a set, kept in `<set>/.mtg/session.toml` so the next
//! launch opens them again (and nothing when there were none): each
//! pane's tabs (`[[panes]]`, which are pinned and which read-only) and
//! how the panes are split (`[layout]`, [`super::pane_group`]); the
//! docks' and the card sidebar's widths (`[widths]`, [`super::resize`]);
//! the folders open in the file tree (none at first in the set editor),
//! the card filter every card view shares (`[filter]`, `card::filter`)
//! the style batch's "Use the new art right away" (`use_new_art`,
//! [`super::art_batch`]) and, for a deck collection, whether its Cards
//! overview shows one printing per card (`one_printing`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use card::filter::CardFilter;
use serde::{Deserialize, Serialize};

use super::pane_group::LayoutNode;
use super::resize::Widths;
use super::*;

/// The file, under the set's `.mtg/` (left out of git and the history).
const SESSION_FILE: &str = "session.toml";

/// What `session.toml` holds: each pane's tabs as paths relative to the
/// set (`set.toml` is the overview), and which pane and tab are active.
/// A file from before panes had one pane's `tabs` and `active` at the top.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Session {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub active: usize,
    /// The active pane, by its place in `panes`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub active_pane: usize,
    /// The folders open in the file tree, relative to the set; left out
    /// until the workspace first saves its folder choices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<Vec<String>>,
    /// The card filter ([`crate::filters`]).
    #[serde(default, skip_serializing_if = "is_default")]
    pub filter: CardFilter,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<PaneSession>,
    /// How the panes are split; none for one pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutNode>,
    #[serde(default, skip_serializing_if = "Widths::is_default")]
    pub widths: Widths,
    /// The card type the set overview's skeleton shows (`"creature"`, a
    /// `[targets.types]` key); none for all types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton_type: Option<String>,
    /// "Draw All Art in a Style…" makes each image the card's art.
    #[serde(default, skip_serializing_if = "is_default")]
    pub use_new_art: bool,
    /// "Not Now" to turning on syncing in a GitHub copy (`docs/github.md`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub sync_not_now: bool,
    /// A collection's Cards overview shows one printing per card; left out
    /// until it is turned on or off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one_printing: Option<bool>,
}

/// A pane's tabs: the first `pinned` are pinned; `read_only` lists those
/// whose editor doesn't take edits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PaneSession {
    #[serde(default)]
    pub tabs: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub active: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub pinned: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_only: Vec<String>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// The card filter the set had last time.
pub fn load_card_filter(root: &Path) -> CardFilter {
    Session::load(root).filter
}

/// Keeps the card filter, leaving the tabs as they are.
pub fn save_card_filter(root: &Path, filter: &CardFilter) {
    let mut session = Session::load(root);
    session.filter = filter.clone();
    session.save(root);
}

/// Whether a collection's Cards overview showed one printing per card
/// last time; none if it was never turned on or off.
pub fn load_one_printing(root: &Path) -> Option<bool> {
    Session::load(root).one_printing
}

/// Keeps whether the Cards overview shows one printing per card.
pub fn save_one_printing(root: &Path, on: bool) {
    let mut session = Session::load(root);
    session.one_printing = Some(on);
    session.save(root);
}

/// The card type the overview's skeleton showed last time; none for all.
pub fn load_skeleton_type(root: &Path) -> Option<card::stats::CardType> {
    Session::load(root).skeleton_type.as_deref().and_then(card::stats::CardType::from_key)
}

/// Keeps the skeleton's card type, leaving the tabs as they are.
pub fn save_skeleton_type(root: &Path, kind: Option<card::stats::CardType>) {
    let mut session = Session::load(root);
    session.skeleton_type = kind.map(|kind| kind.key().to_string());
    session.save(root);
}

/// Whether the last style batch used its new art right away.
pub(super) fn load_use_new_art(root: &Path) -> bool {
    Session::load(root).use_new_art
}

/// Keeps the style batch's "Use the new art right away".
pub(super) fn save_use_new_art(root: &Path, on: bool) {
    let mut session = Session::load(root);
    session.use_new_art = on;
    session.save(root);
}

/// Whether "Not Now" was said to turning on syncing in this GitHub copy.
pub(super) fn load_sync_not_now(root: &Path) -> bool {
    Session::load(root).sync_not_now
}

/// Keeps the GitHub copy banner's "Not Now".
pub(super) fn save_sync_not_now(root: &Path, on: bool) {
    let mut session = Session::load(root);
    session.sync_not_now = on;
    session.save(root);
}

/// The set editor starts with all folders closed until the set remembers otherwise.
pub(super) fn expanded_folders(root: &Path) -> HashSet<PathBuf> {
    saved_expanded(root).unwrap_or_default()
}

/// The folders that were open last time; none before the first.
pub(super) fn saved_expanded(root: &Path) -> Option<HashSet<PathBuf>> {
    let folders = Session::load(root).expanded?;
    Some(folders.iter().map(|rel| root.join(rel)).collect())
}

fn session_path(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join(SESSION_FILE)
}

impl Session {
    pub fn load(root: &Path) -> Session {
        std::fs::read_to_string(session_path(root)).ok().and_then(|text| Session::parse(&text)).unwrap_or_default()
    }

    /// Reads `session.toml`; a file from before the shared filter had it
    /// under `[overview]`, with an archetype (now gone, so dropped). The
    /// overview's old sort and numbers there are ignored.
    fn parse(text: &str) -> Option<Session> {
        let table: toml::Table = toml::from_str(text).ok()?;
        let mut session: Session = table.clone().try_into().ok()?;
        if !table.contains_key("filter")
            && let Some(old) = table.get("overview")
        {
            session.filter = old.clone().try_into().unwrap_or_default();
        }
        if session.panes.is_empty() && !session.tabs.is_empty() {
            let tabs = std::mem::take(&mut session.tabs);
            let active = std::mem::take(&mut session.active);
            session.panes = vec![PaneSession { tabs, active, ..Default::default() }];
        }
        // The prototype is now the normal Cards overview. A pane may
        // have had both tabs; preserve its active tab and pinned prefix.
        for pane in &mut session.panes {
            let cards = crate::cards_view::TAB_FILE;
            if let Some(old) = pane.tabs.iter().position(|path| path == ".mtg/cards2") {
                if let Some(current) = pane.tabs.iter().position(|path| path == cards) {
                    let (keep, drop) = (old.min(current), old.max(current));
                    pane.tabs.remove(drop);
                    if pane.active == drop {
                        pane.active = keep;
                    } else if pane.active > drop {
                        pane.active -= 1;
                    }
                    if pane.pinned > drop {
                        pane.pinned -= 1;
                    }
                    pane.tabs[keep] = cards.into();
                } else {
                    pane.tabs[old] = cards.into();
                }
            }
        }
        Some(session)
    }

    /// Writes the session if the file differs (an old one is rewritten).
    pub fn save(&self, root: &Path) {
        let path = session_path(root);
        let Ok(text) = toml::to_string(self) else { return };
        match std::fs::read_to_string(&path) {
            Ok(old) if old == text => return,
            Err(_) if *self == Session::default() => return,
            _ => {}
        }
        let written =
            std::fs::create_dir_all(path.parent().unwrap_or(root)).and_then(|()| files::atomic_write(&path, &text));
        if let Err(err) = written {
            eprintln!("couldn't write {}: {err}", path.display());
        }
    }
}

/// Points the session's paths in the renamed folders (`renames`, as
/// `card::folders::rename_legacy_folders` did them) at the new ones.
pub(super) fn rename_folders(root: &Path, renames: &[(&str, &str)]) {
    let mut session = Session::load(root);
    let panes = session.panes.iter_mut().flat_map(|pane| pane.tabs.iter_mut().chain(pane.read_only.iter_mut()));
    for rel in panes.chain(session.expanded.iter_mut().flatten()) {
        *rel = renamed(rel, renames);
    }
    session.save(root);
}

/// `rel` with its first folder renamed if `renames` names it.
fn renamed(rel: &str, renames: &[(&str, &str)]) -> String {
    for (from, to) in renames {
        if rel == *from {
            return to.to_string();
        }
        if let Some(rest) = rel.strip_prefix(from).and_then(|rest| rest.strip_prefix('/')) {
            return format!("{to}/{rest}");
        }
    }
    rel.to_string()
}

impl Workspace {
    /// Whether `path` is an overview of a collection that is there.
    fn collection_view_there(&self, path: &Path, cx: &App) -> bool {
        self.is_constructed()
            && set_views::collection_view(&self.root(cx), path)
                .is_some_and(|(folder, _)| self.collection(&folder).is_some())
    }

    /// A tab's path as `session.toml` names it.
    pub(super) fn session_name(&self, tab: &TabItem, root: &Path, cx: &App) -> String {
        let path = tab.path(cx).strip_prefix(root).unwrap_or(tab.path(cx));
        card::paths::slashed(path)
    }

    /// The panes and their tabs, for `session.toml`.
    fn session(&self, cx: &App) -> Session {
        let root = self.root(cx);
        let order = self.center.panes();
        let panes: Vec<PaneSession> = order
            .iter()
            .filter_map(|id| self.pane_by_id(*id))
            .map(|pane| PaneSession {
                tabs: pane.items().map(|tab| self.session_name(tab, &root, cx)).collect(),
                active: pane.active,
                pinned: pane.pinned_count(),
                read_only: pane
                    .items()
                    .filter(|tab| matches!(tab, TabItem::Card(card) if card.read(cx).is_read_only()))
                    .map(|tab| self.session_name(tab, &root, cx))
                    .collect(),
            })
            .collect();
        let only_empty = panes.len() == 1 && panes[0].tabs.is_empty();
        // A set's folder in Limited is outside this one: whole, as its tabs.
        let mut expanded: Vec<String> =
            self.expanded.iter().map(|path| card::paths::slashed(path.strip_prefix(&root).unwrap_or(path))).collect();
        expanded.sort();
        // The filter, the skeleton's type, the batch's choice and Not Now are kept
        // as they change.
        let Session { filter, skeleton_type, use_new_art, sync_not_now, .. } = Session::load(&root);
        Session {
            active_pane: order.iter().position(|id| *id == self.active_pane).unwrap_or(0),
            layout: (order.len() > 1).then(|| self.center.to_layout(&order)),
            panes: if only_empty { Vec::new() } else { panes },
            widths: self.widths,
            expanded: Some(expanded),
            filter,
            skeleton_type,
            use_new_art,
            sync_not_now,
            ..Default::default()
        }
    }

    /// Writes the open tabs to `session.toml`, unless they are being
    /// opened from it.
    pub(super) fn save_session(&self, cx: &App) {
        // Not for a set another app has open, while this window waits.
        if !self.restoring_session && self.has_set_open() {
            self.session(cx).save(&self.root(cx));
        }
    }

    /// A new tab on what `rel` names in `session.toml`, if it is there.
    pub(super) fn restore_item(&mut self, rel: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<TabItem> {
        let path = self.root(cx).join(rel);
        // The set page (an older session's `set.toml` named it; that is
        // the file's own tab now).
        Some(if rel == crate::set_overview::TAB_FILE {
            self.new_overview(window, cx)
        } else if rel == crate::cards_view::TAB_FILE {
            self.new_cards_view(window, cx)
        } else if rel == crate::draft_view::TAB_FILE {
            return None; // Legacy simulator tabs are migrated by restore_session.
        } else if rel == crate::issues_view::TAB_FILE {
            self.new_issues_view(window, cx)
        } else if let Some(kind) = crate::compare_view::Kind::of_tab_file(rel) {
            self.new_compare_view(kind, window, cx)
        } else if rel == crate::archive_view::TAB_FILE {
            self.new_archive(window, cx)
        } else if rel == crate::history_timeline::TAB_FILE {
            self.new_timeline(window, cx)
        } else if rel == crate::settings_view::TAB_FILE {
            self.new_settings(window, cx)
        } else if rel == crate::filters::TAB_FILE {
            self.new_filters(cx)
        } else if let Some(folder) = self.collection_of_filters(&path) {
            self.new_collection_filters(&folder, cx)?
        } else if rel == crate::ai_prompts::view::TAB_FILE {
            self.new_ai_prompts(cx)
        } else if rel == crate::licenses_view::TAB_FILE {
            self.new_licenses(cx)
        } else if rel == crate::art_style_creator::TAB_FILE {
            self.new_art_styles(window, cx)
        } else if rel == crate::keywords_view::TAB_FILE {
            self.new_keywords(None, window, cx)
        } else if rel == crate::setup::TAB_FILE {
            self.new_setup(crate::setup::SetupPage::Ai, window, cx)
        } else if rel == crate::print_page::TAB_FILE {
            self.new_print_page(None, window, cx)
        } else if let Some(at) = rel.strip_suffix(crate::github::resolve::TAB_FILE) {
            // The set's, or a collection's (`collections/<folder>/`).
            let root = if at.is_empty() { self.root(cx) } else { self.root(cx).join(at.trim_end_matches('/')) };
            self.restore_resolve(&root, window, cx)?
        } else if self.is_game_path(&path)
            || self.limited_tab_there(&path)
            || path.is_file()
            || self.collection_view_there(&path, cx)
        {
            self.new_file_item(path, window, cx)?
        } else {
            return None;
        })
    }

    /// Opens the panes and tabs the set had open last time, those still
    /// there, and the docks' widths.
    pub(super) fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let session = Session::load(&root);
        self.widths = session.widths.clamped();
        super::resize::set_sidebar_width(self.widths.card_sidebar, cx);
        self.restoring_session = true;
        let mut played = false;
        let first = self.active_pane;
        let mut ids: Vec<Option<pane::PaneId>> = Vec::new();
        for (pane_ix, saved) in session.panes.iter().enumerate() {
            let id = if pane_ix == 0 { first } else { self.new_pane() };
            let mut tabs = Vec::new();
            let mut active = 0;
            for (ix, rel) in saved.tabs.iter().enumerate() {
                if rel == crate::draft_view::TAB_FILE {
                    played = true;
                    continue;
                }
                let Some(item) = self.restore_item(rel, window, cx) else { continue };
                if let TabItem::Card(tab) = &item
                    && saved.read_only.contains(rel)
                {
                    tab.update(cx, |tab, cx| tab.set_read_only(true, cx));
                }
                if ix <= saved.active {
                    active = tabs.len();
                }
                tabs.push(pane::Tab { item, pinned: ix < saved.pinned });
            }
            let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == id) else { continue };
            pane.tabs = tabs;
            pane.active = active;
            ids.push((!pane.is_empty()).then_some(id));
        }
        let restored = session.layout.as_ref().and_then(|layout| pane_group::PaneGroup::from_layout(layout, &ids));
        self.center = restored.unwrap_or_else(|| pane_group::PaneGroup::new(first));
        let kept = self.center.panes();
        self.panes.retain(|pane| kept.contains(&pane.id));
        if self.panes.is_empty() {
            self.reset_panes();
        }
        self.active_pane = ids
            .get(session.active_pane)
            .copied()
            .flatten()
            .filter(|id| kept.contains(id))
            .unwrap_or_else(|| self.center.first_pane());
        self.restoring_session = false;
        self.sync_art_jobs(cx);
        self.sync_history(cx);
        if self.all_items().next().is_some() {
            let active = self.pane().active;
            self.activate(active, window, cx);
        }
        if played {
            // A draft was a tab of the editor once: it is in Limited now.
            // Migrate once, even if it was the only tab. Wait
            // for the editor window to finish opening before giving focus away.
            self.save_session(cx);
            cx.defer_in(window, move |this, window, cx| {
                if this.root(cx) == root {
                    this.open_drafts_in(super::drafts::Mode::Limited, window, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{CardFilter, LayoutNode, PaneSession, Session, Widths, expanded_folders};

    #[test]
    fn restores_the_prototype_as_cards_without_duplicate_tabs() {
        let session = Session::parse(
            r#"
            [[panes]]
            tabs = [".mtg/cards2", "set.toml", ".mtg/cards"]
            active = 2
            pinned = 3
            [[panes]]
            tabs = [".mtg/cards2"]
            [[panes]]
            tabs = [".mtg/cards", ".mtg/cards2", "set.toml"]
            active = 2
        "#,
        )
        .unwrap();
        let first = &session.panes[0];
        assert_eq!(first.tabs, [".mtg/cards", "set.toml"]);
        assert_eq!((first.active, first.pinned), (0, 2));
        assert_eq!(session.panes[1].tabs, [".mtg/cards"]);
        assert_eq!(session.panes[2].active, 1);
    }

    #[test]
    fn round_trips_and_defaults_to_nothing_open() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Session::load(dir.path()), Session::default());
        let session = Session {
            panes: vec![
                PaneSession {
                    tabs: vec!["card/serra_angel.toml".into(), "set.toml".into()],
                    active: 1,
                    pinned: 1,
                    read_only: vec!["card/serra_angel.toml".into()],
                },
                PaneSession { tabs: vec!["card/serra_angel.toml".into()], ..Default::default() },
            ],
            active_pane: 1,
            layout: Some(LayoutNode {
                axis: Some("row".into()),
                flexes: vec![1.2, 0.8],
                members: vec![
                    LayoutNode { pane: Some(0), ..Default::default() },
                    LayoutNode { pane: Some(1), ..Default::default() },
                ],
                ..Default::default()
            }),
            widths: Widths { left: 300., ..Default::default() },
            expanded: Some(vec!["card".into(), "template/frames".into()]),
            filter: CardFilter { colors: "U".into(), ..Default::default() },
            ..Default::default()
        };
        session.save(dir.path());
        assert!(dir.path().join(".mtg/session.toml").is_file());
        assert_eq!(Session::load(dir.path()), session);
    }

    /// A session.toml from when Including and Each face were the defaults
    /// (and so left out) opens with the new ones.
    #[test]
    fn an_old_filter_without_its_modes_opens_exactly_by_card_cost() {
        use card::filter::{ColorMode, CostMode};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".mtg")).unwrap();
        for (text, colors) in [("tabs = []\n", ""), ("[filter]\ncolors = \"WU\"\n", "WU")] {
            std::fs::write(dir.path().join(".mtg/session.toml"), text).unwrap();
            let filter = super::load_card_filter(dir.path());
            assert_eq!(filter.colors, colors);
            assert_eq!((filter.color_mode, filter.costs), (ColorMode::Exactly, CostMode::Card));
        }
    }

    #[test]
    fn keeps_a_filter_setting_that_filters_nothing_alone() {
        // Including and Each face let every card through by themselves,
        // but are kept as the other filter settings are.
        use card::filter::{ColorMode, CostMode};
        let dir = tempfile::tempdir().unwrap();
        for filter in [
            CardFilter { costs: CostMode::EachFace, ..Default::default() },
            CardFilter { color_mode: ColorMode::Including, ..Default::default() },
        ] {
            assert!(filter.is_empty());
            super::save_card_filter(dir.path(), &filter);
            assert_eq!(super::load_card_filter(dir.path()), filter);
        }
        super::save_card_filter(dir.path(), &CardFilter::default());
        assert!(!std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap().contains("[filter]"));
    }

    #[test]
    fn keeps_the_skeletons_card_type_beside_the_tabs() {
        use card::stats::CardType;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(super::load_skeleton_type(root), None);
        Session {
            panes: vec![PaneSession { tabs: vec!["set.toml".into()], ..Default::default() }],
            ..Default::default()
        }
        .save(root);
        super::save_skeleton_type(root, Some(CardType::Creature));
        assert_eq!(super::load_skeleton_type(root), Some(CardType::Creature));
        let text = std::fs::read_to_string(root.join(".mtg/session.toml")).unwrap();
        assert!(text.contains("skeleton_type = \"creature\""), "{text}");
        assert_eq!(Session::load(root).panes[0].tabs, ["set.toml"], "the tabs stay");
        // An unknown type is all types; All writes nothing.
        std::fs::write(root.join(".mtg/session.toml"), "skeleton_type = \"tribal\"\n").unwrap();
        assert_eq!(super::load_skeleton_type(root), None);
        super::save_skeleton_type(root, Some(CardType::Land));
        super::save_skeleton_type(root, None);
        assert!(!std::fs::read_to_string(root.join(".mtg/session.toml")).unwrap().contains("skeleton_type"));
    }

    #[test]
    fn set_folders_start_closed_and_reopen_as_left() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("card")).unwrap();
        assert!(expanded_folders(root).is_empty());
        std::fs::rename(root.join("card"), root.join("cards")).unwrap();
        assert!(expanded_folders(root).is_empty(), "an older set's card folder starts closed too");
        // Once kept, what was open (even nothing) opens again.
        Session { expanded: Some(vec!["cards".into(), "card art".into()]), ..Default::default() }.save(root);
        assert_eq!(expanded_folders(root), HashSet::from([root.join("cards"), root.join("card art")]));
        Session { expanded: Some(Vec::new()), ..Default::default() }.save(root);
        assert!(expanded_folders(root).is_empty());
    }

    #[test]
    fn renaming_folders_moves_the_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session {
            tabs: vec!["cards/a.toml".into(), "art/a.png".into(), "set.toml".into()],
            expanded: Some(vec!["cards".into(), "template".into()]),
            ..Default::default()
        };
        session.save(dir.path());
        super::rename_folders(dir.path(), &[("cards", "card"), ("art", "card art")]);
        let session = Session::load(dir.path());
        assert_eq!(session.panes[0].tabs, ["card/a.toml", "card art/a.png", "set.toml"]);
        assert_eq!(Session::load(dir.path()).expanded.unwrap(), ["card", "template"]);
        assert_eq!(super::renamed("artwork/a.png", &[("art", "card art")]), "artwork/a.png");
    }

    #[test]
    fn moves_the_old_overview_filter_dropping_archetype() {
        let dir = tempfile::tempdir().unwrap();
        let old = "tabs = [\"set.toml\"]\nactive = 0\n\n[overview]\ncolors = \"U\"\nrarities = [\"rare\"]\n\
                   archetype = \"UR\"\ntext = \"angel\"\nsort = \"manavalue\"\n";
        std::fs::create_dir_all(dir.path().join(".mtg")).unwrap();
        std::fs::write(dir.path().join(".mtg/session.toml"), old).unwrap();
        let session = Session::load(dir.path());
        assert_eq!(
            session.filter,
            CardFilter { colors: "U".into(), rarities: vec!["rare".into()], ..Default::default() }
        );
        session.save(dir.path());
        let text = std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap();
        assert!(text.contains("[filter]") && !text.contains("archetype") && !text.contains("angel"), "{text}");
        assert!(!text.contains("[overview]") && !text.contains("sort"), "{text}");
        // The old one pane's tabs are the first pane's.
        assert_eq!(session.panes, [PaneSession { tabs: vec!["set.toml".into()], ..Default::default() }]);
        assert!(session.tabs.is_empty());
        assert_eq!(Session::load(dir.path()), session);
        // Once kept as `[filter]`, a cleared filter stays cleared.
        let mut cleared = session;
        cleared.filter.clear();
        cleared.save(dir.path());
        assert!(Session::load(dir.path()).filter.is_empty());
    }
}
