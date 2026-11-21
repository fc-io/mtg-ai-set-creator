//! Goal edits from the set overview: written into `set.toml`, changing
//! only the `[targets]` lines they name (`card::targets_edit`).

use card::project as files;
use card::targets::Resolved;
use card::targets_edit::{self, GoalEdit};
use gpui_kit::*;

use super::{TabItem, Workspace};

impl Workspace {
    pub(super) fn edit_goals(
        &mut self,
        edit: &GoalEdit,
        resolved: &Resolved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_all(cx);
        let path = self.root(cx).join(files::SET_FILE);
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let text = match targets_edit::apply(&old, edit, resolved) {
            Ok(text) => text,
            Err(err) => {
                self.notice = Some(format!("Couldn't change the goals: {err}").into());
                cx.notify();
                return;
            }
        };
        if let Err(err) = files::atomic_write(&path, &text) {
            self.notice = Some(format!("Couldn't write set.toml: {err}").into());
            cx.notify();
            return;
        }
        // An open set.toml tab shows the change at once.
        let open = self.tabs.iter().find_map(|tab| match tab {
            TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
            _ => None,
        });
        if let Some(tab) = open {
            tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
        }
        self.project.update(cx, |project, cx| {
            project.reload_set();
            cx.notify();
        });
        cx.notify();
    }
}
