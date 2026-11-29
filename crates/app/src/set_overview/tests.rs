//! What the set page draws, pinned by its source.

/// The set page's own drawing code, every file of it.
const SOURCES: [&str; 8] = [
    include_str!("mod.rs"),
    include_str!("header.rs"),
    include_str!("panels.rs"),
    include_str!("goals.rs"),
    include_str!("progress.rs"),
    include_str!("flow.rs"),
    include_str!("summary.rs"),
    include_str!("keywords.rs"),
];

/// `text` built from parts, so this file doesn't find itself.
fn built(parts: &[&str]) -> String {
    parts.concat()
}

#[test]
fn the_set_page_no_longer_draws_the_grid_lints_goal_fields_runs_or_printing() {
    let gone = [
        // Runs, boosters and printing (the Print page has them).
        built(&["New Boosters", "…"]),
        built(&["New Print Run", "…"]),
        built(&["\"Print", "…\""]),
        built(&["render_", "runs"]),
        built(&["render_goals_", "bar"]),
        built(&["set.", "description"]),
        // The card grid and its filter row: on Cards.
        built(&["card_image::", "view"]),
        built(&["render_filter_", "row"]),
        built(&["card_", "menu"]),
        built(&["flag_", "badge"]),
        // The lint list: on Issues.
        built(&["render_", "lints"]),
        built(&["LINTS ", "·"]),
        built(&["lint_", "freshness"]),
        // The goal settings: goals.toml's Preview.
        built(&["goal_", "field"]),
        built(&["render_goals_", "page"]),
        built(&["GoalEdit::", "Preset"]),
        built(&["Reset All to ", "Base"]),
    ];
    for source in SOURCES {
        for text in &gone {
            assert!(!source.contains(text.as_str()), "{text} is still on the set page");
        }
    }
}

#[test]
fn the_set_page_keeps_its_actions_numbers_skeleton_and_links() {
    let all = SOURCES.concat();
    let header = SOURCES[1];
    let at = |label: &str| header.find(label).unwrap_or_else(|| panic!("no {label}"));
    // The heading's actions, Edit Goals first.
    assert!(
        at("\"overview-edit-goals\"") < at("\"overview-fill-gaps\"")
            && at("\"overview-fill-gaps\"") < at("\"overview-missing-art\"")
    );
    for label in ["Edit Goals", "Fill skeleton gaps", "Art for cards without art", "OverviewEvent::EditGoals"] {
        at(label);
    }
    // The numbers against the goals.
    for panel in ["\"CARDS\"", "\"RARITY\"", "\"COLOURS\"", "MANA CURVE", "\"CREATURES AT COMMON\"", "\"CARD TYPES\""] {
        assert!(all.contains(panel), "no {panel} panel");
    }
    // The skeleton (its cells open Cards), common curves, archetypes, keywords.
    for text in ["SKELETON", "COMMON CURVE BY COLOUR", "ARCHETYPES", "render_keywords", "CardsFocus::Cell"] {
        assert!(all.contains(text), "no {text}");
    }
    // The summary links to Cards, Issues and the goals.
    let summary = SOURCES[6];
    for event in ["OverviewEvent::OpenCards", "OverviewEvent::OpenIssues", "OverviewEvent::EditGoals"] {
        assert!(summary.contains(event), "the summary has no {event}");
    }
}

#[test]
fn the_summary_says_how_the_set_stands() {
    use super::summary::{goals_status, issues_status};
    assert_eq!(issues_status([0, 137, 12], 4), "0 errors · 137 warnings · 12 suggestions · 4 flagged");
    assert_eq!(issues_status([1, 1, 1], 0), "1 error · 1 warning · 1 suggestion");
    let set = card::SetMeta::default();
    // An empty set is under its goals everywhere it has one.
    let report = card::design::Report::of(&set, std::iter::empty());
    let status = goals_status(&report);
    assert!(status.starts_with("4 rarities, 8 colours") && status.ends_with("under goal"), "{status}");
}
