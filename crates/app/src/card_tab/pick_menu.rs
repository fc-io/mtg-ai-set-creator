//! The Pick Order tab's header menus as data, apart from drawing them
//! ([`super::pick_header`]): what each dropdown lists (Defaults, Print
//! order, Print setup), which entry is ticked, and what each does to
//! `pickorder.toml`'s text ([`apply`]), so the menus can be tested
//! without a window.

use card::pickorder::{self, Paper, PickOrder, PrintOrder, PrintSettings};

/// What a header menu entry does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PickAction {
    /// Every card 4×, by file name, printed in that order.
    ResetDefault,
    /// The limited default, after its bar has shown the result.
    LimitedDefault,
    /// Play Booster packs, after its bar has asked how many.
    PlayBoosterPacks,
    Order(PrintOrder),
    /// A new seed for print sheets or packs.
    Reshuffle,
    Paper(Paper),
    Bleed(f32),
    Gap(f32),
    CropMarks,
    Backs,
}

/// A line of a dropdown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    /// A section's name, greyed.
    Label(&'static str),
    Separator,
    /// A choice, ticked when `checked`.
    Item {
        label: String,
        checked: bool,
        action: PickAction,
    },
}

fn item(label: impl Into<String>, checked: bool, action: PickAction) -> Row {
    Row::Item { label: label.into(), checked, action }
}

/// "Defaults": the ways to fill the list (or the print run) in one go.
pub(super) fn defaults_menu(limited: &str) -> Vec<Row> {
    vec![
        item("Reset to default (4× by name)", false, PickAction::ResetDefault),
        item(format!("Limited default ({limited})…"), false, PickAction::LimitedDefault),
        item("Play Booster packs…", false, PickAction::PlayBoosterPacks),
    ]
}

/// "Print order": the three orders, the current one ticked, and for the
/// generated ones a new seed (and for packs, how many).
pub(super) fn order_menu(print: &PrintSettings) -> Vec<Row> {
    let mut rows = vec![
        item("Pick order", print.order == PrintOrder::Pick, PickAction::Order(PrintOrder::Pick)),
        item("Print sheets", print.order == PrintOrder::Sheets, PickAction::Order(PrintOrder::Sheets)),
        item(
            format!("Packs ({})", print.packs),
            print.order == PrintOrder::Packs,
            PickAction::Order(PrintOrder::Packs),
        ),
    ];
    if print.order.seeded() {
        rows.push(Row::Separator);
        rows.push(item(format!("Reshuffle (seed {})", print.seed), false, PickAction::Reshuffle));
    }
    if print.order == PrintOrder::Packs {
        rows.push(item("Number of packs…", false, PickAction::PlayBoosterPacks));
    }
    rows
}

/// "Print setup": paper, bleed, gap, crop marks and card backs.
pub(super) fn setup_menu(print: &PrintSettings) -> Vec<Row> {
    let mut rows = vec![Row::Label("Paper")];
    rows.extend(Paper::ALL.iter().map(|&paper| item(paper.label(), print.paper == paper, PickAction::Paper(paper))));
    rows.push(Row::Label("Bleed"));
    rows.extend([0., 1., 3.].map(|mm| item(format!("{mm} mm"), print.bleed_mm == mm, PickAction::Bleed(mm))));
    rows.push(Row::Label("Gap"));
    rows.extend([0., 2., 4.].map(|mm| item(format!("{mm} mm"), print.gap_mm == mm, PickAction::Gap(mm))));
    rows.push(Row::Separator);
    rows.push(item("Crop marks", print.crop_marks, PickAction::CropMarks));
    rows.push(item("Card backs (back.png, mirrored for duplex)", print.backs, PickAction::Backs));
    rows
}

/// What an action comes to: a new text, or a bar to show first.
#[derive(Debug, PartialEq)]
pub(super) enum Effect {
    Text(String),
    ConfirmLimited,
    ConfirmPacks,
}

