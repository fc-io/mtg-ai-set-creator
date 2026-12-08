# Lore

A set has a world: its plane, factions, characters, places and the story
its cards tell. The `lore/` folder is where you write about it, alone or
with the agent. It holds free-form Markdown; the app reads it to link
pages and cards, and the agent reads it when it designs cards or writes
flavor text.

## The folder

Every new set gets `lore/` with a `README.md` explaining it
(`card::lore::README`; New Set…, `init`). A set made before has none until
you add a page (New Lore Page… makes the folder). Nothing in it is
required and any layout works, subfolders too. A layout that works well:

```
lore/
├── README.md
├── world.md          # the plane, its history, what makes it different
├── factions/*.md     # a page per faction, guild or tribe
├── characters/*.md   # a page per character
├── places/*.md       # a page per place
├── timeline.md       # what happened when
└── story.md          # the set's storyline, beat by beat
```

A page's **id** is its path inside `lore/` without `.md`:
`characters/keiga`. Moving a page or folder in the file tree (drag and
drop, Rename… on a folder) changes the id, and the cards' `lore` entries
follow ([card-format.md](card-format.md#subfolders)). Its **title** is its first `# ` heading (else the file
name, `keiga` → "Keiga"). A line `Also known as: The Tide Star, Keiga`
gives it other names.

A line `Agent: always` in the page's head (before its first `## `
section; any case, Swedish `Agenten: alltid` too, `**Agent:** always`
works) has the agent read the page in full with every request
([The agent and lore](#the-agent-and-lore)): for the set's own rules,
such as which words the cards use in its language. The Preview leaves the
line out and shows a badge **Always read by the agent** under the title
instead; **Lore: Always Read by the Agent (Toggle)** in the palette, or
**Always read by the agent** in the page's sidebar, adds the line under
the title or removes it (`card::lore::set_always`), changing nothing
else.

## Lore tabs

A `.md` file opens in a tab with **Edit**, **Preview** and **History**
(`⌘E` switches Edit and Preview). It opens on Preview, or on Edit when the
file is empty, and saves itself like every other file. Preview renders the
Markdown (`card::markdown`): headings, paragraphs, bullet and numbered
lists (nested by indent), quotes, rules, fenced code, **bold**, *italic*,
`code`, links and images. A link to another file of the set
(`[Keiga](characters/keiga.md)`, a page id, or a path from the set) opens
it in a tab; a web link opens the browser. An image (`![Map](map.png)`
alone on a line) is a file relative to the page, or to the set
(`card art/keiga.png`), and follows the file as it changes.

A lore page's Preview has a sidebar (`⌘⇧K` toggles it, as on cards):

- **Cards that reference this**: every card that links the page in its
  `lore` field (*linked*), then every card whose name, rules text or
  flavor text, on any face, names the page by its title, its title before
  a comma ("Keiga" for "Keiga, the Tide Star"), its file name or one of
  its other names, as whole words (*mentions*). Click one to open it.
- **Agent**: the page's quick actions (below), and **Always read by the
  agent** (*on* / *off*), which toggles the page's `Agent: always` line.

## New Lore Page…

**Set ▸ New Lore Page…**, the **+** on `lore/` in the file tree (or its
right-click menu) and the palette's "Set: New Lore Page…" ask for a
template: **Character** (`characters/`), **Faction** (`factions/`),
**Place** (`places/`), **Event** (`events/`) or **Blank** (`lore/`). The
page is written as `new-character.md` (numbered past any there), opened in
Edit, and the tree shows it; rename it with the tree's ✎. Lore pages can
be renamed and moved to the archive from the tree like other files; a
rename doesn't change the cards that link the old id.

## Cards and lore

A card links pages with an optional `lore` field
([card-format.md](card-format.md)):

```toml
lore = ["characters/keiga", "places/kamigawa"]
```

(also `lore = "world"`; `lore/` and `.md` may be written too). The card's
sidebar has a **Lore** section listing the pages it links (click to open)
and two agent actions: **Write flavor text from the lore** and **Link to
lore**.

Lint (info) `lore-speaker-missing`: the card's flavor text quotes someone
(its last line is `—Name`, or `—Name, title`, a proper name) and no lore
page is about them (none of the page's names holds the speaker's name or
the other way round). It shows only once the set has a `lore/` folder.

## The agent and lore

Every message to the agent carries, near the top (after `set.toml` and
`goals.toml`, before the cards), the pages marked `Agent: always`, in
full under "# The set's own rules (lore pages marked 'Agent: always'):
follow them when writing, translating and naming cards and pages"
(`card::lore::always_section`): by id, up to 8,000 characters in all
(`ALWAYS_CHARS`; a page past it is cut, with the note below, and can't be
rewritten). The open page goes as the open page instead, and a marked
page isn't repeated as a linked one nor counted in their budget. The
system prompt explains the line, so the agent can suggest it for a page
of rules and keeps it when it rewrites such a page.

Every message also carries a compact digest of the lore
(`card::lore::digest`): a line per page, `id: title — first line` (with
"(always read)" after a marked page's title; marked pages first, so the
cap never drops them), at most 4,000 characters
(then "… and N more pages"), and in full (`card::lore::in_full`):

- the open lore page, as its editor has it, up to 100,000 characters
  (`OPEN_PAGE_CHARS`, as many as a file referenced with `@`,
  [agent.md](agent.md#referencing-files)): it is what "this page"
  means, and the quick actions below rewrite it whole;
- the pages linked to the open card, up to 6,000 characters each and
  12,000 in all (`PAGE_CHARS`, `FULL_CHARS`). They come with every
  message about the card without being asked for, so they stay short;
  reference a page with `@` to send it whole.

A page cut there ends with a note saying how much of it is there. Two
actions write pages ([agent.md](agent.md#the-protocol)):

```json
{"type": "create_lore", "path": "characters/keiga.md", "markdown": "# Keiga, the Tide Star\n…"}
{"type": "update_lore", "path": "world.md", "markdown": "<the whole new page>"}
```

The path must be a Markdown file inside `lore/` (`characters/keiga`,
`characters/keiga.md` and `lore/characters/keiga.md` are the same;
anything with `..`, an absolute path, a hidden part or another extension
is refused, `card::lore::checked_path`); `create_lore` only makes a page
that doesn't exist. `update_lore` is refused, with an error in the chat
("the agent saw only the first 100000 of the page's 120000 characters…"),
for a page the request carried only part of (referenced with `@` and cut
or left out, or cut as a page in full) and nowhere whole, and for a page
longer than any request carries whole (100,000 characters), since
rewriting it would drop what the agent never saw: split such a page into
smaller ones. A page the request didn't carry at all and short enough
to have been can still be rewritten, as Draft Lore does with the pages
it fills in; the review list shows the lines that go. A page an answer
writes is at most 100,000 characters too, so the agent can read back
whole whatever it writes. With Settings ▸ Agent
▸ Agent changes on **Review first** (the default), each page waits in the
review list under the answer as its own item, ¶ and its title, with its
changed lines (`+ line` / `− line`, the first eight; a new page's first
lines), to Accept or Reject ([agent.md](agent.md#reviewing-changes)).
Written (accepted, or at once with **Apply directly**), each page is a chip
(*Created* with its line count, *Updated* with `+12 −3 lines`), the first
one written opens, and **Undo this reply** takes them back (a created page
goes to the archive). The agent links cards with `set_fields` and a JSON
array: `{"lore": ["characters/keiga"]}`.

Quick actions:

| Where | Action | What it asks |
| --- | --- | --- |
| A lore page's sidebar, palette "Lore: …" | Expand this page | Fill in the page, keeping what it says |
| | Suggest related characters/places | Ideas, with pages for the best two or three, linked from this page |
| | Check consistency with the cards | What contradicts the page or should mention it |
| Set ▸ Draft Lore from the Cards (Agent) | Draft the set's lore | `world.md`, factions, characters, places and `story.md` from the cards' names, types, flavor and art prompts, and links on the cards |
| A card's sidebar, palette "Agent: …" | Write flavor text from the lore | A quote or line drawn from the lore, and a link to its page |
| | Link to lore | The card's `lore` field, with short pages for what has none |

## Search

The file tree's search matches lore pages by their name and their text;
`lore:` keeps it to `lore/` (`lore: dragon`).

## Code

`card::lore` (pages, ids, titles and names, checked paths, references,
the lint, the digest, templates, the README), `card::markdown` (the
Preview's reader), `app::card_tab::lore` and `card_tab::markdown_view`
(the tab), `app::agent::lore` (the prompt's lore, the actions, the
quick-action prompts), `app::workspace::lore` (New Lore Page…, the
actions, writing pages).
