//! The main deck's land icons: five mana icons, white to green, that add
//! basic lands: the format's or set's own card where it has one, else an
//! ordinary one. A double-click adds one to the main deck; a drag
//! ([`Drag`] from no section) adds one where it is dropped, in any
//! section; right-click has the menu ([`menu_items`]), which acts on the
//! main deck.
//!
//! The icons are `assets/mana/*.png` (how they were made: its README),
//! scaled here to the screen's own pixels, so they are crisp at any zoom.
use super::{At, Drag, Ghost, Grab, Sections, done};
use crate::theme;
use card::draft::deck::BASICS;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Around an icon's image: its padding and border, in points at 100%.
const PADDING: f32 = 1.;
/// Between the icons, in points at 100%.
pub(super) const GAP: f32 = 2.;

/// How wide the row of icons is, each `size` points at 100%.
pub(super) fn row_width(size: f32, zoom: f32) -> f32 {
    5. * row_height(size, zoom) + 4. * GAP * zoom
}

/// How high it is: an icon, as high as it is wide, with its button's edges.
pub(super) fn row_height(size: f32, zoom: f32) -> f32 {
    size * zoom + 2. * PADDING * zoom + 2.
}

/// The icons in WUBRG order, as [`BASICS`].
const ICONS: [&[u8]; 5] = [
    include_bytes!("../../assets/mana/white.png"),
    include_bytes!("../../assets/mana/blue.png"),
    include_bytes!("../../assets/mana/black.png"),
    include_bytes!("../../assets/mana/red.png"),
    include_bytes!("../../assets/mana/green.png"),
];

/// Each icon at each size drawn, in the screen's pixels.
#[derive(Default)]
struct Scaled(HashMap<(usize, u32), Arc<RenderImage>>);

impl Global for Scaled {}

/// Icon `index`, `size` pixels across.
fn icon(index: usize, size: u32, cx: &mut App) -> Arc<RenderImage> {
    let scaled = &mut cx.default_global::<Scaled>().0;
    let image = scaled.entry((index, size)).or_insert_with(|| {
        let icon = image::load_from_memory(ICONS[index]).expect("a bundled icon reads").to_rgba8();
        let mut icon = image::imageops::resize(&icon, size, size, image::imageops::FilterType::Lanczos3);
        // GPUI wants BGRA.
        for pixel in icon.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Arc::new(RenderImage::new(vec![image::Frame::new(icon)]))
    });
    image.clone()
}

/// "Islands"; Plains, and a name in another language, as they are.
fn plural(index: usize, name: &str) -> String {
    if name == BASICS[index] && !name.ends_with('s') { format!("{name}s") } else { name.to_owned() }
}

/// An icon's right-click menu, `count` of its land being in the main deck:
/// each item's label, how many lands more (or fewer) it makes, and
/// whether it can be chosen; `None` for a separator.
pub(crate) fn menu_items(index: usize, name: &str, count: usize) -> Vec<Option<(String, i32, bool)>> {
    let mut items: Vec<_> = [1, 5, 10, 20].into_iter().map(|n| Some((format!("Add {n}"), n, true))).collect();
    items.push(None);
    items.push(Some(("Remove One".to_owned(), -1, count > 0)));
    items.push(Some((format!("Remove All {}", plural(index, name)), -(count as i32), count > 0)));
    items
}

