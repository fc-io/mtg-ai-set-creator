//! What the agent's requests leave out: content behind a link out of the
//! set that nobody allowed on this computer ([`card::links::may_take`]),
//! as the agent's own tools already refuse it. Card files, the open card,
//! lore page and art style, the other open tabs and files referenced with
//! `@` behind one aren't sent ([`leave_out`]); the lore reads leave such
//! pages out themselves ([`super::lore`]). The request names the links
//! that held something back ([`section`]), so the model knows, and the
//! Context inspector shows it as a part of its own.

use std::cell::Cell;
use std::path::Path;

use super::{AgentContext, refs};

/// The text of `path` for a request: none when it is behind a link out of
/// the set nobody allowed on this computer ([`card::links::may_take`]).
pub fn read(path: &Path) -> Option<String> {
    card::links::may_take(path).then(|| card::platform::read_text(path).ok()).flatten()
}

/// The text of the set's file at `path` for an action that changes it (or
/// moves what is in it): empty when it isn't there, and refused (said, the
/// bar shown again) when it is behind a link out of the set nobody
/// allowed, so a save never puts into the set what was read from there.
pub fn read_to_change(path: &Path) -> anyhow::Result<String> {
    card::links::check_take(path)?;
    match card::platform::read_text(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(err.into()),
    }
}

/// The set's art styles for a request: a style file behind such a link
/// is as if it weren't there.
pub fn art_styles(root: &Path) -> Vec<card::art_styles::StyleEntry> {
    card::art_styles::list_taking(root, &card::links::may_take)
}

/// The set at `root` as a request may carry it ([`card::project::load_set_taking`]).
pub fn load_set(root: &Path) -> anyhow::Result<card::SetMeta> {
    card::project::load_set_taking(root, &card::links::may_take)
}

/// Drops from `context` what is behind a link out of the set nobody
/// allowed here, and notes the set's links that aren't allowed. Off the
/// main thread: it looks over the set's folders (bounded).
pub fn leave_out(context: &mut AgentContext) {
    let take = |path: &Path| card::links::may_take(path);
    // The set as read from its files, again, when one of them (set.toml,
    // goals, keywords, the dictionary, card types, checks) is behind such
    // a link: without it.
    if !context.root.as_os_str().is_empty() {
        let refused = Cell::new(false);
        let taking = |path: &Path| {
            let ok = take(path);
            refused.set(refused.get() || !ok);
            ok
        };
        if let Ok(set) = card::project::load_set_taking(&context.root, &taking)
            && refused.get()
        {
            context.set = set;
        }
    }
    context.cards.retain(|(path, _)| take(path));
    if context.active.as_ref().is_some_and(|(path, _)| !take(path)) {
        context.active = None;
    }
    if context.open_lore.as_ref().is_some_and(|(path, _)| !take(path)) {
        context.open_lore = None;
    }
    if context.open_style.as_ref().is_some_and(|(path, _)| !take(path)) {
        context.open_style = None;
    }
    context.open_tabs.retain(|path| take(path));
    context.recent.retain(|path| take(path));
    for attachment in &mut context.references {
        if !take(&context.root.join(&attachment.rel)) {
            attachment.body = refs::Body::NotSent;
        }
    }
    context.not_sent = if context.root.as_os_str().is_empty() {
        Vec::new()
    } else {
        // The bar's last look over the set, and the links writes were
        // refused through, rather than a look over the whole set each time.
        let mut links = card::links::known_outside_links(&context.root);
        let real = card::platform::canonical_or_same(&context.root);
        for refused in card::links::refused_in(&real).1 {
            if !links.iter().any(|link| link.key == refused.key) {
                links.push(refused);
            }
        }
        links.into_iter().filter(|link| !link.is_allowed()).map(|link| link.key.link).collect()
    };
}

/// How many links the request names as not sent; then how many more.
const NOT_SENT_NAMED: usize = 20;

/// The request's part about what it left out: the set's links out of its
/// folder that aren't allowed here (names only, not where they lead), each
/// written out safely ([`card::links::shown`]: the name is the set
/// author's), at most [`NOT_SENT_NAMED`]. Empty when there are none.
pub fn section(context: &AgentContext) -> String {
    if context.not_sent.is_empty() {
        return String::new();
    }
    let mut links: Vec<String> =
        context.not_sent.iter().take(NOT_SENT_NAMED).map(|link| format!("“{}”", card::links::shown(link))).collect();
    let more = context.not_sent.len().saturating_sub(NOT_SENT_NAMED);
    if more > 0 {
        links.push(format!("and {more} more"));
    }
    format!(
        "\n# Not sent\nThese links in the set lead out of its folder and aren't allowed on this computer, so nothing \
         behind them was sent (cards, lore pages, files referenced with @): {}. If the request needs those files, \
         say so: the user can allow a link in the app's bar about the set's links.\n",
        links.join(", ")
    )
}

#[cfg(test)]
#[path = "linked_tests.rs"]
mod tests;
