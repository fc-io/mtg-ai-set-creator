//! Dated official formats in the collection picker. Selecting one stages
//! the change locally; only Create/Save can start a download or edit a file.

use super::*;
use crate::theme;
use crate::ui::{note, small_button};
use card::play::official::{Applied, Preset, catalog};
use gpui_kit::prelude::FluentBuilder as _;

impl MagicSets {
    pub fn restore_format(&mut self, applied: Option<Applied>, window: &mut Window, cx: &mut Context<Self>) {
        self.official = applied;
        if self.official.is_some() {
            self.show_part(Part::Formats, window, cx);
        }
    }

    /// Replace only the previous preset's additions. In particular a set
    /// chosen by hand stays chosen when a later release rotates it out.
    fn apply_format(&mut self, preset: &Preset, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choose) = self.choose.as_mut() else { return };
        if let Some(old) = &self.official {
            let from_old = |id: &String| old.managed.contains(id);
            self.picked.retain(|id| !from_old(id));
            choose.chosen.retain(|code| {
                !choose.yours.iter().find(|s| s.code == *code).and_then(|s| s.scryfall.as_ref()).is_some_and(from_old)
            });
        }
        let mut managed = Vec::new();
        for code in &preset.sets {
            if let Some(set) = choose.yours.iter().find(|s| s.scryfall.as_ref() == Some(code)) {
                if choose.chosen.contains(&set.code) {
                    continue;
                }
                choose.chosen.push(set.code.clone());
            } else if !self.picked.insert(code.clone()) {
                continue;
            }
            managed.push(code.clone());
        }
        self.official = Some(preset.applied(managed));
        for code in self.picked.clone() {
            self.ask_code(&code, window, cx);
        }
        cx.notify();
    }

    pub(super) fn format_summary(&self, cx: &mut Context<Self>) -> Option<Div> {
        let applied = self.official.as_ref()?;
        let name = applied.preset().map_or(&applied.id, |f| &f.name);
        let count = self.choose.as_ref().map_or(0, |c| c.chosen.len()) + self.picked.len();
        let label = if applied.update_available() {
            format!("{name} · {count} sets · Update available")
        } else {
            format!("{name} · {count} sets")
        };
        let row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().text_color(theme::colors(cx).text_accent).child(label));
        let later = if self.download_later { "☑ Download later" } else { "☐ Download later" };
        let row = row.when(!self.picked.is_empty(), |row| {
            row.child(small_button("format-later", later, cx).debug_selector(|| "format-later".into()).on_click(
                cx.listener(|this, _, _, cx| {
                    this.download_later = !this.download_later;
                    cx.notify();
                }),
            ))
        });
        Some(row.child(
            small_button("format-detach", "Keep sets only", cx).debug_selector(|| "format-detach".into()).on_click(
                cx.listener(|this, _, _, cx| {
                    this.official = None;
                    this.download_later = false;
                    cx.notify();
                }),
            ),
        ))
    }

    pub(super) fn render_formats(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let query = normal(&self.query.read(cx).value());
        let mut list = div().id("official-formats").flex().flex_col().h(self.list_height).overflow_y_scroll();
        let mut found = false;
        for (ix, preset) in catalog().formats.iter().enumerate() {
            let id = preset.id.clone();
            let kind = if id == "extended" {
                "Retired · July 2013"
            } else if preset.arena {
                "Arena"
            } else {
                "Tabletop"
            };
            if !normal(&format!("{} {kind}", preset.name)).contains(&query) {
                continue;
            }
            found = true;
            let selected = self.official.as_ref().filter(|a| a.id == id);
            let label = match selected {
                Some(applied) if applied.update_available() => "Update",
                Some(_) => "Reapply",
                None if self.official.is_some() => "Switch",
                None => "Add",
            };
            let selector = format!("format-add {id}");
            let apply = small_button(("pick-format", ix), label, cx)
                .debug_selector(move || selector.clone())
                .on_click(cx.listener(move |this, _, window, cx| this.apply_format(preset, window, cx)));
            let open = self.details.as_ref() == Some(&id);
            let show = if open { "Hide list" } else { "View list" };
            let selector = format!("format-list {id}");
            let view = small_button(("list-format", ix), show, cx).debug_selector(move || selector.clone()).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.details = (!open).then(|| id.clone());
                    cx.notify();
                }),
            );
            let title = div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(preset.name.clone()))
                .child(note(format!("{kind} · {} sets", preset.sets.len()), cx));
            let mut stats = format!("{} banned", preset.banned.len());
            if !preset.restricted.is_empty() {
                stats.push_str(&format!(" · {} restricted", preset.restricted.len()));
            }
            if !preset.commander_only.is_empty() {
                stats.push_str(&format!(" · {} as commander", preset.commander_only.len()));
            }
            let date = preset.wizards.as_deref().unwrap_or("not listed");
            let facts = div()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(note(format!("App: {}  ·  Wizards B&R: {date}  ·  {stats}", preset.updated), cx));
            let row = div().flex().flex_row().gap_2().items_center().child(facts).child(view).child(apply);
            let mut item = div()
                .flex_none()
                .px_2()
                .py_2()
                .border_b_1()
                .border_color(c.border)
                .when(selected.is_some(), |el| el.bg(c.ghost_element_selected))
                .child(row);
            if open {
                for (title, names) in [
                    ("Banned", &preset.banned),
                    ("Restricted · 1 copy", &preset.restricted),
                    ("Banned as commander", &preset.commander_only),
                    ("Sets", &preset.sets),
                ] {
                    if names.is_empty() {
                        continue;
                    }
                    let lines = if title == "Sets" { names.join(" · ").to_uppercase() } else { names.join(" · ") };
                    item = item.child(div().pt_2().text_color(c.text_accent).child(title)).child(note(lines, cx));
                }
            }
            list = list.child(item);
        }
        if !found {
            list = list.child(note("No matching format.", cx));
        }
        list
    }
}
