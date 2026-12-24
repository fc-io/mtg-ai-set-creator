//! The chat's messages as a GPUI `list`: only those in view (and a little
//! around) are laid out and painted each frame, so a long chat doesn't
//! slow every redraw of the window (the cursor blinking, typing in a card
//! tab). With 144 messages, a frame took 19 ms with all of them drawn,
//! 12 ms (as with no chat) with those in view.
//! The list has an item per message and one for the answer being written
//! ([`AgentPanel::render_pending`]); it's kept as long as the chat at its
//! end each frame, and made again when another chat is shown
//! ([`AgentPanel::reset_messages_list`]).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::AgentPanel;

/// How far past the view items are drawn, so a short scroll shows them at
/// once.
const OVERDRAW: Pixels = px(400.);

/// Every message is measured once (when the chat is shown, and again when
/// the panel's width changes), so the wheel scrolls by real heights; after
/// that only those in view are laid out.
pub(super) fn new_state() -> ListState {
    ListState::new(0, ListAlignment::Top, OVERDRAW).measure_all()
}

impl AgentPanel {
    /// The list's items: every message, and the answer being written.
    fn list_len(&self) -> usize {
        self.chat.messages.len() + self.chat.run.is_some() as usize
    }

    /// Another chat is shown: every item is measured again.
    pub(super) fn reset_messages_list(&self) {
        self.messages_list.reset(self.list_len());
    }

    /// Items added or dropped at the chat's end.
    fn sync_messages_list(&self) {
        let list = &self.messages_list;
        let (len, old) = (self.list_len(), list.item_count());
        if len > old {
            list.splice(old..old, len - old);
        } else if len < old {
            list.splice(len..old, 0);
        }
    }

    pub(super) fn render_messages_list(&self, cx: &mut Context<Self>) -> List {
        self.sync_messages_list();
        list(self.messages_list.clone(), cx.processor(|this, ix, _, cx| this.render_list_item(ix, cx))).size_full()
    }

    /// Item `ix`, with the space the messages have around them.
    fn render_list_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let this = &*self;
        let item = match this.chat.messages.get(ix) {
            Some(message) => {
                let reconnect = super::reconnect::target(&this.chat.messages) == Some(ix);
                this.render_message(ix, message, reconnect, cx)
            }
            None => match &this.chat.run {
                Some(run) => this.render_pending(run, cx).into_any_element(),
                None => div().into_any_element(),
            },
        };
        let last = ix + 1 == this.list_len();
        div().w_full().px_3().pt_3().when(last, |el| el.pb_3()).child(item).into_any_element()
    }
}
