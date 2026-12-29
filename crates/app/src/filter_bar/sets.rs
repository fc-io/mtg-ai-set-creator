//! Set ▾: the bar's dropdown of the sets a deck collection's cards are of,
//! any number of them ticked at once ("All sets" unticks them). A kit
//! `Combobox`, so it scrolls, takes the arrow keys, Enter and Escape, and
//! has a box to type in when the list is long. It changes the shared
//! [`FilterState`] and follows it: the Filters tab's Set section, Clear all.

use card::filter::CardFilter;
use card::play::SetChoice;
use gpui_kit::component::combobox::{Combobox, ComboboxEvent, ComboboxState};
use gpui_kit::component::searchable_list::{
    SearchableListChange, SearchableListDelegate, SearchableListItem, SearchableVec,
};
use gpui_kit::component::{IndexPath, Sizable as _};
use gpui_kit::*;

use crate::filters::FilterState;
use crate::zoom::pt;
use crate::{dropdown, theme};

/// The value of the "All sets" row.
const ALL: &str = "";
/// More sets than this and there is a box to type in.
const SEARCH_FROM: usize = 8;

/// Set ▾'s label: "Set: All", "Set: DMU", "Set: DMU, BRO", "Set: 3 selected".
pub(super) fn set_label(filter: &CardFilter) -> String {
    match filter.sets.len() {
        0 => "Set: All".into(),
        1 | 2 => format!("Set: {}", filter.sets.join(", ")),
        more => format!("Set: {more} selected"),
    }
}

#[derive(Clone)]
struct Row {
    /// Its set's code, or [`ALL`].
    code: String,
    label: SharedString,
}

impl SearchableListItem for Row {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &String {
        &self.code
    }
}

/// The rows, those that match what is typed; "All sets" is ticked exactly
/// while no set is.
struct Rows {
    /// The dropdown's debug selector; a row's is `{selector}-{code}`.
    selector: SharedString,
    rows: SearchableVec<Row>,
}

impl Rows {
    fn new(selector: SharedString, offered: &[SetChoice]) -> Rows {
        let all = Row { code: ALL.into(), label: "All sets".into() };
        let sets = offered.iter().map(|set| Row { code: set.code.clone(), label: set.label().into() });
        Rows { selector, rows: SearchableVec::new(std::iter::once(all).chain(sets).collect::<Vec<_>>()) }
    }
}

impl SearchableListDelegate for Rows {
    type Item = Row;

    fn items_count(&self, section: usize) -> usize {
        self.rows.items_count(section)
    }

    fn item(&self, ix: IndexPath) -> Option<&Row> {
        self.rows.item(ix)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        Row: SearchableListItem<Value = V>,
        V: PartialEq,
    {
        self.rows.position(value)
    }

    fn perform_search(&mut self, query: &str, window: &mut Window, cx: &mut App) -> Task<()> {
        self.rows.perform_search(query, window, cx)
    }

    fn render_item(&self, _: IndexPath, item: &Row, checked: bool, _: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let selector = format!("{}-{}", self.selector, if item.code == ALL { "all" } else { &item.code });
        Some(dropdown::row(item.label.clone(), checked, move || selector.clone(), cx).into_any_element())
    }

    fn is_item_checked(&self, _: IndexPath, item: &Row, chosen: &[(IndexPath, Row)], _: &App) -> bool {
        match item.code == ALL {
            true => chosen.is_empty(),
            false => chosen.iter().any(|(_, row)| row.code == item.code),
        }
    }

    fn on_will_change(&mut self, chosen: &mut Vec<(IndexPath, Row)>, changes: &[SearchableListChange]) {
        for change in changes {
            let (SearchableListChange::Select { index } | SearchableListChange::Deselect { index }) = change;
            let Some(row) = self.item(*index).cloned() else { continue };
            if row.code == ALL {
                chosen.clear();
            } else if let Some(at) = chosen.iter().position(|(_, one)| one.code == row.code) {
                chosen.remove(at);
            } else {
                chosen.push((*index, row));
            }
        }
    }
}

/// The dropdown's state, kept while it is drawn.
struct Picker {
    selector: SharedString,
    list: Entity<ComboboxState<Rows>>,
    filters: Entity<FilterState>,
    /// The sets `list` was made with.
    offered: Vec<SetChoice>,
    _picks: Subscription,
    _follows: Subscription,
}

impl Picker {
    fn new(selector: SharedString, filters: Entity<FilterState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let offered = filters.read(cx).sets().to_vec();
        let (list, picks) = Self::list(&selector, &offered, window, cx);
        let follows = cx.observe_in(&filters, window, |this, _, window, cx| this.follow(window, cx));
        let mut this = Self { selector, list, filters, offered, _picks: picks, _follows: follows };
        this.follow(window, cx);
        this
    }

