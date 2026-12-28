//! A section's top row, always one line where it can be: the title and
//! count, the Sort dropdown and, on the main deck, the land icons
//! ([`super::lands`]) and Suggest Lands; at its end, in a constructed deck,
//! the search field that adds cards ([`Quick`]). The deck's pane gets narrow (both
//! side panels open, a split), so the row is measured and gives way one
//! [`Level`] at a time; only a pane too narrow for the last gets a second
//! line. The field typed in is wide enough to read, over the buttons before
//! it if there is no room after it.
use super::{Sections, done, lands};
use crate::{dropdown, theme, zoom::pt};
use card::deck_columns::Sort;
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
    /// "Sort: Mana value ▾" is "Mana value ▾".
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
    /// The dropdown is an icon, and all is as close as it can be.
    SortIcon,
    /// The land icons and Suggest Lands have a line of their own.
    TwoLines,
}

/// The icons a narrow row's Sort and Suggest Lands are drawn as (the app
/// ships them: `crate::icons`).
pub(super) const SORT_ICON: IconName = IconName::ArrowDownWideNarrow;
pub(super) const SUGGEST_ICON: IconName = IconName::Lightbulb;

const LEVELS: [Level; 9] = [
    Level::Full,
    Level::NoSortWord,
    Level::SmallField,
    Level::SuggestIcon,
    Level::SmallLands,
    Level::FieldIcon,
    Level::ShortTitle,
    Level::Tight,
    Level::SortIcon,
];

/// The search field's height, and its width when typed in, in points at
/// 100%.
const FIELD_HEIGHT: f32 = 22.;
const FIELD_TYPED: f32 = 200.;

/// The search field's width at `level`, in points at 100%.
fn field_width(level: Level) -> f32 {
    match level {
        Level::Full | Level::NoSortWord => 160.,
        _ if level < Level::FieldIcon => 104.,
        _ => 20.,
    }
}

/// How the dropdown names a section's sort: one arranged by hand where
/// that is a state, not a choice (Limited), says so.
fn sort_name(sort: Sort, choices: &[Sort]) -> &'static str {
    if sort == Sort::Custom && !choices.contains(&sort) { "Custom order" } else { sort.label() }
}

/// The dropdown's button, `name` being its section's sort.
fn sort_button(id: SharedString, name: &'static str, level: Level, cx: &App) -> Button {
    let button = Button::new(id.clone()).outline().xsmall().dropdown_caret(true);
    let tip = format!("Sort: {name}");
    match level {
        Level::Full => button.label(tip),
        _ if level < Level::SortIcon => button.label(name).tooltip(tip),
        _ => button.child(symbol(&id, SORT_ICON, cx)).tooltip(tip),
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
    let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    f32::from(element.into_any_element().layout_as_root(room, window, cx).width.ceil())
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
    }
}

/// Between the row's parts at `level`, in points at 100%.
fn gap_of(level: Level) -> f32 {
    match level {
        _ if level < Level::Tight => 8.,
        Level::Tight | Level::TwoLines => 5.,
        _ => 3.,
    }
}

impl<P> Header<'_, P> {
    fn title(&self, level: Level, size: f32) -> Div {
        let text = if level < Level::ShortTitle { &self.title } else { &self.short_title };
        title(text.clone(), size)
    }
}

/// The first level whose row fits, and the room left after it.
fn fit<V: Sections>(header: &Header<V::Part>, window: &mut Window, cx: &mut App) -> (Level, f32) {
    let zoom = crate::zoom::get(cx);
    // By the longest name the dropdown can show, so that sorting never
    // changes the rest of the row.
    let mut names: Vec<_> = header.choices.iter().map(|&sort| sort_name(sort, header.choices)).collect();
    names.push(sort_name(Sort::Custom, header.choices));
    for level in LEVELS {
        let sort = names.iter().map(|name| width_of(sort_button("measure".into(), name, level, cx), window, cx));
        let gap = gap_of(level) * zoom;
        let mut row = sort.fold(0., f32::max) + gap;
        row += width_of(header.title(level, V::LOOK.title_size), window, cx);
        if header.lands.is_some() {
            row += gap + lands::row_width(land_size(level), zoom) + gap;
            row += width_of(suggest_button(level, cx), window, cx);
        }
        if header.quick.is_some() {
            row += gap + field_width(level) * zoom;
        }
        if row <= header.room {
            return (level, header.room - row);
        }
    }
    // What is on the second line.
    let (level, mut row) = (Level::TwoLines, 0.);
    let gap = gap_of(level) * zoom;
    if header.lands.is_some() {
        row += lands::row_width(land_size(level), zoom) + gap + width_of(suggest_button(level, cx), window, cx);
    }
    if header.quick.is_some() {
        row += gap + field_width(level) * zoom;
    }
    (level, (header.room - row).max(0.))
}

