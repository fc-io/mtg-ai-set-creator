//! A deck's TOML, edited as text: the deck file as the preview writes it
//! (`docs/deck-format.md`), on the same [`DeckView`], so the preview and
//! the text stay in step. Each change that reads as a deck is the deck
//! from then on (saved as the preview saves, half a second later); one
//! that doesn't read is left in the box with why, and the deck stays as
//! it was. An edit in the preview, or the file changed elsewhere, puts
//! the deck's text in the box again.
use super::*;

/// What the TOML view asks of the view around it.
pub(crate) enum DeckTextEvent {
    /// Show the deck's preview in this tab.
    ShowPreview,
}

pub(crate) struct DeckText {
    deck: Entity<DeckView>,
    input: Option<Entity<TextareaState>>,
    /// The deck's text as this view last put it in the box or made the
    /// deck from: another text is someone else's change.
    ours: String,
    /// Why the text doesn't read as a deck.
    pub(crate) error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DeckTextEvent> for DeckText {}

impl DeckText {
    pub(crate) fn new(deck: Entity<DeckView>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.observe(&deck, |_, _, cx| cx.notify())];
        Self { deck, input: None, ours: String::new(), error: None, _subscriptions: subscriptions }
    }

    pub(crate) fn deck(&self) -> &Entity<DeckView> {
        &self.deck
    }

    /// The deck's text now.
    fn deck_text(&self, cx: &App) -> Option<String> {
        self.deck.read(cx).open.as_ref().map(|open| open.deck.to_toml())
    }

    /// The text typed: the deck from now on if it reads as one.
    pub(crate) fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        match DeckFile::parse(text) {
            Ok(deck) => {
                self.error = None;
                let result = self.deck.update(cx, |view, cx| {
                    view.edit(cx, |old, _| {
                        *old = deck;
                        Ok(())
                    })
                });
                if let Err(err) = result {
                    self.error = Some(format!("{err:#}"));
                }
                self.ours = self.deck_text(cx).unwrap_or_default();
            }
            Err(err) => self.error = Some(format!("This doesn't read as a deck: {err:#}")),
        }
        cx.notify();
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.is_some() {
            return;
        }
        // As tall as the text, the page scrolling: a deck file is short.
        let input = cx.new(|cx| TextareaState::new(window, cx).placeholder("The deck's TOML").auto_grow(16, 2000));
        self._subscriptions.push(cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let text = input.read(cx).value().to_string();
                this.typed(&text, cx);
            }
        }));
        self.input = Some(input);
    }

    /// Puts the deck's text in the box when it changed elsewhere.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(input), Some(text)) = (self.input.clone(), self.deck_text(cx)) else { return };
        if text != self.ours {
            self.ours = text.clone();
            self.error = None;
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }
}

impl Render for DeckText {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_input(window, cx);
        self.sync(window, cx);
        let c = theme::colors(cx);
        let (name, key) = {
            let view = self.deck.read(cx);
            (view.deck_name(), view.key().unwrap_or_default().to_owned())
        };
        let rel = card::play::deck_rel(&key);
        let header = row()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(c.border)
            .child(stack().gap_0().min_w_0().child(heading(name)).child(note(rel, cx)))
            .child(div().flex_1())
            .child(
                ui::small_button("show-preview", "Preview", cx)
                    .py_1()
                    .px_2()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DeckTextEvent::ShowPreview))),
            );
        let mut body = stack().p_4().gap_2();
        if let Some(error) = &self.error {
            body = body.child(div().text_color(c.error).child(error.clone()));
        }
        if let Some(input) = &self.input {
            body = body.child(crate::textarea_keys::textarea(input).font_family(theme::BUFFER_FONT_FAMILY));
        }
        let body = div().id("deck-text-scroll").flex_1().min_h_0().overflow_y_scroll().child(body);
        div()
            .id("deck-text")
            .flex()
            .flex_col()
            .size_full()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(c.text)
            .bg(c.editor_background)
            .child(header)
            .child(body)
    }
}
