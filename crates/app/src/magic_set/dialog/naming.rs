//! The name of a new deck collection, in the picker of its sets: offered
//! after the sets chosen, as the library would name it ("SWE + NOR", with a
//! number when another collection has it), until one is typed over it.

use card::play::{Collections, auto_name};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;

use super::MagicSets;
use crate::theme;

pub(super) struct Naming {
    field: Entity<InputState>,
    /// What was last offered: a field that holds something else was typed in.
    offered: String,
    /// The collections there are, whose names are taken.
    others: Collections,
}

impl MagicSets {
    /// Asks the name of the new collection too, none of `others`'.
    pub fn ask_name(&mut self, others: Collections, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Named after its sets"));
        self._subscriptions.push(cx.subscribe(&field, |this, _, event: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.finish(cx);
            }
        }));
        self.name = Some(Naming { field, offered: String::new(), others });
    }

    /// The name as it is in the field; `None` when it isn't asked or empty,
    /// which names the collection after its sets.
    pub(super) fn typed_name(&self, cx: &App) -> Option<String> {
        let name = self.name.as_ref()?.field.read(cx).value().trim().to_owned();
        (!name.is_empty()).then_some(name)
    }

    /// Offers the name after the sets chosen now, when they have changed and
    /// none was typed.
    pub(super) fn offer_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choose) = &self.choose else { return };
        let magic = self.picked.iter().map(|code| self.local_code(code, cx));
        let codes: Vec<String> = choose.chosen.iter().cloned().chain(magic).collect();
        let Some(naming) = &mut self.name else { return };
        let offer = match self.official.as_ref().and_then(|applied| applied.preset()) {
            Some(preset) => naming.others.free_name(&preset.name, None),
            None if codes.is_empty() => String::new(),
            None => naming.others.free_name(&auto_name(&codes), None),
        };
        if offer == naming.offered {
            return;
        }
        let now = naming.field.read(cx).value().trim().to_owned();
        if now.is_empty() || now == naming.offered {
            naming.field.update(cx, |field, cx| field.set_value(offer.clone(), window, cx));
        }
        naming.offered = offer;
    }

    /// The field, on the title's row: the list below needs the height in a
    /// low window.
    pub(super) fn render_name(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let field = Input::new(&self.name.as_ref()?.field).small();
        let label = div().flex_none().text_color(theme::colors(cx).text_muted).child("Name");
        let field = div().w(px(300.)).debug_selector(|| "collection-name".into()).child(field);
        Some(div().flex().flex_row().items_center().gap_2().child(label).child(field))
    }

    /// The name in the field.
    #[cfg(test)]
    pub fn name_shown(&self, cx: &App) -> String {
        self.name.as_ref().map(|naming| naming.field.read(cx).value().to_string()).unwrap_or_default()
    }
}
