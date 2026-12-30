//! The agent and the set's lore (`docs/lore.md`): what the prompt says
//! about it ([`prompt_section`]: a digest of every page, and in full the
//! pages linked to the open card or the open lore page), the
//! `create_lore` / `update_lore` actions ([`parse_action`], paths checked
//! with [`card::lore::checked_path`] so an answer writes only Markdown
//! inside `lore/`, and no rewrite of a page the request carried only part
//! of), and the lore quick actions' prompts.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{anyhow, bail};
use card::lore;
use serde_json::Value;

use super::{AgentAction, AgentContext, refs};

/// How many lore pages one batch writes ([`super::actions::batch`]).
pub const BATCH_LORE: usize = 12;
/// The most characters of one page an answer may write: as many as a
/// request carries of one file ([`refs::MAX_FILE_CHARS`]), so the agent
/// can read back whole every page it writes.
const MAX_PAGE_CHARS: usize = refs::MAX_FILE_CHARS;

/// The cards the request is about, for their lore: the open card and the
/// cards referenced with `@`.
fn request_cards(context: &AgentContext) -> Vec<card::Card> {
    let referenced = context.references.iter().filter_map(|attachment| {
        let (_, card) =
            context.cards.iter().find(|(path, _)| card::paths::rel(&context.root, path) == attachment.rel)?;
        Some(card.clone())
    });
    context.active_card().map(|(_, card)| card).into_iter().chain(referenced).collect()
}

/// The pages the prompt shows: every page (the open one as the editor has
/// it), the open page's id and the ids of the pages for the cards the
/// request is about ([`request_cards`]): those they link to, then those
/// about their creature types ([`lore::by_type`]), each once.
fn shown_pages(context: &AgentContext) -> (Vec<lore::Page>, Option<String>, Vec<String>) {
    // Never a page behind a link out of the set nobody allowed here.
    let mut pages = lore::pages(&context.root);
    pages.retain(|page| card::links::may_take(&page.path));
    let open = context.open_lore.as_ref().and_then(|(path, _)| lore::page_id(&context.root, path));
    let cards = request_cards(context);
    let mut linked: Vec<String> = Vec::new();
    let dict = &context.set.locale.dict;
    let by_type = cards.iter().flat_map(|card| lore::by_type(card, &pages, dict));
    for page in cards.iter().flat_map(|card| lore::linked(card, &pages)).chain(by_type) {
        if !linked.contains(&page.id) {
            linked.push(page.id.clone());
        }
    }
    // The open page as the editor has it, not as last written.
    if let Some((path, text)) = &context.open_lore
        && let Some(page) = pages.iter_mut().find(|page| &page.path == path)
    {
        *page = lore::Page::new(page.path.clone(), page.id.clone(), text.clone());
    }
    (pages, open, linked)
}

/// The prompt's lore pages marked `Agent: always`, in full
/// ([`lore::always_section`]); empty when none is.
pub fn always_section(context: &AgentContext) -> String {
    if context.root.as_os_str().is_empty() {
        return String::new();
    }
    let (pages, open, _) = shown_pages(context);
    lore::always_section(&pages, open.as_deref())
}

/// The prompt's lore list: a line per page ([`lore::digest`] without
/// pages in full), or that there are none; stable from one message to
/// the next. The pages in full go in [`pages_section`].
pub fn digest_section(context: &AgentContext) -> String {
    let (pages, _, _) = shown_pages(context);
    let digest = lore::digest(&pages, &context.set.locale.dict, None, &[]);
    let mut out = String::new();
    match (digest.is_empty(), &context.open_lore) {
        (true, None) => {
            let has_folder = card::folders::lore_dir(&context.root).is_dir();
            let _ = writeln!(
                out,
                "\n# Lore\nNo lore pages yet{}.",
                if has_folder { " (lore/ has only its README)" } else { "" }
            );
        }
        (true, Some(_)) => {}
        (false, _) => {
            let _ = writeln!(out, "\n# Lore pages (lore/<id>.md: title — first line)\n{}", digest.trim_end());
        }
    }
    out
}

