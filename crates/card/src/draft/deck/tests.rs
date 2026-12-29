use super::*;
use crate::Face;
use crate::draft::Pick;

fn spell(name: &str, cost: &str) -> Card {
    Card { name: name.into(), type_line: Some("Creature".into()), mana_cost: Some(cost.into()), ..Card::default() }
}

fn land(name: &str, rules: &str) -> Card {
    Card { name: name.into(), type_line: Some("Land".into()), rules_text: Some(rules.into()), ..Card::default() }
}

fn add(d: &mut Draft, card: Card) -> Id {
    let id = d.deal.copies.len();
    d.deal.copies.push(card.name.clone());
    d.deal.cards.insert(card.name.clone(), card);
    id
}

fn take(d: &mut Draft, seat: usize, card: Card) -> Id {
    let chosen = add(d, card);
    d.picks.push(Pick { seat, chosen, ..Pick::default() });
    chosen
}

#[test]
fn validate_physical_copies_not_names_and_check_counts_before_adding() {
    let mut d = Draft::default();
    let card = spell("Twin", "{W}");
    let main: Vec<_> = (0..5).map(|_| take(&mut d, 0, card.clone())).collect();
    let foreign = take(&mut d, 1, card.clone());
    let unpicked = add(&mut d, card);
    let mut b = Build { main, basics: [35, 0, 0, 0, 0], ..Build::default() };
    validate(&d, &b).unwrap();
    for id in [b.main[0], foreign, unpicked, usize::MAX] {
        b.main.push(id);
        assert!(validate(&d, &b).is_err());
        b.main.pop();
    }
    b.basics[0] = 36;
    validate(&d, &b).unwrap(); // 41 is legal.
    b.basics[0] = 34;
    assert!(validate(&d, &b).is_err());
    b.basics = [usize::MAX, 1, 0, 0, 0];
    assert!(validate(&d, &b).is_err());
    b.basics = [99; 5];
    assert!(validate(&d, &b).is_err());
}

#[test]
fn require_bot_review_and_matching_seat() {
    let d = Draft::default();
    let mut b = Build { seat: 1, source: Source::Llm("test".into()), basics: [0, 0, 0, 40, 0], ..Build::default() };
    assert!(validate(&d, &b).is_err());
    b.assessment = "Too many lands.".into();
    b.strategy_review = " \n".into();
    assert!(validate(&d, &b).is_err());
    b.strategy_review = "No spells were available.".into();
    validate(&d, &b).unwrap();
    for seat in [0, SEATS, usize::MAX] {
        b.seat = seat;
        assert!(validate(&d, &b).is_err());
    }
    b.seat = 1;
    b.source = Source::Human;
    assert!(validate(&d, &b).is_err());
}

#[test]
fn counted_list_includes_all_and_only_this_seats_cards() {
    let mut d = Draft::default();
    let mut card = spell("Day", "{1}{W}");
    card.faces.push(Face { name: "Night".into(), ..Face::default() });
    let main = vec![take(&mut d, 0, card.clone()), take(&mut d, 0, card.clone()), take(&mut d, 0, land("Plains", ""))];
    take(&mut d, 1, spell("Secret", "{U}"));
    take(&mut d, 0, card);
    take(&mut d, 0, land("Island", ""));
    let b = Build { main, basics: [37, 0, 0, 0, 0], ..Build::default() };
    assert_eq!(list(&d, &b), "Deck\n2 Day // Night\n38 Plains\n\nSideboard\n1 Day // Night\n1 Island\n");
    let names = list_with_names(&d, &b, |_| "Same".into(), BASICS.map(String::from));
    assert_eq!(names, "Deck\n2 Same\n38 Same\n\nSideboard\n1 Same\n1 Same\n");
}

#[test]
fn suggest_by_pip_share_including_lands_already_selected() {
    let mut d = Draft::default();
    let mut main: Vec<_> = (0..23).map(|_| take(&mut d, 0, spell("Gold", "{2}{G}{G}{U}"))).collect();
    assert_eq!(suggest(&d, &main), [0, 6, 0, 0, 11]);
    main.push(take(&mut d, 0, land("Forest", "")));
    assert_eq!(suggest(&d, &main), [0, 6, 0, 0, 10]);
    for _ in 0..17 {
        main.push(take(&mut d, 0, land("Island", "")));
    }
    assert_eq!(suggest(&d, &main), [0; 5]);
}

