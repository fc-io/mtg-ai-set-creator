//! A section's top row, always one line where it can be: the title and
//! count, the Sort dropdown, in a constructed deck the Layout one
//! (columns or free), and, on the main deck, the land icons
//! ([`super::lands`]) and Suggest Lands; at its end, in a constructed deck,
//! the search field that adds cards ([`Quick`]). The deck's pane gets narrow (both
//! side panels open, a split), so the row is measured and gives way one
//! [`Level`] at a time; only a pane too narrow for the last gets a second
//! line. The field typed in is wide enough to read: its right edge stays, and
//! it grows to the left, over what is there; the row under it stays as it is.
use super::{Sections, done, lands};
use crate::{dropdown, theme, zoom::pt};
use card::deck_columns::{Sort, Spread};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// What a section's top row shows.
pub(crate) struct Header<'a, P> {
    /// Its name and count: "Main Deck · 60".
    pub title: String,
    /// The same, shorter, for a narrow pane: "Main · 60".
    pub short_title: String,
    pub part: P,
    pub sort: Sort,
    /// The sorts its dropdown offers.
    pub choices: &'a [Sort],
    /// What its cards lie on, for its Layout dropdown; `None`: it has none.
    pub spread: Option<Spread>,
    /// The room inside the section, in pixels.
    pub room: f32,
    /// The main deck's: the land icons, for cards this wide, and Suggest
    /// Lands.
    pub lands: Option<f32>,
    pub quick: Option<Quick>,
}

/// The search field at the end of the row.
pub(crate) struct Quick {
    /// It is typed in.
    pub focused: bool,
    pub input: Entity<InputState>,
    /// It fills what it is put in.
    pub field: AnyElement,
}

/// What has given way, each level with the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Level {
    /// Everything shows.
    Full,
    /// "Sort: Mana value ▾" is "Mana value ▾", "Layout: Free ▾" is "Free ▾".
    NoSortWord,
    /// The search field is narrower.
    SmallField,
    /// Suggest Lands is an icon.
    SuggestIcon,
    /// The land icons are smaller.
    SmallLands,
    /// The search field is an icon.
    FieldIcon,
    /// "Main Deck · 60" is "Main · 60".
    ShortTitle,
    /// The land icons are smaller yet and all is closer.
    Tight,
    /// The Layout dropdown is an icon, and all is closer yet: Sort keeps its
    /// name longer.
    LayoutIcon,
    /// The dropdowns are icons, two of them without arrows, and all is
    /// closer yet.
    SortIcon,
    /// The land icons are as small and all is as close as can be.
    Bare,
    /// The land icons and Suggest Lands have a line of their own.
    TwoLines,
}

/// The icons a narrow row's Sort, Layout and Suggest Lands are drawn as (the app
/// ships them: `crate::icons`).
pub(super) const SORT_ICON: IconName = IconName::ArrowDownWideNarrow;
pub(super) const LAYOUT_ICON: IconName = IconName::LayoutDashboard;
pub(super) const SUGGEST_ICON: IconName = IconName::Lightbulb;

const LEVELS: [Level; 11] = [
    Level::Full,
    Level::NoSortWord,
    Level::SmallField,
    Level::SuggestIcon,
    Level::SmallLands,
    Level::FieldIcon,
    Level::ShortTitle,
    Level::Tight,
    Level::LayoutIcon,
    Level::SortIcon,
    Level::Bare,
];

/// The search field's height, and its width when typed in, in points at
/// 100%.
const FIELD_HEIGHT: f32 = 22.;
const FIELD_TYPED: f32 = 240.;

/// The search field's width at `level`, in points at 100%.
fn field_width(level: Level) -> f32 {
    match level {
        Level::Full | Level::NoSortWord => 160.,
        _ if level < Level::FieldIcon => 104.,
        _ => 20.,
    }
}

/// What a dropdown of the row picks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Picks {
    Sort,
    Layout,
}

/// The layouts to choose from.
const LAYOUTS: [Spread; 2] = [Spread::Columns, Spread::Free];

/// How the dropdown names a section's sort: one arranged by hand where
/// that is a state, not a choice (Limited), says so.
fn sort_name(sort: Sort, choices: &[Sort]) -> &'static str {
    if sort == Sort::Custom && !choices.contains(&sort) { "Custom order" } else { sort.label() }
}

