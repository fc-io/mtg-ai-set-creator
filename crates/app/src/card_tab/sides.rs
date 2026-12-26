//! Both sides at once: a double-faced card's front and back (transform,
//! modal double-faced, battle, meld) side by side in the preview, or one
//! above the other in a tall, narrow pane, each under a label ("Front ·
//! Delver of Secrets"), when both fit at a readable size ([`pair_fit`]).
//! Otherwise the preview shows one side, as before. `⌘⇧F` goes round
//! both sides, the front only and the back only ([`flip_step`]); clicking
//! a side makes it the sidebar's face. A battle's front lies on its side
//! beside its back, so it reads as printed. Split, adventure and flip
//! cards are one image and show as one.

use std::cell::RefCell;
use std::path::Path;

use card::Card;
use card::faces::{CardLayout, MeldHalf};
use card::lang::Locale;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardTab, overlay, rotation, zoom};
use crate::theme;

/// The space between the two sides.
const GAP: Pixels = px(24.);
/// A label's line and the space under it.
const LABEL: Pixels = px(24.);
/// The highlight round a side: its border and the space inside it.
const FRAME: Pixels = px(4.);
/// The least a side shows at, at 100%: smaller, one side shows instead.
const MIN_READABLE: Pixels = px(160.);
/// How much smaller than one side alone the two may be, at least.
const MIN_SHARE: f32 = 0.75;

/// How the two sides sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// Side by side.
    Row,
    /// One above the other.
    Column,
}

/// The tab's both-sides state: whether it shows both when they fit, and
/// the melded card's name for a meld card's back label.
pub(super) struct SidesState {
    pub both: bool,
    meld: RefCell<Option<MeldCache>>,
}

/// The card [`SidesState::meld`] was looked up for (its name, meld fields
/// and language), and the melded card's name and half, if found.
type MeldCache = (String, Option<(String, MeldHalf)>);

impl Default for SidesState {
    fn default() -> Self {
        Self { both: true, meld: Default::default() }
    }
}

/// The box of a side `sideways` or upright, in card widths.
fn extent(sideways: bool) -> (f32, f32) {
    if sideways { (zoom::ASPECT, 1.) } else { (1., zoom::ASPECT) }
}

/// The widest card (its upright width, up to [`zoom::BASE_WIDTH`]) each
/// side can be in `room` arranged `arrange`, with labels, frames and the
/// gap; `sideways` says which side lies on its side.
pub fn arranged_fit(room: Size<Pixels>, sideways: [bool; 2], arrange: Arrange) -> Pixels {
    let wide = f32::from(room.width - zoom::PADDING * 2.);
    let tall = f32::from(room.height - zoom::PADDING * 2.);
    let [(aw, ah), (bw, bh)] = sideways.map(extent);
    let frame = f32::from(FRAME) * 2.;
    let (gap, label) = (f32::from(GAP), f32::from(LABEL));
    let fit = match arrange {
        Arrange::Row => ((wide - gap - frame * 2.) / (aw + bw)).min((tall - label - frame) / ah.max(bh)),
        Arrange::Column => ((wide - frame) / aw.max(bw)).min((tall - gap - (label + frame) * 2.) / (ah + bh)),
    };
    px(fit.max(0.)).min(zoom::BASE_WIDTH)
}

/// Whether both sides fit `room` at a readable size, and how: side by
/// side or stacked, whichever shows them larger (side by side on a tie),
/// and the card's width at 100%. They fit when each is at least
/// [`MIN_SHARE`] of one side alone (turned `turns`) and [`MIN_READABLE`].
pub fn pair_fit(room: Size<Pixels>, turns: u8, sideways: [bool; 2]) -> Option<(Arrange, Pixels)> {
    let alone = zoom::fit_width(room, turns).min(zoom::BASE_WIDTH);
    let row = arranged_fit(room, sideways, Arrange::Row);
    let column = arranged_fit(room, sideways, Arrange::Column);
    let best = if column > row { (Arrange::Column, column) } else { (Arrange::Row, row) };
    (best.1 >= alone * MIN_SHARE && best.1 >= MIN_READABLE).then_some(best)
}

/// The quarter turns side `side` gets beyond the tab's own: a battle's
/// front (drawn on its side) is turned to read beside its upright back.
pub fn extra_turns(card: &Card, side: usize) -> u8 {
    u8::from(card.card_layout() == CardLayout::Battle && side == 0)
}