/// The search field in its place in the row, which has `after` it left; or,
/// typed in, as wide as reads well: over that room, or in the place of the
/// land icons and Suggest Lands, `before` it, whole; whether it is there.
fn quick_add(
    quick: Quick,
    id: &'static str,
    level: Level,
    (before, after): (f32, f32),
    room: f32,
    cx: &App,
) -> (Stateful<Div>, bool) {
    let zoom = crate::zoom::get(cx);
    let slot = field_width(level) * zoom;
    let place = div()
        .id(SharedString::from(format!("quick-place-{id}")))
        .relative()
        .flex_none()
        .w(px(slot))
        .h(px(FIELD_HEIGHT * zoom));
    let Quick { focused, input, field } = quick;
    if focused {
        let need = (FIELD_TYPED * zoom).max(slot).min(room);
        let covers = need > slot + after && before > 0.;
        let (wide, past) = if covers {
            let past = (need - slot - before).clamp(0., after);
            (slot + before + past, past)
        } else {
            (need, (need - slot).clamp(0., after))
        };
        let over = div().absolute().top_0().h_full().w(px(wide)).right(px(-past)).occlude().child(field);
        let over = over.when(covers, |el| el.debug_selector(|| "quick-covers".into()));
        return (place.child(over), covers);
    }
    if level < Level::FieldIcon {
        return (place.child(field), false);
    }
    let name = SharedString::from(format!("quick-icon-{id}"));
    let tip = format!("Quick Add ({})", crate::keys::label("secondary-f"));
    let button = Button::new(name.clone()).outline().xsmall().child(symbol(&name, IconName::Search, cx)).tooltip(tip);
    let press = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        input.update(cx, |input, cx| input.focus(window, cx));
    };
    (place.child(button.on_click(press)), false)
}

/// A section's top row.
pub(crate) fn header<V: Sections>(
    v: &V,
    header: Header<V::Part>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let (level, after) = fit::<V>(&header, window, cx);
    let gap = gap_of(level) * crate::zoom::get(cx);
    let title = header.title(level, V::LOOK.title_size);
    let Header { part, sort, choices, lands, quick, room, .. } = header;
    let pid = V::part_id(part);
    let before = match lands {
        Some(_) => {
            let icons = lands::row_width(land_size(level), crate::zoom::get(cx));
            icons + gap + width_of(suggest_button(level, cx), window, cx) + gap
        }
        None => 0.,
    };
    let quick = quick.map(|quick| quick_add(quick, pid, level, (before, after), room, cx));
    let covered = quick.as_ref().is_some_and(|(_, covers)| *covers);
    let quick = quick.map(|(field, _)| field.test_support());
    let id = SharedString::from(format!("sort-{pid}"));
    let this = cx.entity().downgrade();
    let offered = choices.to_vec();
    let dropdown = sort_button(format!("sort-button-{pid}").into(), sort_name(sort, choices), level, cx).dropdown_menu(
        move |mut menu, _, _| {
            for &choice in &offered {
                let this = this.clone();
                menu = menu.item(dropdown::choice(choice.label(), choice == sort).on_click(move |_, _, cx| {
                    this.update(cx, |v, cx| {
                        v.acting();
                        let result = v.sort_section(part, choice, cx);
                        done(v, result, cx);
                    })
                    .ok();
                }));
            }
            menu
        },
    );
    let row = div()
        .id(SharedString::from(format!("{pid}-header")))
        .flex()
        .items_center()
        .gap(px(gap))
        .when(level == Level::TwoLines, |el| el.flex_wrap())
        .child(title.id(SharedString::from(format!("{pid}-title"))).test_support())
        .child(div().id(id).flex_none().child(dropdown).test_support());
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
            // Higher than the field over them: not drawn, their room kept.
            .child(div().flex_none().when(covered, |el| el.invisible()).child(icons))
            .child(
                div().id("suggest-lands").flex_none().when(covered, |el| el.invisible()).child(suggest).test_support(),
            )
            .children(quick),
    )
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
        let constructed = [Sort::Cost, Sort::Color, Sort::Custom, Sort::Free];
        assert_eq!(constructed.map(|s| sort_name(s, &constructed)), ["Mana value", "Color", "Columns", "Free"]);
    }
}
