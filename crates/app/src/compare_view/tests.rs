use super::Kind;
use super::charts::{average, count, percent, slack};

#[test]
fn numbers_read_short() {
    assert_eq!(count(3.), "3");
    assert_eq!(count(2.62), "2.6");
    assert_eq!(count(12.4), "12");
    assert_eq!(percent(0.384), "38%");
    assert_eq!(average(None), "–");
    assert_eq!(average(Some(2.25)), "2.2");
    // Half a card, or 15% of a bigger goal.
    assert_eq!(slack(1.), 0.5);
    assert!((slack(20.) - 3.).abs() < 1e-6);
}

#[test]
fn each_overview_has_its_own_tab() {
    assert_ne!(Kind::Creatures.tab_file(), Kind::ManaCosts.tab_file());
    assert_eq!(Kind::Creatures.title(), "Creature overview");
    assert_eq!(Kind::ManaCosts.title(), "Mana cost overview");
}