/// A dropdown's button, `name` being what is picked in it, `two` whether the
/// row has both: as icons they then have no arrows.
fn picked_button(id: SharedString, what: Picks, name: &'static str, (level, two): (Level, bool), cx: &App) -> Button {
    let (word, icon, from) = match what {
        Picks::Sort => ("Sort", SORT_ICON, Level::SortIcon),
        Picks::Layout => ("Layout", LAYOUT_ICON, Level::LayoutIcon),
    };
    let as_icon = level >= from;
    let button = Button::new(id.clone()).outline().xsmall().dropdown_caret(!(as_icon && two));
    let tip = format!("{word}: {name}");
    match level {
        Level::Full => button.label(tip),
        _ if !as_icon => button.label(name).tooltip(tip),
        _ => button.child(symbol(&id, icon, cx)).tooltip(tip),
    }
}

/// An icon for a button's words; `id` names it for tests.
fn symbol(id: &str, icon: IconName, cx: &App) -> Svg {
    let id = format!("{id}-icon");
    let shown = svg().path(icon.path()).debug_selector(move || id);
    shown.flex_none().size(pt(13.)).text_color(theme::colors(cx).text)
}

fn suggest_button(level: Level, cx: &App) -> Button {
    let button = Button::new("suggest").outline().xsmall();
    if level < Level::SuggestIcon {
        button.label("Suggest Lands")
    } else {
        button.child(symbol("suggest", SUGGEST_ICON, cx)).tooltip("Suggest Lands")
    }
}

fn width_of(element: impl IntoElement, window: &mut Window, cx: &mut App) -> f32 {
    exact_width(element, window, cx).ceil()
}

fn exact_width(element: impl IntoElement, window: &mut Window, cx: &mut App) -> f32 {
    let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    f32::from(element.into_any_element().layout_as_root(room, window, cx).width)
}

fn title(text: String, size: f32) -> Div {
    div().flex_none().whitespace_nowrap().text_size(pt(size)).font_weight(FontWeight::SEMIBOLD).child(text)
}

/// The land icons' size at `level`, in points at 100%.
fn land_size(level: Level) -> f32 {
    match level {
        Level::Full | Level::NoSortWord | Level::SmallField | Level::SuggestIcon => 24.,
        Level::SmallLands | Level::FieldIcon | Level::ShortTitle => 20.,
        Level::Tight | Level::SortIcon | Level::TwoLines => 18.,
        Level::LayoutIcon | Level::Bare => 16.,
    }
}

/// Between the row's parts at `level`, in points at 100%.
fn gap_of(level: Level) -> f32 {
    match level {
        _ if level < Level::Tight => 8.,
        Level::Tight | Level::TwoLines => 5.,
        Level::Bare => 2.,
        _ => 3.,
    }
}

impl<P> Header<'_, P> {
    fn title(&self, level: Level, size: f32) -> Div {
        let text = if level < Level::ShortTitle { &self.title } else { &self.short_title };
        title(text.clone(), size)
    }

    /// The levels its row can have on one line: without a Layout dropdown
    /// there is none to give way.
    fn levels(&self) -> impl Iterator<Item = Level> + use<P> {
        let two = self.spread.is_some();
        LEVELS.into_iter().filter(move |level| two || !matches!(level, Level::LayoutIcon | Level::Bare))
    }
}

/// The first level whose row fits.
fn fit<V: Sections>(header: &Header<V::Part>, window: &mut Window, cx: &mut App) -> Level {
    let (zoom, two) = (crate::zoom::get(cx), header.spread.is_some());
    // By the longest name a dropdown can show, so that picking another never
    // changes the rest of the row.
    let mut names: Vec<_> = header.choices.iter().map(|&sort| sort_name(sort, header.choices)).collect();
    names.push(sort_name(Sort::Custom, header.choices));
    for level in header.levels() {
        let gap = gap_of(level) * zoom;
        let mut longest = |what: Picks, names: &[&'static str]| {
            let mut width = |name| width_of(picked_button("measure".into(), what, name, (level, two), cx), window, cx);
            names.iter().map(|&name| width(name)).fold(0., f32::max) + gap
        };
        let mut row = longest(Picks::Sort, &names);
        if header.spread.is_some() {
            row += longest(Picks::Layout, &LAYOUTS.map(Spread::label));
        }
        row += width_of(header.title(level, V::LOOK.title_size), window, cx);
        if header.lands.is_some() {
            row += gap + lands::row_width(land_size(level), zoom) + gap;
            row += width_of(suggest_button(level, cx), window, cx);
        }
        if header.quick.is_some() {
            row += gap + field_width(level) * zoom;
        }
        if row <= header.room {
            return level;
        }
    }
    Level::TwoLines
}