/// The labels over the two sides: "Front · <name>" and "Back · <name>",
/// a meld card's back "Back · top half of <melded card>" (`meld`: the
/// melded card's name and the half; `None` when it isn't found). Names
/// as `names` lists them, as the sides are drawn ([`crate::card_names`]).
pub fn labels(card: &Card, names: &Locale, meld: Option<&(String, MeldHalf)>) -> [String; 2] {
    let front = format!("Front · {}", names.name(card));
    let back = match (card.card_layout(), meld) {
        (CardLayout::Meld, Some((name, MeldHalf::Top))) => format!("Back · top half of {name}"),
        (CardLayout::Meld, Some((name, MeldHalf::Bottom))) => format!("Back · bottom half of {name}"),
        _ => match card.faces.first() {
            Some(_) if card.card_layout() != CardLayout::Meld => format!("Back · {}", names.face_name(card, 1)),
            _ => "Back".to_string(),
        },
    };
    [front, back]
}

/// What `⌘⇧F` does to (showing both, the side shown or active), when both
/// sides fit: both → the front alone → the back alone → both, the back
/// staying active. When they don't fit it turns to the other side.
pub fn flip_step(both_fit: bool, both: bool, side: usize, sides: usize) -> (bool, usize) {
    let sides = sides.max(1);
    match (both_fit, both, side % sides) {
        (false, _, side) => (both, (side + 1) % sides),
        (true, true, _) => (false, 0),
        (true, false, 0) => (false, 1),
        (true, false, side) => (true, side),
    }
}

impl CardTab {
    /// How the preview shows both sides, and the card's width (zoomed), when
    /// it does: a card with a back, both wanted and fitting.
    pub(super) fn both_layout(&self, cx: &App) -> Option<(Arrange, Pixels)> {
        if !self.sides_state.both || !self.both_fit(cx) {
            return None;
        }
        let card = self.preview_card.as_ref()?;
        let (arrange, fit) = pair_fit(self.preview_room(cx)?, self.turns, self.side_sideways(card))?;
        Some((arrange, zoom::shown(zoom::BASE_WIDTH, crate::zoom::get(cx), Some(fit))))
    }

    /// Whether both sides of the card would fit the pane (shown or not).
    pub(super) fn both_fit(&self, cx: &App) -> bool {
        let (Some(card), Some(room)) = (self.preview_card.as_ref(), self.preview_room(cx)) else { return false };
        self.has_back() && pair_fit(room, self.turns, self.side_sideways(card)).is_some()
    }

    /// Whether the preview shows both sides now.
    pub fn shows_both(&self, cx: &App) -> bool {
        self.both_layout(cx).is_some()
    }

    fn side_sideways(&self, card: &Card) -> [bool; 2] {
        [0, 1].map(|side| rotation::sideways(self.turns + extra_turns(card, side)))
    }

    /// The melded card's name (as `names` lists it) and half for a meld
    /// card's back, looked up in the set once per card.
    fn meld_name(&self, card: &Card, root: &Path, names: &Locale) -> Option<(String, MeldHalf)> {
        if !card.is_meld() {
            return None;
        }
        let key = format!("{}\n{:?}\n{:?}\n{}", card.name, card.melds_into, card.meld_with, names.code);
        let mut cache = self.sides_state.meld.borrow_mut();
        if cache.as_ref().is_none_or(|(cached, _)| *cached != key) {
            let found = card::faces::meld_result(root, card).map(|(face, half)| (names.name(&face).to_string(), half));
            *cache = Some((key, found));
        }
        cache.as_ref().and_then(|(_, found)| found.clone())
    }