#[test]
fn hybrid_costs_need_only_one_color_and_payment_is_not_production() {
    let mut d = Draft::default();
    let hybrid = take(&mut d, 0, spell("Flexible", "{W/U}{2/R}{G/P}"));
    let blue = take(&mut d, 0, land("Estuary", "{B}, {T}: Add {U}."));
    let black = take(&mut d, 0, spell("Ambush", "{3}{B}"));
    assert_eq!(suggest(&d, &[hybrid, blue]), [0, 38, 0, 0, 0]);
    let mut b = Build { main: vec![hybrid, blue, black], basics: [0, 37, 0, 0, 0], ..Build::default() };
    assert!(assess(&d, &b).contains("Missing land sources for black."));
    b.basics = suggest(&d, &b.main);
    assert!(!assess(&d, &b).contains("Missing"));
}

#[test]
fn local_pick_uses_the_seats_curve_not_other_pools_or_designer_tags() {
    let mut d = Draft::default();
    for _ in 0..7 {
        take(&mut d, 1, spell("One", "{1}{W}"));
    }
    take(&mut d, 1, spell("Two", "{1}{R}"));
    let offer = [
        add(&mut d, spell("Cheap", "{1}{R}")),
        add(&mut d, spell("Curve", "{2}{R}")),
        add(&mut d, spell("Splash", "{2}{B}")),
    ];
    let reply = local_pick(&d, 1, &offer);
    assert_eq!(reply.0, offer[1]);
    assert!(reply.1.contains("Curve") && reply.2.contains("red"));
    for _ in 0..20 {
        take(&mut d, 2, spell("Secret", "{B}{B}"));
    }
    d.deal.cards.get_mut("Splash").unwrap().archetype.push("WR".into());
    assert_eq!(local_pick(&d, 1, &offer), reply);
    let (pick, reason, strategy) = local_pick(&d, 1, &offer[2..]);
    assert_eq!(pick, offer[2]);
    assert!(reason.contains("Forced") && !strategy.trim().is_empty());
}

#[test]
fn preferences_can_outweigh_an_opening_guide_nudge() {
    let mut d = Draft::default();
    let bear = add(&mut d, spell("Bear", "{1}{G}"));
    let second = add(&mut d, spell("Second", "{1}{G}"));
    let mut removal = spell("Banish", "{2}{W}");
    removal.type_line = Some("Instant".into());
    removal.rules_text = Some("Exile target creature.".into());
    let answer = add(&mut d, removal);
    d.guide = vec!["Bear".into()];
    assert_eq!(local_pick(&d, 1, &[bear, second, answer]).0, bear);
    assert_eq!(local_pick(&d, 4, &[bear, second, answer]).0, answer);
}

#[test]
fn guide_can_tip_a_close_opener_then_fades_and_returns_on_a_pivot() {
    let mut d = Draft::default();
    let first = add(&mut d, spell("First", "{2}{W}"));
    let mut other = spell("Other", "{2}{W}");
    other.rarity = Some("uncommon".into());
    let second = add(&mut d, other);
    let offer = [first, second];
    let pick = |d: &Draft| local_pick(d, 1, &offer).0;
    assert_eq!(pick(&d), second, "blind: the uncommon has a two-point edge");
    d.guide = vec!["First".into(), "Other".into()];
    assert_eq!(guide_use(&d, &d.pool(1)), GuideUse::FirstPick);
    assert_eq!(pick(&d), first, "pack one, pick one can overcome that small edge");
    take(&mut d, 1, spell("White", "{W}"));
    assert_eq!(guide_use(&d, &d.pool(1)), GuideUse::Open);
    assert_eq!(pick(&d), second, "choosing a second color gets a smaller nudge");
    for _ in 0..4 {
        take(&mut d, 1, spell("White", "{W}"));
        take(&mut d, 1, spell("Blue", "{U}"));
    }
    // Equal cards: even a perfect rank doesn't decide a settled seat's choice.
    d.deal.cards.get_mut("Other").unwrap().rarity = None;
    assert_eq!(guide_use(&d, &d.pool(1)), GuideUse::Settled);
    assert_eq!(pick(&d), second);
    take(&mut d, 1, spell("Red", "{R}"));
    assert_eq!(guide_use(&d, &d.pool(1)), GuideUse::Settled);
    take(&mut d, 1, spell("Red", "{R}"));
    assert_eq!(guide_use(&d, &d.pool(1)), GuideUse::Open);
    assert_eq!(pick(&d), first, "the guide helps again while pivoting");
    assert_eq!(guide_use(&d, &d.pool(2)), GuideUse::FirstPick, "other seats are private");
}