/// What is before the search field on its line at `level`, as it is drawn:
/// where each begins and ends, and where the field's place begins.
fn before_field<V: Sections>(
    v: &V,
    header: &Header<V::Part>,
    level: Level,
    window: &mut Window,
    cx: &mut Context<V>,
) -> (Vec<(f32, f32)>, f32) {
    let zoom = crate::zoom::get(cx);
    let (gap, two) = (gap_of(level) * zoom, header.spread.is_some());
    // Each with the gap after it.
    let mut widths = Vec::new();
    if level != Level::TwoLines {
        widths.push((exact_width(header.title(level, V::LOOK.title_size), window, cx), gap));
        let sort = (Picks::Sort, sort_name(header.sort, header.choices));
        let layout = header.spread.map(|spread| (Picks::Layout, spread.label()));
        for (what, name) in std::iter::once(sort).chain(layout) {
            let button = picked_button("measure".into(), what, name, (level, two), cx);
            widths.push((exact_width(button, window, cx), gap));
        }
    }
    if let Some(card) = header.lands {
        let icons = lands::land_icons(v, header.part, card, land_size(level), window, cx);
        let between = lands::GAP * zoom;
        let each = (exact_width(icons, window, cx) - 4. * between) / 5.;
        widths.extend([between, between, between, between, gap].map(|after| (each, after)));
        widths.push((exact_width(suggest_button(level, cx), window, cx), gap));
    }
    let mut at = 0.;
    let parts = widths.into_iter().map(|(width, after)| {
        let part = (at, at + width);
        at += width + after;
        part
    });
    (parts.collect(), at)
}

/// The field typed in, over the row.
struct Typed {
    /// From its place's right edge to the left.
    wide: f32,
    /// How far what it covers goes, from there to the left: nothing in the
    /// row shows in part.
    covers: f32,
    /// As high as the row's line: what it is over may be higher than it, and
    /// is covered whole.
    high: f32,
}

/// A press on what belongs to the search field, but isn't its text: typing
/// goes on, or begins.
pub(crate) fn stay_in(input: &Entity<InputState>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let input = input.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        window.prevent_default();
        if !input.focus_handle(cx).is_focused(window) {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
    }
}

/// The search field in its place in the row, `slot` wide; or, `typed` in,
/// over what is to the left of the place too, which keeps its size.
fn quick_add(quick: Quick, id: &'static str, slot: f32, typed: Option<Typed>, cx: &App) -> Stateful<Div> {
    let zoom = crate::zoom::get(cx);
    let place = div()
        .id(SharedString::from(format!("quick-place-{id}")))
        .relative()
        .flex_none()
        .w(px(slot))
        .h(px(FIELD_HEIGHT * zoom));
    let Quick { input, field, .. } = quick;
    if let Some(Typed { wide, covers, high }) = typed {
        let over = div()
            .absolute()
            .top(px((FIELD_HEIGHT * zoom - high) / 2.))
            .right_0()
            .w(px(covers))
            .debug_selector(move || format!("quick-over-{id}"))
            .h(px(high))
            .flex()
            .items_center()
            .justify_end()
            .bg(theme::colors(cx).panel_background)
            .occlude()
            .on_mouse_down(MouseButton::Left, stay_in(&input))
            .child(div().flex_none().w(px(wide)).h(px(FIELD_HEIGHT * zoom)).child(field));
        return place.child(over);
    }
    if slot > field_width(Level::FieldIcon) * zoom {
        return place.child(field);
    }
    let name = SharedString::from(format!("quick-icon-{id}"));
    let tip = format!("Quick Add ({})", crate::keys::label("secondary-f"));
    let button = Button::new(name.clone()).outline().xsmall().child(symbol(&name, IconName::Search, cx)).tooltip(tip);
    let press = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        input.update(cx, |input, cx| input.focus(window, cx));
    };
    place.child(button.on_click(press))
}

/// `button` with a menu of `choices`, the one `now` checked, each doing what
/// `pick` does.
fn picking<V: Sections, T: Copy + PartialEq + 'static>(
    button: Button,
    choices: Vec<(T, &'static str)>,
    now: T,
    pick: impl Fn(&mut V, T, &mut Context<V>) -> anyhow::Result<()> + Copy + 'static,
    cx: &Context<V>,
) -> impl IntoElement {
    let this = cx.entity().downgrade();
    button.dropdown_menu(move |mut menu, _, _| {
        for &(choice, label) in &choices {
            let this = this.clone();
            menu = menu.item(dropdown::choice(label, choice == now).on_click(move |_, _, cx| {
                this.update(cx, |v, cx| {
                    v.acting();
                    let result = pick(v, choice, cx);
                    done(v, result, cx);
                })
                .ok();
            }));
        }
        menu
    })
}