/// The lore pages the request `message` is about, in full
/// ([`lore::in_full`]): the open lore page, then those
/// [`super::relevance::rank_lore`] picks for it and the `cards` chosen
/// for it (the pages linked to them and to the open card, creature-type
/// pages, the pages it names), each with a note when cut; and which page
/// is open. Empty when there are none.
/// AI prompt: agent-request
pub fn pages_section(context: &AgentContext, message: &str, cards: &[super::relevance::Ranked]) -> String {
    let (pages, open, _) = shown_pages(context);
    let linked = super::relevance::rank_lore(context, message, cards, &pages);
    let mut out = String::new();
    let shown = lore::in_full(&pages, open.as_deref(), &linked);
    if !shown.is_empty() {
        out.push_str("\n# Lore pages in full (the open page and those this request is about)\n");
    }
    for shown in shown {
        let _ = write!(out, "\n## lore/{}.md (in full)\n{}\n", shown.page.id, shown.text);
        if let Some(len) = shown.cut_from {
            let _ = writeln!(out, "{}", lore::cut_note(shown.text.chars().count(), len));
        }
    }
    // An open page that isn't on disk yet goes in full on its own.
    if let Some((path, text)) = &context.open_lore
        && !pages.iter().any(|page| &page.path == path)
    {
        let whole = text.trim();
        let len = whole.chars().count();
        let shown: String = whole.chars().take(lore::OPEN_PAGE_CHARS).collect();
        let _ = writeln!(out, "\n## {} (in full)\n{shown}", card::paths::rel(&context.root, path));
        if len > lore::OPEN_PAGE_CHARS {
            let _ = writeln!(out, "{}", lore::cut_note(lore::OPEN_PAGE_CHARS, len));
        }
    }
    if let Some((path, _)) = &context.open_lore {
        let _ =
            writeln!(out, "\n# The open lore page: {}\n\"This page\" means it.", card::paths::rel(&context.root, path));
    }
    out
}

/// The prompt's lore without a message: [`digest_section`] and
/// [`pages_section`] for the open card and lore page alone.
#[cfg(test)]
fn prompt_section(context: &AgentContext) -> String {
    format!("{}{}", digest_section(context), pages_section(context, "", &[]))
}

/// How much of the lore page at `path` (its text now `current`) the
/// request carried when that was only a part, so rewriting it would lose
/// the rest: cut as a file referenced with `@` (or left out of the
/// references) or as a page in full ([`lore::in_full`]) and whole
/// nowhere, or, not carried at all, longer than any request carries whole
/// ([`refs::MAX_FILE_CHARS`]; then 0). `None` when it carried the page
/// whole, or not at all and the page is short enough that it could have.
fn carried_part(context: &AgentContext, path: &Path, current: &str) -> Option<usize> {
    let len = current.trim().chars().count();
    let rel = card::paths::rel(&context.root, path);
    // Each place the request has the page: `None` whole, `Some(n)` its
    // first n characters.
    let mut parts: Vec<Option<usize>> = context
        .references
        .iter()
        .filter(|attachment| attachment.rel == rel)
        .filter_map(|attachment| match &attachment.body {
            refs::Body::Text { text, cut_from } => Some(cut_from.map(|_| text.chars().count())),
            refs::Body::Skipped => Some(Some(0)),
            _ => None,
        })
        .collect();
    let (pages, open, linked) = shown_pages(context);
    let mut shown = lore::in_full(&pages, open.as_deref(), &linked);
    shown.extend(lore::always(&pages, open.as_deref()));
    parts.extend(
        shown
            .iter()
            .filter(|shown| shown.page.path == path)
            .map(|shown| shown.cut_from.map(|_| shown.text.chars().count())),
    );
    // An open page that isn't on disk yet goes in full on its own.
    if let Some((open, _)) = &context.open_lore
        && open == path
        && !shown.iter().any(|shown| shown.page.path == path)
    {
        parts.push((len > lore::OPEN_PAGE_CHARS).then_some(lore::OPEN_PAGE_CHARS));
    }
    match (parts.contains(&None), parts.iter().flatten().max()) {
        (true, _) => None,
        (false, Some(&seen)) => Some(seen),
        (false, None) => (len > refs::MAX_FILE_CHARS).then_some(0),
    }
}

