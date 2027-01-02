//! The answers' card links ([`crate::agent::card_links`]): each agent
//! message's Markdown made once and kept until its text or the set's
//! names change, so a long chat draws without matching every message
//! again each frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

use super::AgentPanel;
use crate::agent::card_links::{self, LinkNames};
use crate::agent::mana_text;

/// Each message's linked Markdown, by its index, with the text it was
/// made from; for one set of names.
#[derive(Default)]
pub(super) struct Cache {
    names: Option<Arc<LinkNames>>,
    messages: HashMap<usize, (SharedString, String)>,
    /// The answer streaming in, with the names it was linked with.
    pending: (Option<Arc<LinkNames>>, card_links::Streaming),
}

impl AgentPanel {
    /// The set's names as of its last read, if a set is open.
    fn link_names(&self, cx: &App) -> Option<Arc<LinkNames>> {
        self.workspace.upgrade().map(|workspace| workspace.read(cx).link_names())
    }

    /// Agent message `ix`'s `text` as Markdown with its cards linked.
    pub(super) fn linked_markdown(&self, ix: usize, text: &SharedString, cx: &App) -> String {
        let names = self.link_names(cx).unwrap_or_default();
        let mut cache = self.links.borrow_mut();
        if !cache.names.as_ref().is_some_and(|known| Arc::ptr_eq(known, &names)) {
            cache.messages.clear();
            cache.names = Some(names.clone());
        }
        if let Some((known, markdown)) = cache.messages.get(&ix)
            && known == text
        {
            return markdown.clone();
        }
        let markdown = mana_text::to_markdown(&card_links::linkify(text, &names), false);
        cache.messages.insert(ix, (text.clone(), markdown.clone()));
        markdown
    }

    /// The answer streaming in, linked: as [`Self::linked_markdown`], its
    /// whole lines made once ([`card_links::Streaming`]).
    pub(super) fn linked_pending(&self, text: &str, cx: &App) -> String {
        let names = self.link_names(cx).unwrap_or_default();
        let (known, streaming) = &mut self.links.borrow_mut().pending;
        if !known.as_ref().is_some_and(|known| Arc::ptr_eq(known, &names)) {
            *known = Some(names.clone());
            *streaming = card_links::Streaming::default();
        }
        streaming.markdown(text, &names)
    }
}

/// Kept in the panel ([`AgentPanel::linked_markdown`]).
pub(super) type Links = RefCell<Cache>;
