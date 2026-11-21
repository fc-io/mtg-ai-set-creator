//! New Set… (a new folder made a set project, with the default card
//! template copied in, then opened) and Copy Default Template (the
//! template copied into the open set, keeping what it has).

use super::*;

actions!(workspace, [NewSet, EjectTemplate]);

impl Workspace {
    /// Asks where the new set goes (its folder's name is the set's), makes
    /// it a set project and opens it.
    pub(super) fn new_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let parent = root.parent().map(Path::to_path_buf).unwrap_or(root);
        let picked = cx.prompt_for_new_path(&parent, Some("New Set"));
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = picked.await.ok().and_then(Result::ok).flatten() else {
                return;
            };
            this.update_in(cx, |this, window, cx| match project::init(&dir, None, None) {
                Ok(_) => {
                    this.open_project(dir, window, cx);
                    this.notice = Some("New set, with the default card template in template/".into());
                    cx.notify();
                }
                Err(err) => {
                    this.notice = Some(format!("Couldn't make the set: {err:#}").into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Copies the default card template into the set's `template/`,
    /// never over a file that is there.
    pub(super) fn eject_template(&mut self, _: &EjectTemplate, _: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        self.notice = Some(match project::eject_template(&root) {
            Ok(written) if written.is_empty() => "template/ already has every file of the default".into(),
            Ok(written) => format!(
                "Copied {} files of the default card template into template/",
                written.len()
            )
            .into(),
            Err(err) => format!("Couldn't copy the template: {err}").into(),
        });
        self.expanded.insert(root.join(card_render::template::DIR));
        self.refresh_entries_from(cx);
        cx.notify();
    }
}
