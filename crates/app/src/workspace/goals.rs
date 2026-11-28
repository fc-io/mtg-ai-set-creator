//! Goal edits from the Goals page: written into `set.toml`, changing
//! only the `[targets]` lines they name (`card::targets_edit`); Set ▸
//! Edit Goals opens the page.

use card::project as files;
use card::targets::Resolved;
use card::targets_edit::{self, GoalEdit};
use gpui_kit::*;

use super::{TabItem, Workspace};

actions!(workspace, [EditGoals]);

impl Workspace {
    /// Shows the set overview's Goals page.
    pub(super) fn open_goals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overview(window, cx);
        let overview = self.all_items().find_map(|tab| match tab {
            TabItem::Overview(overview) => Some(overview.clone()),
            _ => None,
        });
        if let Some(overview) = overview {
            overview.update(cx, |overview, cx| overview.open_goals(cx));
        }
    }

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
        if let Some(tab) = self.card_tab_for(&path, cx) {
            tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
        }
        self.project.update(cx, |project, cx| {
            project.reload_set();
            cx.notify();
        });
        cx.notify();
    }

    /// Sets keyword `index` of the set's keywords (past the end adds it
    /// as a new file in `keywords/`, `None` moves its file to the
    /// archive), from the set page's Keywords panel.
    pub(super) fn edit_keyword(
        &mut self,
        index: usize,
        keyword: Option<&card::keywords::Keyword>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use card::keywords::files as keyword_files;
        self.write_all(cx);
        let root = self.root(cx);
        let old_name = self.project.read(cx).set.keywords.get(index).map(|k| k.name.clone());
        let file = old_name.and_then(|name| keyword_files::find_by_name(&root, &name)).map(|entry| entry.path);
        match (keyword, file) {
            (Some(keyword), Some(path)) => {
                let text = keyword.to_toml();
                if let Err(err) = files::atomic_write(&path, &text) {
                    self.notice = Some(format!("Couldn't write {}: {err}", path.display()).into());
                } else if let Some(tab) = self.card_tab_for(&path, cx) {
                    tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
                }
            }
            (Some(keyword), None) => {
                if let Err(err) = keyword_files::write_new(&root, None, keyword) {
                    self.notice = Some(format!("Couldn't write the keyword: {err}").into());
                }
            }
            (None, Some(path)) => self.delete_project_file(path, window, cx),
            (None, None) => {}
        }
        self.project.update(cx, |project, cx| {
            project.reload_set();
            cx.notify();
        });
        cx.notify();
    }
}
