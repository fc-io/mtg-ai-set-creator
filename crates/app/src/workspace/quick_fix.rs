//! Issues' one-click fixes: a lint kind's "Fix all (n)" and a row's "Fix"
//! apply the fix `card::lint` gives each card ([`card::lint::fix_all_of`],
//! from the card's text now, open tabs included; its translations fixed
//! with it, `docs/languages.md`) without the agent, as
//! one history commit ("Fix etb-wording on 11 cards") the Timeline undoes.
//! A card whose lint has no fix this time is left as it is, still listed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::{TabItem, Workspace};

/// What the status bar and Issues say after: "Fixed 11 cards (etb-wording)".
pub(super) fn fixed_summary(id: &str, names: &[String]) -> String {
    match names {
        [] => format!("No card's {id} has a one-click fix now"),
        [name] => format!("Fixed {id} on {name}"),
        _ => format!("Fixed {} cards ({id})", names.len()),
    }
}

/// The history commit's message: "Fix etb-wording on 11 cards".
fn commit_message(id: &str, names: &[String]) -> String {
    match names {
        [name] => format!("Fix {id} on {name}"),
        _ => format!("Fix {id} on {} cards", names.len()),
    }
}

impl Workspace {
    /// A shared reminder can affect many cards. Change its source only,
    /// and never apply a stale whole-field replacement to newer text.
    pub(super) fn fix_term(&mut self, path: &Path, fix: &card::lint::Fix, window: &mut Window, cx: &mut Context<Self>) {
        let result = (|| -> anyhow::Result<()> {
            self.write_all(cx);
            let text = self.text_to_change(path, cx)?.ok_or_else(|| anyhow::anyhow!("Source no longer available"))?;
            anyhow::ensure!(
                card::platform::read_text(path)? == text,
                "The source changed on disk. Check the latest warning."
            );
            let set = card::project::load_set(&self.root(cx))?;
            let cards = self.set_cards(cx);
            let locale = cards.read(cx).checked_locale(&set.locale);
            let keyword = card::keywords::files::is_keyword_file(path);
            let lints = if keyword {
                card::lang::terms::keyword_lints(&card::keywords::Keyword::from_toml(&text)?, locale)
            } else {
                anyhow::ensure!(card::project::is_card_file(path), "Not a card or keyword");
                card::lang::terms::card_lints(&set.parse_card(&text)?, locale)
            };
            anyhow::ensure!(
                lints.iter().any(|lint| lint.id == card::lang::terms::OLD && lint.fix.as_ref() == Some(fix)),
                "The source or dictionary changed. Check the latest warning."
            );
            let new = card::lint::apply_fix(&text, fix)?;
            self.commit_history_now(None);
            self.write_text(path, &new, window, cx);
            anyhow::ensure!(card::platform::read_text(path)? == new, "Couldn't save the terminology fix");
            self.commit_history(Some(fix.label.clone()), cx);
            if keyword {
                self.project.update(cx, |project, cx| {
                    project.reload_set();
                    cx.notify()
                });
            }
            self.set_cards(cx).update(cx, |cards, cx| cards.files_changed(&HashSet::from([path.to_owned()]), cx));
            Ok(())
        })();
        self.notice = Some(match result {
            Ok(()) => "Updated terminology".into(),
            Err(error) => error.to_string().into(),
        });
        cx.notify();
    }

    /// Applies the one-click fixes of the lint `id` on every card Issues
    /// lists with one (or only `only`), in one history commit, and checks
    /// the lints of the cards written again. Returns the summary, which the
    /// status bar and Issues show.
    pub(super) fn quick_fix_lints(
        &mut self,
        id: &str,
        only: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        let root = self.root(cx);
        let set = self.project.read(cx).set.clone();
        let set_cards = self.set_cards(cx);
        let mut seen = HashSet::new();
        let cards: Vec<(PathBuf, String)> = set_cards
            .read(cx)
            .issues()
            .iter()
            .filter(|issue| issue.lint.id == id && issue.lint.fix.is_some())
            .filter(|issue| card::project::is_card_file(&issue.path))
            .filter(|issue| only.is_none_or(|only| issue.path == only))
            .filter(|issue| seen.insert(issue.path.clone()))
            .map(|issue| (issue.path.clone(), issue.name.clone()))
            .collect();
        // What was typed before is a history step of its own.
        self.write_all(cx);
        self.commit_history_now(None);
        let mut fixed = Vec::new();
        let mut written = HashSet::new();
        for (path, name) in cards {
            let Some(text) = self.current_text(&path, cx) else { continue };
            match card::lint::fix_all_of(&root, &text, id, &set) {
                Ok(Some(new)) => {
                    self.write_text(&path, &new, window, cx);
                    written.insert(path);
                    fixed.push(name);
                }
                Ok(None) => {}
                Err(err) => eprintln!("mtg-ai-set-creator: can't fix {id} on {name}: {err:#}"),
            }
        }
        let summary = fixed_summary(id, &fixed);
        if !fixed.is_empty() {
            self.commit_history(Some(commit_message(id, &fixed)), cx);
            set_cards.update(cx, |set_cards, cx| set_cards.files_changed(&written, cx));
        }
        for tab in self.all_items() {
            if let TabItem::Issues(view) = tab {
                let summary = summary.clone();
                view.update(cx, |view, cx| view.set_message(summary, cx));
            }
        }
        self.notice = Some(summary.clone().into());
        cx.notify();
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::{commit_message, fixed_summary};

    #[test]
    fn says_how_many_cards_were_fixed() {
        let names = |n: usize| (0..n).map(|ix| format!("card {ix}")).collect::<Vec<_>>();
        assert_eq!(fixed_summary("etb-wording", &names(11)), "Fixed 11 cards (etb-wording)");
        assert_eq!(fixed_summary("etb-wording", &["Alpha".into()]), "Fixed etb-wording on Alpha");
        assert_eq!(fixed_summary("self-name", &[]), "No card's self-name has a one-click fix now");
        assert_eq!(commit_message("etb-wording", &names(11)), "Fix etb-wording on 11 cards");
        assert_eq!(commit_message("etb-wording", &["Alpha".into()]), "Fix etb-wording on Alpha");
    }
}