/// A `create_lore` or `update_lore` action, checked: the path is a
/// Markdown file inside `lore/`, create_lore's doesn't exist yet, the
/// text isn't empty, and update_lore's page was in the request whole
/// ([`carried_part`]). `None` when the page already holds the text.
pub fn parse_action(context: &AgentContext, kind: &str, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let path = action.get("path").or_else(|| action.get("filename")).and_then(Value::as_str).unwrap_or_default();
    let path = lore::checked_path(&context.root, path)?;
    let text = action
        .get("markdown")
        .or_else(|| action.get("text"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("{kind} {} without markdown", path.display()))?;
    let rel = card::paths::rel(&context.root, &path);
    if text.trim().is_empty() {
        bail!("{kind} {rel} with no text");
    }
    if text.chars().count() > MAX_PAGE_CHARS {
        bail!("{kind} {rel} is longer than {MAX_PAGE_CHARS} characters");
    }
    let text = format!("{}\n", text.trim_end());
    let current = match &context.open_lore {
        Some((open, current)) if *open == path => Some(current.clone()),
        // A page there that can't be read isn't one not there: rewriting
        // it would replace what nobody saw.
        _ => match card::platform::read_text(&path) {
            Ok(text) => Some(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => bail!("{kind} {rel}: the page can't be read ({err}), so it isn't replaced"),
        },
    };
    // A rewrite keeps the page's `Creature type:` lines.
    let text = match &current {
        Some(current) => lore::keep_type_lines(current, &text),
        None => text,
    };
    if kind == "create_lore" && current.is_some() {
        bail!("{rel} already exists; the agent should have used update_lore");
    }
    if current.as_deref().is_some_and(|current| current.trim_end() == text.trim_end()) {
        return Ok(None);
    }
    if let Some(current) = &current
        && let Some(seen) = carried_part(context, &path, current)
    {
        let len = current.trim().chars().count();
        let saw = match seen {
            0 => "none".to_string(),
            seen => format!("only the first {seen}"),
        };
        bail!(
            "{kind} {rel}: the agent saw {saw} of the page's {len} characters, so rewriting it would lose the rest; \
             split the page into smaller ones, or edit it by hand"
        );
    }
    Ok(Some(AgentAction::WriteLore { path, text }))
}

/// "+12 −3 lines" between a page's old and new text, for its chip.
pub fn line_changes(old: &str, new: &str) -> Vec<String> {
    let (added, removed) = card::diff::counts(&card::diff::lines(old, new));
    vec![format!("+{added} −{removed} lines")]
}

/// How many changed lines a lore page's review item lists.
const REVIEW_LINES: usize = 8;

/// The review list's item for a lore page written with `text`, `old` its
/// text now (`None` for a new page): its title, and its changed lines as
/// `+ line` / `− line` (a new page's first lines), at most
/// [`REVIEW_LINES`].
pub fn review_item(file: String, old: Option<&str>, text: String) -> super::review::ReviewItem {
    use super::review::{FieldChange, ReviewAction, ReviewItem, ReviewKind, ReviewStatus};
    let page = lore::Page::new(file.clone().into(), file.clone(), text.clone());
    let mut lines: Vec<(&str, String)> = Vec::new();
    for line in card::diff::lines(old.unwrap_or_default(), &text) {
        let sign = match line.kind {
            card::diff::LineKind::Added => "+",
            card::diff::LineKind::Removed => "−",
            _ => continue,
        };
        if !line.text.trim().is_empty() {
            lines.push((sign, line.text.trim_end().to_string()));
        }
    }
    let more = lines.len().saturating_sub(REVIEW_LINES);
    let mut changes: Vec<FieldChange> = lines
        .into_iter()
        .take(REVIEW_LINES)
        .map(|(sign, line)| FieldChange { field: sign.to_string(), before: None, after: Some(line) })
        .collect();
    if more > 0 {
        let after = Some(format!("{more} more changed line{}", if more == 1 { "" } else { "s" }));
        changes.push(FieldChange { field: "…".into(), before: None, after });
    }
    ReviewItem {
        kind: ReviewKind::Lore,
        title: page.title,
        file: file.clone(),
        changes,
        art: 0,
        actions: vec![ReviewAction::Lore { file, text }],
        status: ReviewStatus::Pending,
    }
}

/// The lore tab's quick actions: a label and the prompt it sends.
/// AI prompt: lore-actions
pub const PAGE_PROMPTS: [(&str, &str); 3] = [
    (
        "Expand this page",
        "Expand the open lore page: keep what it says and its headings, fill in the empty sections and add \
         concrete detail (history, sensory description, relationships, a hook for cards) that fits the set's \
         cards and the other lore pages. Rewrite it with update_lore.",
    ),
    (
        "Suggest related characters/places",
        "Suggest characters and places related to the open lore page that the set's lore doesn't have yet: \
         for each, a line on who or what it is and which cards it could appear on. Create pages for the two \
         or three strongest (create_lore, from the character or place layout) and add links to them on the \
         open page (update_lore).",
    ),
    (
        "Check consistency with the cards",
        "Check the open lore page against the set's cards: names, colors, types, flavor text quotes and art \
         prompts that contradict it, and cards that should mention it but don't. List what you find; don't \
         change any file unless a fix is plain, and then say what you changed.",
    ),
];

/// The set overview's "Draft the set's lore from its cards".
pub const DRAFT_PROMPT: &str = "Draft the set's lore from its cards: read the card list (names, types, \
    flavor text, art prompts, colors) and write an original world for it. Create lore/world.md (the plane, \
    its history, what makes it distinct), two or three factions in factions/, three to five characters in \
    characters/ (the legendary creatures and planeswalkers and the people flavor text quotes) and two or three \
    places in places/, and lore/story.md (the set's storyline in beats that point at its cards). Use \
    create_lore for new pages and update_lore for pages that exist, keeping what they say. Then link the \
    cards that show a character or place to its page with set_fields lore (at most 12 card changes).";

/// The most subtypes Lore: Add Creature Types to Pages… lists.
const TYPE_REQUEST_SUBTYPES: usize = 200;

/// Lore: Add Creature Types to Pages…: the message asking the agent to add
/// the `Creature type:` line to the set's pages that look like
/// creature-type pages ([`lore::type_page_candidates`]) and the pages it
/// references with `@` (set-relative, at most [`refs::MAX_FILES`], so the
/// request carries them whole); `None` when no page needs it.
/// AI prompt: agent-request
pub fn creature_types_request(
    root: &Path,
    pages: &[lore::Page],
    cards: &[(std::path::PathBuf, card::Card)],
    dict: &card::lang::Dictionary,
) -> Option<(String, Vec<String>)> {
    let subtypes = lore::set_subtypes(cards);
    let candidates = lore::type_page_candidates(pages, &subtypes, dict);
    if candidates.is_empty() {
        return None;
    }
    let shown = &candidates[..candidates.len().min(refs::MAX_FILES)];
    let files: Vec<String> = shown.iter().map(|(page, _)| card::paths::rel(root, &page.path)).collect();
    let mut out = String::from(
        "Add a creature-type line to these lore pages, each of which seems to be about a creature type:\n",
    );
    for ((_, named), rel) in shown.iter().zip(&files) {
        let guess = match named.is_empty() {
            true => String::new(),
            false => format!(" (names {})", named.join(", ")),
        };
        let _ = writeln!(out, "- {}{guess}", refs::token_text(rel));
    }
    let _ = write!(
        out,
        "\nWith update_lore, put the line `{} <English subtype>` right under each page's # title (several \
         types: `{} Dragon, Drake`), keeping the rest of the page exactly as it is. Choose the subtype as the \
         set's cards write it on their type lines, in English (listed below; a type no card has yet: the English \
         Magic subtype the page is about). Leave out a page that isn't about a creature type, and say which.\n",
        lore::TYPE_LINE,
        lore::TYPE_LINE,
    );
    if candidates.len() > shown.len() {
        let _ = writeln!(
            out,
            "({} more pages wait for the next run of Lore: Add Creature Types to Pages….)",
            candidates.len() - shown.len()
        );
    }
    let _ = writeln!(out, "\nThe creature subtypes on the set's cards (English word = the set's word: cards):");
    let mut by_count: Vec<(&String, &usize)> = subtypes.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (word, count) in by_count.iter().take(TYPE_REQUEST_SUBTYPES) {
        match dict.type_word(word) {
            Some(own) if !own.eq_ignore_ascii_case(word) => {
                let _ = writeln!(out, "- {word} = {own}: {count}");
            }
            _ => {
                let _ = writeln!(out, "- {word}: {count}");
            }
        }
    }
    if subtypes.len() > TYPE_REQUEST_SUBTYPES {
        let _ = writeln!(out, "- … and {} more", subtypes.len() - TYPE_REQUEST_SUBTYPES);
    }
    Some((out, files))
}

/// The card sidebar's lore prompts.
pub const CARD_PROMPTS: [(&str, &str); 2] = [
    (
        "Write flavor text from the lore",
        "Write flavor text for this card from the set's lore: a quote by one of the lore's characters or a \
         line about one of its places or factions that fits the card's name, colors and abilities (under 25 \
         words; a quote ends with a line \"—Name\"). First read what the card does, then draw on the part of the \
         lore that shows it happening (power to another creature: someone is handed a weapon), not the most \
         famous or first scene, and say in one line which part you chose and why. Update the card's flavor_text, and \
         link the page it draws on in the card's lore field.",
    ),
    (
        "Link to lore",
        "Link this card to the set's lore: set its lore field (a JSON array of page ids such as \
         \"characters/keiga\") to the pages it shows or mentions. If it shows a character or place with no \
         page yet, create a short page for it (create_lore) and link that too.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::actions::parse_reply;
    use std::path::PathBuf;

    fn project() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("lore/characters")).unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("lore/world.md"), "# The Archive\n\nA vault.\n").unwrap();
        std::fs::write(dir.path().join("card/x.toml"), "name = \"X\"\n").unwrap();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        (dir, context)
    }

    fn lore_writes(reply: &crate::agent::AgentReply) -> Vec<(PathBuf, String)> {
        reply
            .actions
            .iter()
            .filter_map(|action| match action {
                AgentAction::WriteLore { path, text } => Some((path.clone(), text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn writes_lore_only_inside_lore() {
        let (dir, context) = project();
        let answer = r##"Drafted.
```actions
{"actions": [
  {"type": "create_lore", "path": "characters/keiga.md", "markdown": "# Keiga\n\nA moon dragon."},
  {"type": "update_lore", "path": "lore/world.md", "markdown": "# The Archive\n\nA bigger vault."},
  {"type": "create_lore", "path": "world.md", "markdown": "# Again"},
  {"type": "create_lore", "path": "../card/x.toml", "markdown": "name = \"Y\""},
  {"type": "update_lore", "path": "../set.md", "markdown": "# Nope"},
  {"type": "create_lore", "path": "notes.txt", "markdown": "# Nope"},
  {"type": "create_lore", "path": "story.md", "markdown": "  "},
  {"type": "update_lore", "path": "world", "markdown": "# The Archive\n\nA bigger vault.\n"}
]}
```"##;
        let reply = parse_reply(&context, answer);
        let writes = lore_writes(&reply);
        assert_eq!(writes.len(), 2, "{:?}", reply);
        assert_eq!(writes[0].0, dir.path().join("lore/characters/keiga.md"));
        assert_eq!(writes[0].1, "# Keiga\n\nA moon dragon.\n");
        assert_eq!(writes[1].0, dir.path().join("lore/world.md"));
        // The second update to world.md is the same text: no new action,
        // but no error either.
        assert_eq!(reply.errors.len(), 5, "{:?}", reply.errors);
        assert!(reply.errors[0].contains("already exists"), "{:?}", reply.errors);
        assert!(std::fs::read_to_string(dir.path().join("card/x.toml")).unwrap().contains("\"X\""));
    }

    /// A page there that can't be read (here saved as Latin-1) isn't one
    /// not there: neither create_lore nor update_lore replaces what nobody
    /// saw (it was taken for a new page, and Undo would then delete it).
    #[test]
    fn a_page_that_cant_be_read_is_never_replaced() {
        let (dir, context) = project();
        let page = dir.path().join("lore/world.md");
        std::fs::write(&page, b"# The Archive\n\nA vault in Bj\xe4ra.\n").unwrap();
        let answer = r##"```actions
{"actions": [
  {"type": "update_lore", "path": "lore/world.md", "markdown": "# The Archive\n\nRewritten."},
  {"type": "create_lore", "path": "lore/world.md", "markdown": "# The Archive\n\nNew."}
]}
```"##;
        let reply = parse_reply(&context, answer);
        assert!(lore_writes(&reply).is_empty(), "{reply:?}");
        assert_eq!(reply.errors.len(), 2, "{:?}", reply.errors);
        assert!(reply.errors.iter().all(|err| err.contains("can't be read")), "{:?}", reply.errors);
    }

    #[test]
    fn a_reply_writes_more_lore_pages_than_a_batch() {
        let (_dir, context) = project();
        let creates: Vec<String> = (0..BATCH_LORE + 2)
            .map(|i| format!(r##"{{"type": "create_lore", "path": "characters/c{i}.md", "markdown": "# C{i}"}}"##))
            .collect();
        let answer = format!("```actions\n{{\"actions\": [{}]}}\n```", creates.join(","));
        let reply = parse_reply(&context, &answer);
        assert_eq!(lore_writes(&reply).len(), BATCH_LORE + 2);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        let batches = crate::agent::actions::batches(reply.actions);
        assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [BATCH_LORE, 2]);
    }

    #[test]
    fn set_fields_writes_a_lore_array() {
        let (_dir, context) = project();
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "x", "fields": {"lore": ["characters/keiga", "world"]}}]}
```"#;
        let reply = parse_reply(&context, answer);
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
        assert!(text.contains("lore = [\"characters/keiga\", \"world\"]"), "{text}");
    }

    #[test]
    fn lore_writes_wait_in_the_review_list() {
        let (dir, _context) = project();
        let root = dir.path();
        let world = "# The Archive\n\nA bigger vault.\n".to_string();
        let keiga = "# Keiga\n\nA dragon.\n".to_string();
        let actions = vec![
            AgentAction::WriteLore { path: root.join("lore/world.md"), text: world },
            AgentAction::WriteLore { path: root.join("lore/characters/keiga.md"), text: keiga.clone() },
        ];
        let current = |path: &std::path::Path| std::fs::read_to_string(path).unwrap_or_default();
        let (now, mut items) = crate::agent::review::split(actions, root, current);
        assert!(now.is_empty());
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].title.as_str(), items[0].file.as_str()), ("The Archive", "lore/world.md"));
        let line =
            |c: &crate::agent::review::FieldChange| format!("{} {}", c.field, c.after.clone().unwrap_or_default());
        let lines: Vec<String> = items[0].changes.iter().map(line).collect();
        assert_eq!(lines, ["− A vault.", "+ A bigger vault."]);
        assert_eq!(items[1].title, "Keiga");
        assert_eq!(items[1].changes.len(), 2, "a new page lists its lines");
        // Round trips with the chat, and accepting gives the write back.
        let json = serde_json::to_string(&items).unwrap();
        assert_eq!(serde_json::from_str::<Vec<crate::agent::review::ReviewItem>>(&json).unwrap(), items);
        let accepted = crate::agent::review::decide(&mut items, root, |ix| ix == 1, true);
        let path = root.join("lore/characters/keiga.md");
        assert_eq!(accepted, [AgentAction::WriteLore { path, text: keiga }]);
    }

    #[test]
    fn update_lore_refuses_a_page_the_request_carried_only_part_of() {
        let (dir, mut context) = project();
        let root = dir.path();
        let update = |path: &str| {
            format!(
                r##"```actions
{{"actions": [{{"type": "update_lore", "path": "{path}", "markdown": "# New\n\nShort."}}]}}
```"##
            )
        };
        // Referenced with @ but cut: refused, saying what the agent saw.
        std::fs::write(root.join("lore/long.md"), format!("# Long\n\n{}", "z".repeat(refs::MAX_FILE_CHARS))).unwrap();
        context.references = refs::attach(root, &["lore/long.md".to_string()]);
        let reply = parse_reply(&context, &update("long.md"));
        assert!(lore_writes(&reply).is_empty());
        let saw =
            format!("update_lore lore/long.md: the agent saw only the first {} of the page's", refs::MAX_FILE_CHARS);
        assert!(reply.errors[0].starts_with(&saw), "{:?}", reply.errors);
        // Not referenced, and longer than any request carries: refused too.
        context.references.clear();
        let reply = parse_reply(&context, &update("long.md"));
        assert!(reply.errors[0].contains("the agent saw none of the page's"), "{:?}", reply.errors);

        // A linked page the digest cut: refused; referenced whole too: written.
        let keiga = format!("# Keiga\n\n{}", "k".repeat(lore::PAGE_CHARS));
        std::fs::write(root.join("lore/characters/keiga.md"), keiga).unwrap();
        context.active = Some((root.join("card/x.toml"), "name = \"Keiga\"\nlore = [\"characters/keiga\"]\n".into()));
        let reply = parse_reply(&context, &update("characters/keiga.md"));
        assert!(reply.errors[0].contains(&format!("only the first {} ", lore::PAGE_CHARS)), "{:?}", reply.errors);
        context.references = refs::attach(root, &["lore/characters/keiga.md".to_string()]);
        let reply = parse_reply(&context, &update("characters/keiga.md"));
        assert_eq!(lore_writes(&reply).len(), 1, "{:?}", reply.errors);

        // A short page the request didn't carry is written as before.
        context.references.clear();
        context.active = None;
        assert_eq!(lore_writes(&parse_reply(&context, &update("world.md"))).len(), 1);
        // The open page goes whole, far past the linked pages' cap.
        let open = format!("# The Archive\n\n{}", "a".repeat(4 * lore::PAGE_CHARS));
        context.open_lore = Some((root.join("lore/world.md"), open.clone()));
        let section = prompt_section(&context);
        assert!(section.contains(open.trim()) && !section.contains("(Cut:"));
        assert_eq!(lore_writes(&parse_reply(&context, &update("world.md"))).len(), 1);
    }

    #[test]
    fn the_prompt_has_the_digest_and_linked_pages_in_full() {
        let (dir, mut context) = project();
        std::fs::write(dir.path().join("lore/characters/keiga.md"), "# Keiga\n\nA moon dragon.\n\nSecret detail.\n")
            .unwrap();
        let card = "name = \"Keiga\"\nlore = [\"characters/keiga\"]\n";
        context.active = Some((dir.path().join("card/x.toml"), card.into()));
        let section = prompt_section(&context);
        assert!(section.contains("- characters/keiga: Keiga — A moon dragon."), "{section}");
        assert!(section.contains("- world: The Archive — A vault."));
        assert!(section.contains("## lore/characters/keiga.md (in full)\n# Keiga\n\nA moon dragon.\n\nSecret detail."));
        assert!(!section.contains("world.md (in full)"));
        // The open lore page, as the editor has it.
        context.active = None;
        context.open_lore = Some((dir.path().join("lore/world.md"), "# The Archive\n\nEdited.\n".into()));
        let section = prompt_section(&context);
        assert!(section.contains("## lore/world.md (in full)\n# The Archive\n\nEdited."), "{section}");
        assert!(section.contains("# The open lore page: lore/world.md"));
        let prompt = crate::agent::prompt::user_prompt(&context, &[], "expand");
        assert!(prompt.contains("# Lore pages"));
    }

    #[test]
    fn a_marked_page_goes_in_full_with_every_request() {
        let (dir, context) = project();
        let rules = "# Språkbruk\nAgent: always\n\nGubbe för Creature.\n";
        std::fs::write(dir.path().join("lore/sprakbruk.md"), rules).unwrap();
        // Neither open nor linked.
        let prompt = crate::agent::prompt::user_prompt(&context, &[], "make a card");
        let head = prompt.find("# The set's own rules (lore pages marked 'Agent: always')").expect(&prompt);
        assert!(head < prompt.find("# Cards (").unwrap(), "near the top");
        assert!(prompt.contains("## lore/sprakbruk.md (in full)\n# Språkbruk\nAgent: always\n\nGubbe för Creature."));
        assert!(prompt.contains("- sprakbruk: Språkbruk (always read) — Gubbe för Creature."));
        assert_eq!(prompt.matches("sprakbruk.md (in full)").count(), 1);
        // Carried whole, so the agent may rewrite it.
        let answer = r##"```actions
{"actions": [{"type": "update_lore", "path": "sprakbruk.md", "markdown": "# Språkbruk\nAgent: always\n\nGubbe.\n"}]}
```"##;
        assert_eq!(lore_writes(&parse_reply(&context, answer)).len(), 1);
        // No marked page, no section.
        std::fs::write(dir.path().join("lore/sprakbruk.md"), "# Språkbruk\n").unwrap();
        assert!(always_section(&context).is_empty());
    }

    fn dragon_set() -> (tempfile::TempDir, AgentContext) {
        let (dir, mut context) = project();
        let page = dir.path().join("lore/creature_types/dragons.md");
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        std::fs::write(&page, "# Drakar\nVarelsetyp: Drake\n\nGamla, stolta och eldsprutande.\n").unwrap();
        let shivan = dir.path().join("card/shivan_dragon.toml");
        let text = "name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n";
        std::fs::write(&shivan, text).unwrap();
        context.set.locale = card::lang::Locale::built_in("sv");
        context.cards = vec![(shivan, card::Card::from_toml(text).unwrap())];
        (dir, context)
    }

    #[test]
    fn a_card_of_a_creature_type_brings_its_page() {
        let (dir, mut context) = dragon_set();
        let prompt = |context: &AgentContext| crate::agent::prompt::user_prompt(context, &[], "Write an art prompt");
        let in_full = "## lore/creature_types/dragons.md (in full)\n# Drakar\nVarelsetyp: Drake\n";
        // The digest says which pages are creature-type pages either way.
        let without = prompt(&context);
        assert!(without.contains(lore::TYPE_NOTE), "{without}");
        assert!(without.contains("- creature_types/dragons: Drakar (Creature type: Drake = Dragon)"), "{without}");
        assert!(!without.contains(in_full));
        // The open card is a Dragon, which the Swedish set calls Drake.
        let shivan = context.cards[0].clone();
        context.active = Some((shivan.0.clone(), std::fs::read_to_string(&shivan.0).unwrap()));
        assert_eq!(prompt(&context).matches(in_full).count(), 1, "{}", prompt(&context));
        // As a card referenced with `@` too.
        context.active = None;
        context.references = refs::attach(dir.path(), &["card/shivan_dragon.toml".to_string()]);
        assert_eq!(prompt(&context).matches(in_full).count(), 1);
        // An English set has no Drake = Dragon: no page.
        context.set.locale = card::lang::Locale::english();
        assert!(!prompt(&context).contains(in_full));
    }

    #[test]
    fn update_lore_keeps_the_creature_type_line() {
        let (dir, context) = dragon_set();
        let answer = r##"```actions
{"actions": [{"type": "update_lore", "path": "creature_types/dragons.md", "markdown": "# Drakar\n\nNy text."}]}
```"##;
        let reply = parse_reply(&context, answer);
        let writes = lore_writes(&reply);
        assert_eq!(
            writes,
            [(dir.path().join("lore/creature_types/dragons.md"), "# Drakar\nVarelsetyp: Drake\n\nNy text.\n".into())]
        );
    }

    #[test]
    fn asks_to_add_creature_types_to_pages_that_lack_them() {
        let (dir, context) = dragon_set();
        let pages = lore::pages(dir.path());
        // Every creature-type page has its line.
        assert!(creature_types_request(dir.path(), &pages, &context.cards, &context.set.locale.dict).is_none());
        std::fs::write(dir.path().join("lore/creature_types/dragons.md"), "# Drakar\n\nGamla.\n").unwrap();
        let pages = lore::pages(dir.path());
        let (message, files) =
            creature_types_request(dir.path(), &pages, &context.cards, &context.set.locale.dict).unwrap();
        assert_eq!(files, ["lore/creature_types/dragons.md"]);
        assert!(message.contains("- @lore/creature_types/dragons.md (names Dragon)\n"), "{message}");
        assert!(message.contains("`Creature type: <English subtype>`"), "{message}");
        assert!(message.contains("- Dragon = Drake: 1\n"), "{message}");
    }
}
