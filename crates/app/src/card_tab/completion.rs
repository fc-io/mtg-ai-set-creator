//! Bridge the editor's native completion menu to the set's card schema.

use crate::project::Project;
use gpui_kit::base::input::RopeExt;
use gpui_kit::component::input::{CompletionProvider, Rope};
use gpui_kit::{App, Entity, Task, Window};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    CompletionTriggerKind, Range, TextEdit,
};

pub(super) struct CardCompletions(pub Entity<Project>);

impl CompletionProvider for CardCompletions {
    fn is_completion_trigger(&self, _: usize, input: &str, _: &mut App) -> bool {
        // Refresh (or dismiss) on punctuation too, but don't pop up after a paste.
        input.chars().count() == 1 && !input.contains(['\n', '\r', '\t'])
    }

    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let manual = trigger.trigger_kind == CompletionTriggerKind::INVOKED;
        let set = &self.0.read(cx).set;
        let edits = card::completion::suggest(&text.to_string(), offset, set, manual);
        let items = edits
            .into_iter()
            .map(|edit| CompletionItem {
                kind: Some(if edit.field { CompletionItemKind::FIELD } else { CompletionItemKind::VALUE }),
                label: edit.label,
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: Range::new(
                        text.offset_to_position(edit.replace.start),
                        text.offset_to_position(edit.replace.end),
                    ),
                    new_text: edit.insert,
                })),
                ..Default::default()
            })
            .collect();
        Task::ready(Ok(CompletionResponse::Array(items)))
    }
}