#[test]
fn offline_decks_use_fixing_make_cuts_and_leave_other_seats_alone() {
    let mut d = Draft::default();
    for seat in 1..SEATS {
        for _ in 0..13 {
            take(&mut d, seat, spell("Scout", "{1}{G}"));
            take(&mut d, seat, spell("Knight", "{2}{W}"));
        }
        let dual = take(&mut d, seat, land("Meadow", "{T}: Add {G} or {W}."));
        let off = take(&mut d, seat, spell("Stray", "{R}{R}"));
        d.picks.last_mut().unwrap().offered = vec![off];
        let b = local_build(&d, seat);
        validate(&d, &b).unwrap();
        assert_eq!(b.source, Source::Local);
        assert_eq!(b.main.len(), 24);
        assert!(b.main.contains(&dual) && !b.main.contains(&off));
        assert_eq!(b.basics[0] + b.basics[4], 16);
        assert_eq!(b.basics.iter().sum::<usize>(), 16);
        assert!(b.assessment.contains("17 lands"));
        assert!(b.strategy_review.contains("opening"));
        assert!(b.strategy_review.contains("Scout") && b.strategy_review.contains("0/1"));
        assert!(b.assessment.contains("Hardest cut"));
        assert_eq!(local_build(&d, seat), b);
    }
}

#[test]
fn tiny_colorless_pool_can_still_finish_with_free_basics() {
    let mut d = Draft::default();
    let id = take(&mut d, 3, spell("Cog", "{2}"));
    let b = local_build(&d, 3);
    validate(&d, &b).unwrap();
    assert_eq!(b.main, [id]);
    assert_eq!(b.basics.iter().sum::<usize>(), 39);
    assert!(b.assessment.contains("flood"));
}

#[test]
fn draft_night_finishes_offline_with_seven_valid_decks() -> Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = crate::draft::supply::deal(&root, "draft-night", true, None, 0)?;
    let mut d = Draft { deal, local: true, ..Draft::default() };
    for _ in 0..3 * d.deal.size() {
        for seat in 0..SEATS {
            let turn = d.turn(seat).unwrap();
            if seat == 0 {
                let id = turn.offered[0];
                d.lock(seat, turn, id, Source::Human, String::new(), String::new())?;
            } else {
                let (id, reason, strategy) = local_pick(&d, seat, &turn.offered);
                d.lock(seat, turn, id, Source::Local, reason, strategy)?;
            }
        }
    }
    assert!(d.complete());
    for seat in 1..SEATS {
        let b = local_build(&d, seat);
        assert_eq!(b.main.len() + b.basics.iter().sum::<usize>(), 40);
        assert!(!b.assessment.contains("Missing land sources"), "{}", b.assessment);
        d.builds.push(b);
    }
    crate::draft::validate(&d)
}

#[test]
fn cuts_use_working_copies_and_excess_basics_but_stop_at_forty() {
    let mut d = Draft::default();
    let mut b = Build { basics: [9, 8, 0, 0, 0], ..Default::default() };
    for i in 0..23 {
        b.main.push(take(&mut d, 0, spell(&format!("Body {i}"), if i < 12 { "{W}" } else { "{U}" })));
    }
    assert!(cuts(&d, &b).is_empty());
    let id = take(&mut d, 0, spell("Splash", "{R}"));
    b.main.push(id);
    assert!(matches!(cuts(&d,&b)[0],Cut::Pick(i,why) if i==id && why.contains("outside")));
    b.main.pop();
    b.basics[4] = 1;
    assert_eq!(cuts(&d, &b), vec![Cut::Basic(4)]);
}

#[test]
fn sideboard_basics_are_listed_there_and_count_for_neither_the_deck_nor_a_game() {
    let mut d = Draft::default();
    let main = vec![take(&mut d, 0, spell("Bear", "{G}"))];
    let mut b = Build { main, basics: [0, 0, 0, 0, 38], side_basics: [3, 0, 0, 0, 1], ..Build::default() };
    assert!(validate(&d, &b).is_err(), "39 cards: the sideboard's don't count");
    b.basics[4] = 39;
    validate(&d, &b).unwrap();
    assert_eq!(list(&d, &b), "Deck\n1 Bear\n39 Forest\n\nSideboard\n1 Forest\n3 Plains\n");
    let without = Build { side_basics: [0; 5], ..b.clone() };
    let game = |b: &Build| crate::game::setup::from_build(&d, b, "Ann").unwrap().stems;
    assert_eq!(game(&b), game(&without));
    assert_eq!(game(&b).len(), 40);
    b.side_basics[0] = usize::MAX;
    assert!(validate(&d, &b).is_err());
}