    /// A list of `offered`, whose picks change the filter.
    fn list(
        selector: &SharedString,
        offered: &[SetChoice],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<ComboboxState<Rows>>, Subscription) {
        let rows = Rows::new(selector.clone(), offered);
        let long = offered.len() > SEARCH_FROM;
        let list = cx.new(|cx| ComboboxState::new(rows, Vec::new(), window, cx).multiple(true).searchable(long));
        let picks = cx.subscribe_in(&list, window, |this, list, event: &ComboboxEvent<Rows>, window, cx| {
            match event {
                ComboboxEvent::Change(codes) => {
                    this.filters.update(cx, |state, cx| state.change(|f| f.sets.clone_from(codes), cx));
                    // A click took the keys from the box to type in.
                    list.focus_handle(cx).focus(window, cx);
                }
                // Closed: it opens on every set the next time.
                ComboboxEvent::Confirm(_) => list.update(cx, |list, cx| list.set_query("", window, cx)),
            }
        });
        (list, picks)
    }

    /// Takes in the sets offered and chosen, when they aren't what the list
    /// has (a pick in the list itself leaves what was typed there).
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.filters.read(cx);
        let (offered, chosen) = (state.sets().to_vec(), state.filter().sets.clone());
        if self.offered != offered {
            (self.list, self._picks) = Self::list(&self.selector, &offered, window, cx);
            self.offered = offered;
        }
        if self.list.read(cx).selected_values() != chosen {
            self.list.update(cx, |list, cx| list.set_selected_values(&chosen, window, cx));
        }
        cx.notify();
    }
}

/// Set ▾ on `filters`; its debug selector is `{id}-set`, its rows'
/// `{id}-set-{code}` and `{id}-set-all`.
#[derive(IntoElement)]
pub(super) struct SetSelect {
    pub id: &'static str,
    pub filters: Entity<FilterState>,
}

impl RenderOnce for SetSelect {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let selector = SharedString::from(format!("{}-set", self.id));
        let label = set_label(self.filters.read(cx).filter());
        let picker = window.use_keyed_state(selector.clone(), cx, |window, cx| {
            Picker::new(selector.clone(), self.filters.clone(), window, cx)
        });
        let list = picker.read(cx).list.clone();
        let colors = theme::colors(cx);
        div().flex_none().debug_selector(move || selector.to_string()).child(
            Combobox::new(&list)
                .xsmall()
                .menu_width(crate::zoom::scaled(px(280.), cx))
                .search_placeholder("Search sets")
                .empty(move |_, _| div().px_2().py_1().text_color(colors.text_placeholder).child("No set matches"))
                .render_trigger(move |_, _, _| {
                    div().flex().flex_row().items_center().gap_1().child(label.clone()).child(
                        svg()
                            .path(gpui_kit::assets::IconName::ChevronDown.path())
                            .size(pt(10.))
                            .text_color(colors.icon_muted),
                    )
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{CardFilter, set_label};

    #[test]
    fn the_label_names_up_to_two_sets() {
        let of = |sets: &[&str]| {
            set_label(&CardFilter { sets: sets.iter().map(|s| s.to_string()).collect(), ..Default::default() })
        };
        assert_eq!(of(&[]), "Set: All");
        assert_eq!(of(&["DMU"]), "Set: DMU");
        assert_eq!(of(&["DMU", "BRO"]), "Set: DMU, BRO");
        assert_eq!(of(&["DMU", "BRO", "ONE"]), "Set: 3 selected");
    }
}