/// A section's top row.
pub(crate) fn header<V: Sections>(
    v: &V,
    header: Header<V::Part>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let zoom = crate::zoom::get(cx);
    let level = fit::<V>(&header, window, cx);
    let (two_lines, slot) = (level == Level::TwoLines, field_width(level) * zoom);
    // On the second line it follows the lands, or has it for itself, at its
    // end.
    let over_lands = two_lines && header.lands.is_some();
    let typed = header.quick.as_ref().is_some_and(|quick| quick.focused).then(|| {
        let (parts, start) = before_field(v, &header, level, window, cx);
        let end = if two_lines && !over_lands { header.room } else { start + slot };
        // Never past the title's start.
        let wide = (FIELD_TYPED * zoom).min(end).max(slot);
        let high = header.lands.map_or(0., |_| lands::row_height(land_size(level), zoom)).max(FIELD_HEIGHT * zoom);
        // From where the first it touches begins, and that one's edge.
        let left = end - wide;
        let touched = parts.iter().find(|(_, right)| *right > left).map_or(left, |(from, _)| (from - 1.).min(left));
        Typed { wide, covers: end - touched.max(0.), high }
    });
    let gap = gap_of(level) * zoom;
    let (title, two) = (header.title(level, V::LOOK.title_size), header.spread.is_some());
    let Header { part, sort, choices, spread, lands, quick, .. } = header;
    let pid = V::part_id(part);
    let quick = quick.map(|quick| quick_add(quick, pid, slot, typed, cx).test_support());
    let (after_lands, quick) = if over_lands { (quick, None) } else { (None, quick) };
    let quick = quick.map(|place| match two_lines {
        true => div().w_full().flex().justify_end().child(place).into_any_element(),
        false => place.into_any_element(),
    });
    let id = SharedString::from(format!("sort-{pid}"));
    let sorts: Vec<_> = choices.iter().map(|&choice| (choice, choice.label())).collect();
    let button =
        picked_button(format!("sort-button-{pid}").into(), Picks::Sort, sort_name(sort, choices), (level, two), cx);
    let sort = picking(button, sorts, sort, move |v: &mut V, choice, cx| v.sort_section(part, choice, cx), cx);
    let spread = spread.map(|spread| {
        let id = format!("layout-button-{pid}").into();
        let button = picked_button(id, Picks::Layout, spread.label(), (level, two), cx);
        let layouts = LAYOUTS.map(|choice| (choice, choice.label())).to_vec();
        let pick = move |v: &mut V, choice, cx: &mut Context<V>| v.spread_section(part, choice, cx);
        let id = SharedString::from(format!("layout-{pid}"));
        let button = picking(button, layouts, spread, pick, cx);
        div().id(id).flex_none().child(button).test_support()
    });
    let row = div()
        .id(SharedString::from(format!("{pid}-header")))
        .relative()
        .flex()
        .items_center()
        .gap(px(gap))
        .when(two_lines, |el| el.flex_wrap())
        .child(
            title
                .id(SharedString::from(format!("{pid}-title")))
                .when(v.active_area() == part, |el| {
                    el.text_color(theme::colors(cx).text_accent)
                        .debug_selector(move || format!("active-deck-area-{pid}"))
                })
                .test_support(),
        )
        .child(div().id(id).flex_none().child(sort).test_support())
        .children(spread);
    let Some(width) = lands else { return row.children(quick).test_support().into_any_element() };
    let suggest = suggest_button(level, cx).on_click(cx.listener(|v, _, _, cx| {
        v.acting();
        let result = v.suggest_lands(cx);
        done(v, result, cx);
    }));
    let icons = lands::land_icons(v, part, width, land_size(level), window, cx);
    row.child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(gap))
            .child(div().flex_none().child(icons))
            .child(div().id("suggest-lands").flex_none().child(suggest).test_support())
            .children(after_lands),
    )
    .children(quick)
    .test_support()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Sort, sort_name};

    #[test]
    fn a_section_arranged_by_hand_says_so() {
        let limited = [Sort::Cost, Sort::Color];
        assert_eq!(sort_name(Sort::Custom, &limited), "Custom order");
        assert_eq!(sort_name(Sort::Cost, &limited), "Mana value");
        let constructed = [Sort::Cost, Sort::Color, Sort::Custom];
        assert_eq!(constructed.map(|s| sort_name(s, &constructed)), ["Mana value", "Color", "Custom"]);
    }
}
