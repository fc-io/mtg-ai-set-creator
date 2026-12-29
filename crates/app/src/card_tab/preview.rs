//! Card preview, sides and rotation.
use super::*;

impl CardTab {
    /// How many ways the preview shows the card ([`Card::views`]): 2 for
    /// a double-faced card, and for a flip card (the second upside down).
    pub(super) fn sides(&self) -> usize {
        self.preview_card.as_ref().map_or(1, Card::views)
    }

    /// Shows the other side of a double-faced card in the preview, or when
    /// both fit goes round both, the front and the back ([`sides::flip_step`])
    /// (switching to the preview if the TOML is showing).
    pub fn flip(&mut self, cx: &mut Context<Self>) {
        if !self.is_card() || self.sides() < 2 {
            return;
        }
        let fit = self.view == CardView::Preview && self.both_fit(cx);
        (self.sides_state.both, self.side) = sides::flip_step(fit, self.sides_state.both, self.side, self.sides());
        self.view = self.comparison_choice(CardView::Preview, cx);
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// Whether the card has a back side to show: a double-faced card (not
    /// a flip card, whose other half is the card upside down).
    pub fn has_back(&self) -> bool {
        self.is_card() && self.preview_card.as_ref().is_some_and(|card| card.sides() > 1)
    }

    /// What the Card menu enables for this card, as the sidebar does.
    pub fn menu_facts(&self, cx: &App) -> crate::commands::CardFacts {
        let mut facts =
            crate::commands::CardFacts::of(self.card.as_ref(), self.sidebar_face(), self.has_back(), self.shows_back());
        facts.both_fit = self.view == CardView::Preview && self.both_fit(cx);
        facts.shows_both = facts.both_fit && self.sides_state.both;
        facts
    }

    /// Whether the preview shows the back side.
    pub fn shows_back(&self) -> bool {
        self.has_back() && self.side % self.sides() == 1
    }

    /// Whether the card is a flip card (Kamigawa's two halves).
    pub fn is_flip_layout(&self) -> bool {
        self.preview_card.as_ref().is_some_and(|card| card.card_layout() == card::CardLayout::Flip)
    }

    /// Turns the preview a quarter, clockwise or not (switching to the
    /// preview if the TOML is showing).
    pub fn rotate(&mut self, clockwise: bool, cx: &mut Context<Self>) {
        if !self.is_card() {
            return;
        }
        self.turns = if clockwise { rotation::clockwise(self.turns) } else { rotation::counterclockwise(self.turns) };
        self.view = self.comparison_choice(CardView::Preview, cx);
        cx.notify();
    }

    /// The faces the sidebar switches between: those with art of their own
    /// ([`Card::face_wants_art`]); just the front for most cards.
    pub fn art_faces(&self) -> Vec<usize> {
        let Some(card) = &self.card else { return vec![0] };
        (0..card.face_count()).filter(|&ix| card.face_wants_art(ix)).collect()
    }

    /// The face the sidebar's art versions, "Generate art" and card parts
    /// work on: the side the preview shows of a double-faced card, else
    /// the face picked in the sidebar.
    pub fn sidebar_face(&self) -> usize {
        let faces = self.art_faces();
        let face = match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side % card.sides().max(1),
            _ => self.art_face,
        };
        if faces.contains(&face) { face } else { 0 }
    }

    /// Picks the face the sidebar works on; a double-faced card's preview
    /// turns to it.
    pub fn set_sidebar_face(&mut self, face: usize, cx: &mut Context<Self>) {
        match &self.card {
            Some(card) if card.card_layout().double_faced() => self.side = face,
            _ => self.art_face = face,
        }
        self.confirm_delete = None;
        self.refresh_art_versions(cx);
        cx.notify();
    }

    /// The sidebar's face as a card of its own ([`Card::face`]).
    pub fn sidebar_card(&self) -> Option<Card> {
        self.card.as_ref()?.face(self.sidebar_face())
    }

    /// The set the preview draws with: the project's, in English when the
    /// tab's EN toggle is on.
    pub(crate) fn preview_set(&self, cx: &App) -> card::SetMeta {
        let set = &self.project.read(cx).set;
        if self.english && !set.locale.is_english() { set.in_english() } else { set.clone() }
    }

    /// Whether the set is in another language than English, so the
    /// preview can be switched to English.
    pub(crate) fn translated_set(&self, cx: &App) -> bool {
        !self.project.read(cx).set.locale.is_english()
    }

    /// Draws the preview in English, or in the set's language again.
    pub(crate) fn toggle_english(&mut self, cx: &mut Context<Self>) {
        self.english = !self.english;
        cx.notify();
    }

    pub(super) fn render_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let width = self.preview_width(cx);
        let (set, root) = (self.preview_set(cx), self.project.read(cx).root.clone());
        let both = self.both_layout(cx);
        let body = match (&self.preview_card, both) {
            (Some(card), Some(both)) => self.render_both(card, both, window, cx),
            (Some(card), None) => {
                let slot = format!("preview:{}", self.path.display());
                let side = self.side % card.views();
                let slot = format!("{slot}:{side}");
                if self.turns == 0 {
                    let image = crate::card_image::view_side(card, &set, &root, width, side, slot, window, cx);
                    overlay::wrap(image, card, side, &self.path, &root, width, window, cx)
                } else {
                    // The layout overlay is drawn upright only.
                    let turns = self.turns;
                    crate::card_image::view_side_turned(card, &set, &root, width, side, turns, slot, window, cx)
                }
            }
            (None, _) => div()
                .text_color(colors.text_muted)
                .child(format!(
                    "This card's TOML doesn't parse yet; switch to TOML ({}) to fix it.",
                    crate::keys::label("secondary-e")
                ))
                .into_any_element(),
        };
        self.center_image(body, cx)
    }

    pub(super) fn center_image(&self, body: AnyElement, cx: &App) -> AnyElement {
        let colors = theme::colors(cx);
        // The card at its size, centered in a box that is the pane's size or,
        // when the card is larger, the card's, so it scrolls rather than
        // being pushed off the top and left.
        div()
            .id("card-preview")
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .overflow_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex_none()
                    .min_w_full()
                    .min_h_full()
                    .p_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().flex_none().child(body)),
            )
            .into_any_element()
    }
}
