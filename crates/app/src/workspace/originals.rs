//! Downloaded Magic sets stay inspectable. Only a separate, local copy is
//! editable. Never mark a legacy or changed installation verified by opening it.
use super::*;
use crate::theme;
#[cfg(test)]
mod tests;
use crate::ui::{note, small_button};
use card::magic_set::{self, managed::rules::Receipt};

impl Workspace {
    pub(super) fn check_original(&mut self, cx: &mut Context<Self>) {
        self.magic.repair = None;
        self.magic.inventory = None;
        self.magic.verifying = None;
        if !self.is_set_editor() || !self.project.read(cx).original {
            return;
        }
        let root = self.root(cx);
        let work = root.clone();
        let task = cx.background_spawn(async move {
            let Some(receipt) = Receipt::load(&work) else { return "Not verified".to_owned() };
            if !card::project::load_set(&work)
                .is_ok_and(|set| magic_set::scryfall_code(&set) == Some(receipt.set.as_str()))
            {
                return "Source identity changed · Not verified".to_owned();
            }
            let changed = receipt.differences(&work);
            if changed.is_empty() {
                return "Verified locally".to_owned();
            }
            format!(
                "{} · {} · Check against Scryfall to review",
                crate::ui::count(changed.len(), "difference", "differences"),
                changed.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
            )
        });
        self.magic.verifying = Some(cx.spawn(async move |this, cx| {
            let label = task.await;
            this.update(cx, |v, cx| {
                if v.root(cx) == root {
                    v.magic.inventory = Some((root, label));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn original_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.is_set_editor() {
            return None;
        }
        let project = self.project.read(cx);
        let c = theme::colors(cx);
        let row = crate::ui::row().px_3().py_1p5().bg(c.panel_background).border_b_1().border_color(c.border);
        if !project.original {
            return magic_set::managed::copy_id(&project.set).map(|_| {
                row.child(note("Editable Magic copy · Custom cards · Original decks unchanged", cx))
                    .child(div().flex_1())
                    .child(
                        small_button("custom-collection", "Create custom collection…", cx)
                            .on_click(cx.listener(|this, _, window, cx| this.create_custom_collection(window, cx))),
                    )
            });
        }
        let status = self
            .magic
            .inventory
            .as_ref()
            .filter(|(root, _)| *root == project.root)
            .map_or("Checking cards…", |(_, label)| label.as_str())
            .to_string();
        let copy = small_button("original-duplicate", "Duplicate as editable set…", cx)
            .debug_selector(|| "original-duplicate".into())
            .border_color(c.border_focused)
            .on_click(cx.listener(|this, _, window, cx| this.duplicate_set(window, cx)));
        let verify = small_button("original-check", "Check against Scryfall", cx)
            .on_click(cx.listener(|this, _, window, cx| this.verify_download(window, cx)));
        let repair = self.magic.repair.as_ref().map(|_| {
            small_button("original-repair", "Review changes…", cx)
                .on_click(cx.listener(|this, _, window, cx| this.review_original(window, cx)))
        });
        Some(
            row.debug_selector(|| "original-banner".into())
                .child(div().text_color(c.text_accent).font_weight(FontWeight::SEMIBOLD).child("Magic set · Read-only"))
                .child(note(status, cx))
                .child(div().flex_1())
                .children(repair)
                .child(verify)
                .child(copy),
        )
    }

    fn verify_download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = magic_set::scryfall_code(&self.project.read(cx).set).map(str::to_owned) else {
            self.notice = Some(
                "The original set identity is missing. Duplicate this set before downloading a clean original.".into(),
            );
            return;
        };
        let root = self.root(cx);
        let source = crate::magic_set::jobs::jobs(cx).read(cx).source();
        self.magic.repair = None;
        self.magic.inventory = Some((root.clone(), "Checking against Scryfall…".into()));
        let path = root.clone();
        let task = cx.background_spawn(async move { crate::magic_set::repair::compare(&*source, &path, &code) });
        self.magic.verifying = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |v, _, cx| {
                if v.root(cx) != root {
                    return;
                }
                let label = match result {
                    Ok(review) if review.differences.is_empty() => "Verified locally".to_owned(),
                    Ok(review) => {
                        let label = format!(
                            "{} · No files changed",
                            crate::ui::count(review.differences.len(), "difference", "differences")
                        );
                        v.magic.repair = Some(Arc::new(review));
                        label
                    }
                    Err(err) => format!("Not verified: {err}"),
                };
                v.magic.inventory = Some((root, label));
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn create_custom_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(play) = crate::play_library::dir() else {
            return;
        };
        self.write_all(cx);
        let root = self.root(cx);
        let work = root.clone();
        let task = cx.background_spawn(async move {
            let library = card::play::Library::open(&play)?;
            let plan = card::play::custom::Plan::read(&library, &work)?;
            anyhow::Ok((library, plan))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let Some((library, plan, answer)) = this
                .update_in(cx, |v, window, cx| {
                    if v.root(cx) != root {
                        return None;
                    }
                    let (library, plan) = match result {
                        Ok(value) => value,
                        Err(err) => {
                            v.notice = Some(format!("{err:#}").into());
                            cx.notify();
                            return None;
                        }
                    };
                    let detail = plan.summary();
                    let buttons: &[&str] = if plan.has_decks() {
                        &["Create and Copy Decks", "Create Empty", "Cancel"]
                    } else {
                        &["Create Empty", "Cancel"]
                    };
                    let answer =
                        window.prompt(PromptLevel::Info, "Create a custom collection?", Some(&detail), buttons, cx);
                    Some((library, plan, answer))
                })
                .ok()
                .flatten()
            else {
                return;
            };
            let Ok(action) = answer.await else {
                return;
            };
            if action >= if plan.has_decks() { 2 } else { 1 } {
                return;
            }
            let copy = plan.has_decks() && action == 0;
            let done = cx.background_spawn(async move { plan.create(&library, copy) }).await;
            this.update_in(cx, |v, window, cx| {
                if v.root(cx) != root {
                    return;
                }
                match done {
                    Ok(name) => {
                        v.notice = Some(format!("Created {name} in Constructed. Original decks unchanged.").into());
                        v.open_drafts_in(super::drafts::Mode::Constructed, window, cx);
                    }
                    Err(err) => v.notice = Some(format!("{err:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn review_original(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.magic.repair.clone() else { return };
        let own = self.own_sets();
        let base: String = self.project.read(cx).set.code.chars().filter(char::is_ascii_alphanumeric).take(4).collect();
        let Some(code) =
            (2..999).map(|i| format!("{base}C{i}")).find(|c| crate::magic_set::code_problem(&own, c).is_none())
        else {
            return;
        };
        let names = review.differences.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
        let detail = format!(
            "{} changed or missing: {names}.\n\nKeep this version as an editable copy ({code}), then replace the original's cards from Scryfall. Decks will not be rewritten. A different rules revision will need review.",
            review.differences.len()
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            "Repair the original Magic set?",
            Some(&detail),
            &["Keep Copy and Repair", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            let ready = this
                .update(cx, |v, cx| {
                    v.root(cx) == review.root && v.magic.repair.as_ref().is_some_and(|r| Arc::ptr_eq(r, &review))
                })
                .unwrap_or(false);
            if !ready {
                return;
            }
            let root = review.root.clone();
            let task = cx.background_spawn(async move { review.repair(&crate::project::sets_dir(), &code) });
            let result = task.await;
            this.update_in(cx, |v, window, cx| {
                if v.root(cx) != root {
                    return;
                }
                match result {
                    Ok(backup) => {
                        v.files_changed([card::folders::cards_dir(&root)].into(), window, cx);
                        v.notice = Some(format!("Repaired cards. Editable backup: {}", backup.display()).into());
                    }
                    Err(err) => v.notice = Some(format!("Repair: {err:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