    /// Both sides of `card`, `width` wide, arranged `arrange`.
    pub(super) fn render_both(
        &self,
        card: &Card,
        (arrange, width): (Arrange, Pixels),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let (set, root) = (self.preview_set(cx), self.project.read(cx).root.clone());
        let names = crate::card_names::locale(&set);
        let labels = labels(card, names, self.meld_name(card, &root, names).as_ref());
        let active = self.side % card.sides().max(1);
        let sides = [0, 1].map(|side| {
            let slot = format!("preview:{}:{side}", self.path.display());
            let turns = (self.turns + extra_turns(card, side)) % 4;
            let image = if turns == 0 {
                let image = crate::card_image::view_side(card, &set, &root, width, side, slot, window, cx);
                overlay::wrap(image, card, side, &self.path, &root, width, window, cx)
            } else {
                crate::card_image::view_side_turned(card, &set, &root, width, side, turns, slot, window, cx)
            };
            let on = side == active;
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .h(LABEL)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .whitespace_nowrap()
                        .text_color(if on { colors.text } else { colors.text_muted })
                        .child(labels[side].clone()),
                )
                .child(
                    div()
                        .id(("card-side", side))
                        .test_support()
                        .p(FRAME - px(2.))
                        .border_2()
                        .rounded(crate::card_image::corner_radius(width) + FRAME)
                        .border_color(if on {
                            colors.border_focused.opacity(0.7)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .when(!on, |el| el.cursor_pointer().hover(|el| el.border_color(colors.border_variant)))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_sidebar_face(side, cx)))
                        .child(image),
                )
        });
        let [front, back] = sides;
        div()
            .flex()
            // Side by side, the labels line up (a battle's front is shorter).
            .map(|el| if arrange == Arrange::Column { el.flex_col().items_center() } else { el.items_start() })
            .gap(GAP)
            .child(front)
            .child(back)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Arrange, CardTab, MIN_SHARE, arranged_fit, extra_turns, flip_step, labels, pair_fit, zoom};
    use card::Card;
    use card::faces::MeldHalf;
    use card::lang::Locale;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};

    fn card(text: &str) -> Card {
        Card::from_toml(text).unwrap()
    }

    const DELVER: &str = "name = \"Delver of Secrets\"\nlayout = \"transform\"\ntype_line = \"Creature\"\n\
                          [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature\"\n";

    #[test]
    fn a_wide_pane_shows_both_side_by_side_at_full_size() {
        let (arrange, width) = pair_fit(size(px(1000.), px(800.)), 0, [false; 2]).unwrap();
        assert_eq!(arrange, Arrange::Row);
        assert_eq!(width, zoom::BASE_WIDTH);
    }

    #[test]
    fn a_narrow_short_pane_falls_back_to_one_side() {
        // One side alone gets 266; two side by side 113, stacked 104.
        assert_eq!(pair_fit(size(px(330.), px(500.)), 0, [false; 2]), None);
        // A tiny pane, never.
        assert_eq!(pair_fit(size(px(200.), px(200.)), 0, [false; 2]), None);
    }

    #[test]
    fn a_tall_narrow_pane_stacks_them() {
        let (arrange, width) = pair_fit(size(px(400.), px(1300.)), 0, [false; 2]).unwrap();
        assert_eq!(arrange, Arrange::Column);
        assert!(width >= px(270.) * MIN_SHARE, "{width:?}");
    }

    #[test]
    fn a_sideways_side_takes_more_room_across() {
        let upright = arranged_fit(size(px(760.), px(700.)), [false; 2], Arrange::Row);
        let battle = arranged_fit(size(px(760.), px(700.)), [true, false], Arrange::Row);
        assert!(battle < upright, "{battle:?} {upright:?}");
        // Turned a quarter, the battle's front is upright and its back on its side.
        let battle = card(
            "name = \"Invasion of Tarkir\"\ntype_line = \"Battle — Siege\"\n[[faces]]\nname = \"Defiant Thundermaw\"\n",
        );
        assert_eq!([0, 1].map(|side| extra_turns(&battle, side)), [1, 0]);
        assert_eq!([0, 1].map(|side| extra_turns(&card(DELVER), side)), [0, 0]);
    }

    #[test]
    fn labels_name_each_side() {
        let en = Locale::english();
        assert_eq!(labels(&card(DELVER), &en, None), ["Front · Delver of Secrets", "Back · Insectile Aberration"]);
        let battle = card(
            "name = \"Invasion of Tarkir\"\ntype_line = \"Battle — Siege\"\n[[faces]]\nname = \"Defiant Thundermaw\"\n",
        );
        assert_eq!(labels(&battle, &en, None)[1], "Back · Defiant Thundermaw");
        let mdfc = card("name = \"Valki\"\nlayout = \"modal_dfc\"\n[[faces]]\nname = \"Tibalt\"\n");
        assert_eq!(labels(&mdfc, &en, None), ["Front · Valki", "Back · Tibalt"]);
        let bruna = card("name = \"Bruna\"\nlayout = \"meld\"\n[[faces]]\nname = \"Brisela\"\n");
        let top = ("Brisela".to_string(), MeldHalf::Top);
        assert_eq!(labels(&bruna, &en, Some(&top)), ["Front · Bruna", "Back · top half of Brisela"]);
        let gisela = card("name = \"Gisela\"\nlayout = \"meld\"\nmelds_into = \"Brisela\"\n");
        let bottom = ("Brisela".to_string(), MeldHalf::Bottom);
        assert_eq!(labels(&gisela, &en, Some(&bottom))[1], "Back · bottom half of Brisela");
        assert_eq!(labels(&gisela, &en, None)[1], "Back");

        // In a set in Swedish, as the sides are drawn; a side left
        // untranslated keeps its English name.
        let sv = Locale::built_in("sv");
        let delver = format!("{DELVER}\n[lang.sv]\nname = \"Spanare\"\n");
        assert_eq!(labels(&card(&delver), &sv, None), ["Front · Spanare", "Back · Insectile Aberration"]);
        let both = format!("{delver}\n[faces.lang.sv]\nname = \"Insektsavart\"\n");
        assert_eq!(labels(&card(&both), &sv, None), ["Front · Spanare", "Back · Insektsavart"]);
    }

    #[test]
    fn flip_goes_round_both_front_and_back() {
        // Both fit: both → front → back → both (the back still active).
        assert_eq!(flip_step(true, true, 1, 2), (false, 0));
        assert_eq!(flip_step(true, false, 0, 2), (false, 1));
        assert_eq!(flip_step(true, false, 1, 2), (true, 1));
        // They don't: the other side, keeping the wish for both.
        assert_eq!(flip_step(false, true, 0, 2), (true, 1));
        assert_eq!(flip_step(false, false, 1, 2), (false, 0));
        // A flip card (one side, two views) turns as before.
        assert_eq!(flip_step(false, true, 1, 2), (true, 0));
    }

    /// A card tab in a headless window on a Delver of Secrets in a set.
    fn delver_tab(cx: &mut TestAppContext) -> (Entity<CardTab>, &mut VisualTestContext, tempfile::TempDir) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir(dir.path().join("card")).unwrap();
        let path = dir.path().join("card/delver_of_secrets.toml");
        std::fs::write(&path, DELVER).unwrap();
        let root = dir.path().to_path_buf();
        let mut tab = None;
        let window = cx.add_window(|window, cx| {
            let project = cx.new(|_| crate::project::Project::open(root));
            let view = cx.new(|cx| CardTab::open(path, project, window, cx));
            tab = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        (tab.unwrap(), cx, dir)
    }

    #[gpui_kit::test]
    fn clicking_a_side_makes_it_the_sidebar_s_face(cx: &mut TestAppContext) {
        let (tab, cx, _dir) = delver_tab(cx);
        // Measured on the first frame, both sides on the next.
        for _ in 0..2 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
        let shown =
            |cx: &mut VisualTestContext| cx.update(|window, _| window.try_find(("card-side", 1usize)).is_some());
        if !tab.read_with(cx, |tab, cx| tab.shows_both(cx)) {
            panic!("the test window is too small for both sides: {:?}", tab.read_with(cx, |tab, _| tab.body()));
        }
        assert!(shown(cx));
        assert_eq!(tab.read_with(cx, |tab, _| tab.sidebar_face()), 0);
        cx.update(|window, cx| window.click(("card-side", 1usize), cx));
        assert_eq!(tab.read_with(cx, |tab, _| (tab.sidebar_face(), tab.shows_back())), (1, true));
        assert!(tab.read_with(cx, |tab, cx| tab.shows_both(cx)), "a click keeps both shown");
        // ⌘⇧F: the front alone, the back alone, both again.
        let flip = |cx: &mut VisualTestContext| {
            tab.update(cx, |tab, cx| tab.flip(cx));
            tab.read_with(cx, |tab, cx| (tab.shows_both(cx), tab.sidebar_face()))
        };
        assert_eq!(flip(cx), (false, 0));
        assert_eq!(flip(cx), (false, 1));
        assert_eq!(flip(cx), (true, 1));
    }
}