/// `action` applied to `text`, given the set's card files `names` and a
/// source of new seeds.
pub(super) fn apply(
    action: PickAction,
    text: &str,
    names: &[String],
    fresh_seed: impl FnOnce() -> u64,
) -> Result<Effect, String> {
    let (order, _) = PickOrder::parse(text)?;
    let current = order.print;
    let print = |change: &dyn Fn(&mut PrintSettings)| {
        let mut print = current.clone();
        change(&mut print);
        pickorder::set_print(text, &print).map(Effect::Text)
    };
    match action {
        PickAction::ResetDefault => {
            let text = pickorder::edit(text, |entries| *entries = PickOrder::default_for(names).entries)?;
            pickorder::set_print_order(&text, PrintOrder::Pick, None).map(Effect::Text)
        }
        PickAction::LimitedDefault => Ok(Effect::ConfirmLimited),
        PickAction::PlayBoosterPacks => Ok(Effect::ConfirmPacks),
        PickAction::Order(order) => {
            // A first switch to a generated order gets a seed of its own.
            let fresh = (order.seeded() && current.seed == 0).then(fresh_seed);
            pickorder::set_print_order(text, order, fresh).map(Effect::Text)
        }
        PickAction::Reshuffle => pickorder::set_print_order(text, current.order, Some(fresh_seed())).map(Effect::Text),
        PickAction::Paper(paper) => print(&|p| p.paper = paper),
        PickAction::Bleed(mm) => print(&|p| p.bleed_mm = mm),
        PickAction::Gap(mm) => print(&|p| p.gap_mm = mm),
        PickAction::CropMarks => print(&|p| p.crop_marks = !p.crop_marks),
        PickAction::Backs => print(&|p| p.backs = !p.backs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str =
        "cards = [\n  \"2 bolt\", # good\n  \"1 elf\",\n]\n\n[print]\npaper = \"a4\"\norder = \"sheets\"\nseed = 5\n";

    fn names() -> Vec<String> {
        vec!["bolt".into(), "elf".into(), "ox".into()]
    }

    fn text(action: PickAction) -> String {
        match apply(action, TEXT, &names(), || 77).unwrap() {
            Effect::Text(text) => text,
            other => panic!("{action:?} gave {other:?}"),
        }
    }

    fn actions(rows: &[Row]) -> Vec<PickAction> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Item { action, .. } => Some(*action),
                _ => None,
            })
            .collect()
    }

    fn ticked(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Item { label, checked: true, .. } => Some(label.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_menus_hold_what_the_buttons_did() {
        assert_eq!(
            actions(&defaults_menu("1R · 2U · 6C")),
            [PickAction::ResetDefault, PickAction::LimitedDefault, PickAction::PlayBoosterPacks]
        );
        let print = PickOrder::parse(TEXT).unwrap().0.print;
        assert_eq!(ticked(&order_menu(&print)), ["Print sheets"]);
        assert!(actions(&order_menu(&print)).contains(&PickAction::Reshuffle));
        let pick = PrintSettings::default();
        assert!(!actions(&order_menu(&pick)).contains(&PickAction::Reshuffle));
        assert_eq!(ticked(&setup_menu(&pick)), ["A4", "0 mm", "0 mm", "Crop marks"]);
        let packs = PrintSettings { order: PrintOrder::Packs, ..pick };
        assert!(actions(&order_menu(&packs)).ends_with(&[PickAction::Reshuffle, PickAction::PlayBoosterPacks]));
    }

    #[test]
    fn menu_actions_edit_the_file_as_the_buttons_did() {
        let print = PickOrder::parse(TEXT).unwrap().0.print;
        let with = |change: &dyn Fn(&mut PrintSettings)| {
            let mut print = print.clone();
            change(&mut print);
            pickorder::set_print(TEXT, &print).unwrap()
        };
        let reset = pickorder::edit(TEXT, |e| *e = PickOrder::default_for(&names()).entries).unwrap();
        assert_eq!(text(PickAction::ResetDefault), pickorder::set_print_order(&reset, PrintOrder::Pick, None).unwrap());
        assert_eq!(
            text(PickAction::Reshuffle),
            pickorder::set_print_order(TEXT, PrintOrder::Sheets, Some(77)).unwrap()
        );
        assert_eq!(
            text(PickAction::Order(PrintOrder::Pick)),
            pickorder::set_print_order(TEXT, PrintOrder::Pick, None).unwrap()
        );
        // Packs keep the seed there is; a file without one gets a new one.
        assert_eq!(
            text(PickAction::Order(PrintOrder::Packs)),
            pickorder::set_print_order(TEXT, PrintOrder::Packs, None).unwrap()
        );
        let Effect::Text(fresh) = apply(PickAction::Order(PrintOrder::Sheets), "cards = []\n", &[], || 9).unwrap()
        else {
            panic!()
        };
        assert_eq!(PickOrder::parse(&fresh).unwrap().0.print.seed, 9);
        assert_eq!(text(PickAction::Paper(Paper::Letter)), with(&|p| p.paper = Paper::Letter));
        assert_eq!(text(PickAction::Bleed(3.)), with(&|p| p.bleed_mm = 3.));
        assert_eq!(text(PickAction::Gap(2.)), with(&|p| p.gap_mm = 2.));
        assert_eq!(text(PickAction::CropMarks), with(&|p| p.crop_marks = false));
        assert_eq!(text(PickAction::Backs), with(&|p| p.backs = true));
        assert!(text(PickAction::Paper(Paper::Letter)).contains("\"2 bolt\", # good"));
        assert_eq!(apply(PickAction::LimitedDefault, TEXT, &[], || 0), Ok(Effect::ConfirmLimited));
        assert_eq!(apply(PickAction::PlayBoosterPacks, TEXT, &[], || 0), Ok(Effect::ConfirmPacks));
    }
}