/// The row of icons, each `size` points at 100%, for `part`, the main deck,
/// whose cards are `width` wide.
pub(super) fn land_icons<V: Sections>(
    v: &V,
    part: V::Part,
    width: f32,
    size: f32,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Div {
    let c = theme::colors(cx);
    let z = crate::zoom::get(cx);
    let scale = window.scale_factor();
    let pixels = (size * z * scale).round().max(1.);
    let (names, counts) = v.added_basics();
    let mut row = div().flex().flex_none().items_center().gap(px(GAP * z));
    for (i, name) in names.into_iter().enumerate() {
        let this = cx.entity().downgrade();
        let tip = SharedString::from(format!(
            "{name}: {} added to the main deck\nDouble-click to add one, drag it to a section, or right-click for more",
            counts[i]
        ));
        let image = img(icon(i, pixels as u32, cx)).size(px(pixels / scale));
        let el = div()
            .id((SharedString::from("land-icon"), i))
            .flex_none()
            .p(px(PADDING * z))
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(|s| s.bg(c.ghost_element_hover).border_color(c.text_accent))
            .active(|s| s.bg(c.ghost_element_hover).border_color(c.text_accent).opacity(0.7))
            .child(image)
            .tooltip(super::tip(tip))
            .on_drag(
                Drag {
                    owner: v.owner().unwrap_or_default(),
                    from: None,
                    slot: v.land(i),
                    nth: 0,
                    with: Default::default(),
                    grab: Default::default(),
                },
                move |drag: &Drag<V::Slot, V::Part>, offset, _, cx| {
                    let card = this.upgrade().and_then(|v| v.read(cx).ghost_card(&drag.slot));
                    // Held by its middle top, where a name's line is.
                    let grab = Grab { offset, at: point(px(width / 2.), px(12. * z)), width };
                    drag.grab.set(grab);
                    cx.new(|_| Ghost::new::<V>(card.into_iter().collect(), 1, grab))
                },
            )
            // Every second click of a run, so quick double-clicks each add
            // a land.
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                if e.click_count().is_multiple_of(2) {
                    let result = v.add_basics(i, 1, cx);
                    done(v, result, cx);
                }
            }))
            .test_support();
        row = row.child(with_menu(el, i, cx));
    }
    // A land let go over the icons goes back: a click whose pointer slipped
    // adds nothing. A card goes where the section puts it.
    div().flex().flex_none().child(row.id("land-icons").on_drop(cx.listener(
        move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            if drag.from.is_some() {
                let result = v.drop_drag(drag, part, &At::Section, window, cx);
                done(v, result, cx);
            }
        },
    )))
}

/// `el` with icon `index`'s right-click menu, its items worked out when it
/// opens.
fn with_menu<V: Sections>(
    el: impl ContextMenuExt + IntoElement + 'static,
    index: usize,
    cx: &mut Context<V>,
) -> AnyElement {
    let this = cx.entity().downgrade();
    el.context_menu(move |mut menu, _, cx| {
        let Some(view) = this.upgrade() else { return menu };
        let (names, counts) = view.read(cx).added_basics();
        for item in menu_items(index, &names[index], counts[index]) {
            menu = menu.item(match item {
                None => PopupMenuItem::separator(),
                Some((label, delta, enabled)) => {
                    let view = view.downgrade();
                    PopupMenuItem::new(label).disabled(!enabled).on_click(move |_, _, cx| {
                        view.update(cx, |v, cx| {
                            let result = v.add_basics(index, delta, cx);
                            done(v, result, cx);
                        })
                        .ok();
                    })
                }
            });
        }
        menu
    })
    .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
    use super::{ICONS, menu_items, plural};

    #[test]
    fn the_menu_adds_by_the_handful_and_removes_only_what_is_there() {
        let labels = |items: Vec<Option<(String, i32, bool)>>| {
            items
                .into_iter()
                .map(|item| item.map(|(label, delta, on)| format!("{label} {delta} {on}")))
                .collect::<Vec<_>>()
        };
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            labels(menu_items(1, "Island", 7)),
            [
                some("Add 1 1 true"),
                some("Add 5 5 true"),
                some("Add 10 10 true"),
                some("Add 20 20 true"),
                None,
                some("Remove One -1 true"),
                some("Remove All Islands -7 true")
            ]
        );
        let none = labels(menu_items(0, "Plains", 0));
        assert_eq!(none[5..], [some("Remove One -1 false"), some("Remove All Plains 0 false")]);
        assert_eq!(plural(3, "Berg"), "Berg");
    }

    #[test]
    fn the_icons_are_round_with_clear_corners() {
        for icon in ICONS {
            let icon = image::load_from_memory(icon).unwrap().to_rgba8();
            let (w, h) = icon.dimensions();
            assert_eq!((w, h), (128, 128));
            assert!(
                [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().all(|&(x, y)| icon.get_pixel(x, y)[3] == 0)
            );
            assert_eq!(icon.get_pixel(w / 2, h / 2)[3], 255);
        }
    }
}
