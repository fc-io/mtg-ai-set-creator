//! Images coming in draw only the views waiting for them: not every
//! window, and not once per image.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use gpui_kit::ParentElement as _;
use gpui_kit::{Context, IntoElement, Render, Styled as _, TestAppContext, Window, div, px};

use super::{CardImages, FULL_BUDGET, State, queue, store};

/// A grid of cards, counting its draws.
struct Grid {
    cards: Vec<Arc<Card>>,
    set: Arc<SetMeta>,
    root: PathBuf,
    draws: Rc<Cell<usize>>,
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws.set(self.draws.get() + 1);
        let mut row = div().flex().flex_wrap();
        for (ix, card) in self.cards.iter().enumerate() {
            row = row.child(super::view(card, &self.set, &self.root, px(60.), format!("grid:{ix}"), window, cx));
        }
        row.size_full()
    }
}

/// A view with no cards, counting its draws.
struct Other(Rc<Cell<usize>>);

impl Render for Other {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div().size_full()
    }
}

#[gpui_kit::test]
fn images_coming_in_draw_only_the_views_waiting_for_them(cx: &mut TestAppContext) {
    const CARDS: usize = 8;
    // The cards are drawn on the render queue's own threads.
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let set = Arc::new(card::project::load_set(dir.path()).unwrap());
    let cards: Vec<Arc<Card>> = (0..CARDS)
        .map(|n| {
            let text = format!("name = \"Card {n}\"\ntype_line = \"Instant\"\nrules_text = \"Draw {n} cards.\"\n");
            Arc::new(Card::from_toml(&text).unwrap())
        })
        .collect();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        let state = State {
            full: Some(store::FullImages::new(FULL_BUDGET)),
            queue: Some(queue::Queue::start(2)),
            ..Default::default()
        };
        cx.set_global(CardImages(RefCell::new(state)));
    });
    let (grid_draws, other_draws) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let grid = Grid { cards, set, root: dir.path().to_path_buf(), draws: grid_draws.clone() };
    cx.add_window(|_, _| grid);
    let other = other_draws.clone();
    cx.add_window(|_, _| Other(other));
    cx.run_until_parked();
    let (grid_start, other_start) = (grid_draws.get(), other_draws.get());
    let started = Instant::now();
    loop {
        cx.run_until_parked();
        let shown = cx.update(|cx| cx.global::<CardImages>().0.borrow().sized.len());
        if shown >= CARDS {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "{shown} of {CARDS} images came");
        std::thread::sleep(Duration::from_millis(10));
    }
    cx.run_until_parked();
    let redraws = cx.update(|cx| cx.global::<CardImages>().0.borrow().redraws);
    let (grid, other) = (grid_draws.get() - grid_start, other_draws.get() - other_start);
    println!("{CARDS} images came: the grid drawn {grid} times, the other window {other}; {redraws} redraws asked for");
    assert_eq!(other, 0, "the window without cards isn't drawn");
    assert!((1..=CARDS + 1).contains(&grid), "the grid: {grid}");
    cx.update(|cx| {
        if let Some(queue) = &cx.global::<CardImages>().0.borrow().queue {
            queue.shut_down();
        }
    });
}
