use anyhow::Result;
use card::draft::{Build, Deal, Draft, SEATS, Source, deck, ranking::Filter, supply, validate};
use card::print_run;
use std::fs;

#[test]
fn arena_combines_booster_picks_and_saved_sealed_decks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("card"))?;
    fs::create_dir(root.join("print runs"))?;
    for stem in ["a", "b", "c", "d"] {
        fs::write(root.join(format!("card/{stem}.toml")), format!("name='{stem}'"))?;
    }
    fs::write(
        print_run::run_path(root, "cube"),
        "kind='print-run'\nseed=42\n[sheet]\norder='list'\ncards=['24 a','24 b','24 c','24 d']",
    )?;
    let offers = |history: &[Draft], filter| supply::arena(root, "cube", false, None, history, filter);
    let neutral = offers(&[], Filter::Both)?;

    // Every seat takes A first and D last whenever there's a choice.
    let deal = supply::deal(root, "cube", false, None, 4)?;
    let mut booster = Draft { id: "booster".into(), deal, ..Default::default() };
    for _ in 0..booster.deal.picks_per_seat() {
        for seat in 0..SEATS {
            let turn = booster.turn(seat).unwrap();
            let chosen = turn.offered.iter().copied().min_by_key(|&id| &booster.deal.copies[id]).unwrap();
            let source = if seat == 0 { Source::Human } else { Source::Llm("test".into()) };
            booster.lock(seat, turn, chosen, source, "Best available".into(), "Prefer A".into())?;
        }
    }
    validate(&booster)?;

    // The full cube fits in six packs. Save a human deck playing every B and nothing else from the pool.
    let deal = supply::sealed(root, "cube", false, None, 16)?;
    let mut sealed = Draft { id: "sealed".into(), deal, ..Default::default() };
    let pool = sealed.pool(0);
    let main = pool.iter().copied().filter(|&id| sealed.deal.copies[id] == "b").collect::<Vec<_>>();
    sealed.builds.push(Build { basics: deck::suggest(&sealed, &main), main, ..Default::default() });
    validate(&sealed)?;
    assert!(sealed.picks.is_empty());

    let mut history = [booster, sealed];
    let picks = offers(&history[..1], Filter::Both)?;
    let decks = offers(&history[1..], Filter::Both)?;
    let mixed = offers(&history, Filter::Both)?;
    let count = |deal: &Deal, stem: &str| deal.copies.iter().filter(|&s| s == stem).count();
    assert!(count(&picks, "a") > count(&neutral, "a"));
    assert!(count(&decks, "b") > count(&neutral, "b"));
    assert_ne!(mixed.copies, neutral.copies);
    assert_ne!(mixed.copies, picks.copies);
    assert_ne!(mixed.copies, decks.copies);
    assert_eq!(offers(&history, Filter::Llm)?, offers(&history[..1], Filter::Llm)?);
    history[1].excluded = true;
    assert_eq!(offers(&history, Filter::Both)?, picks);

    // A newer all-basics or whole-pool build supersedes the earlier preference without making a choice.
    history[1].excluded = false;
    for main in [Vec::new(), pool] {
        let basics = deck::suggest(&history[1], &main);
        history[1].builds.push(Build { main, basics, ..Default::default() });
        validate(&history[1])?;
        assert_eq!(offers(&history, Filter::Both)?, picks);
    }
    Ok(())
}
