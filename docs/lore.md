# Lore

> The [AI agent](agent.md) can do this for you: ask it to "draft the
> set's lore from the cards", "add a creature type for trolls based on a
> particular story or myth", "expand this page" or "check this page
> against the cards", and it writes the pages and connects each card to
> the pages about it, so the card shows them and the agent uses them when
> it writes that card. The rest of this page is for when you want to do it
> by hand.

A set has a world: its plane, factions, characters, places and the story
its cards tell. The `lore/` folder is where you write about it, alone or
with the agent. It holds free-form Markdown; the app reads it to link
pages and cards, and the agent reads it when it designs cards or writes
flavor text.

## The folder

Every new set gets `lore/` with a `README.md` explaining it and an empty
`creature types/` (`card::lore::README`, written from
`crates/card/src/lore_readme.md`; New Set…, `init`): the layout, and what
the app picks up from a page (the title, `Also known as:`, `Agent:
always`, creature types, cards' links). A set keeps its own README; the
app never rewrites it. A set made before has none until
you add a page (New Lore Page… makes the folder). Nothing in it is
required and any layout works, subfolders too. A layout that works well:

```
lore/
├── README.md
├── world.md          # the plane, its history, what makes it different
├── factions/*.md     # a page per faction, guild or tribe
├── characters/*.md   # a page per character
├── places/*.md       # a page per place
├── creature types/   # a page per creature type (below)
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

## Creature types

Each page in **`lore/creature types/`** (`card::folders::CREATURE_TYPES_DIR`,
subfolders too) describes one creature type: how it looks, how it
behaves, how to draw it. A line in the page's head names the type as
cards write it on their type line, in English:

```markdown
# Drakar
Creature type: Dragon
```

Several types: `Creature types: Dragon, Drake`; Swedish `Varelsetyp:` and
`Gubbtyp:` work too, as does `**Creature type:** Dragon`, with the same
head rules as `Agent: always` (`card::lore::creature_type_line`). A word in
the set's language is read through its dictionary
([languages.md](languages.md)): `Creature type: Drake` in a Swedish set
is Dragon (Drake = Dragon there, before the English Drake, which the
Swedish set calls Drakling). A page in the folder without the line goes
by its title (its file name when the title is longer than two words),
singular and through the dictionary: `Drakar` or `dragons.md` → Dragon
(`card::lore::type_from_name`). A page elsewhere is a creature-type page
only with the line.

A card is **of the type** when any face's English type line has the word,
as a whole word, any case (`card::lore::is_of_type`). Then:

- the page's Preview shows a badge **Creature type: Dragon** under the
  title (the line itself is left out, as `Agent: always` is) and, below
  the text, **Cards of this type (n)**: the cards' names in the set's
  language with their mana costs, a click opening one, following the
  cards as they change (`card::lore::cards_of_type`);
- the page's **Cards that reference this** lists them *by type*, and the
  card's sidebar **Lore** lists the page *by type*, without a `lore`
  field (`Reference::ByType`, `card::lore::by_type`);
- the agent gets the page in full with a request about the card
  ([below](#the-agent-and-lore)).

**Set ▸ New Creature Type…** (the palette, or **+** on `lore/` or on
`lore/creature types/` in the file tree) asks for the type's name (“Troll”) and writes
`lore/creature types/troll.md` (numbered past a page there): `# Troll`,
`Creature type: Troll` (in a non-English set the English word through the
dictionary, `Vätte` → Goblin, else the name as typed) and sections to fill
in, **Look**, **Behavior**, **Art direction** and **Example cards**
(`card::lore::new_type_page`), then opens it in Edit.

A set made before the folder had a name keeps its pages in
`lore/creature_types/` (or `creature-types`, `Creature Types`,
`varelsetyper`, `gubbtyper`): opening it moves that folder to
`lore/creature types/`, cards' `lore` links following, in a history commit
of its own, "Move the creature types to lore/creature types/"
(`card::lore::migrate_type_folder`; not when `creature types/` exists
too). **Lore: Add Creature Types to Pages…** in the palette asks the agent
to add the `Creature type:` line to the pages in the folder without one,
and to pages elsewhere whose title or file name names one of the set's
creature subtypes (English or the set's word, singular or plural), up to
20 a time, carried whole: it lists them with `@` and the set's creature
subtypes with their counts (`agent::lore::creature_types_request`). The
answer applies at once like any other, with **Undo this reply**.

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
  its other names, as whole words (*mentions*); on a creature-type page
  the cards of its type come between (*by type*). Click one to open it.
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

Every folder under `lore/`, at any depth (`characters/`, `places/`, a
folder of your own), has a **+** in the tree with **New Lore Page…** and
**New Folder…**; on `lore/creature types/` it has New Creature Type…
first, then New Lore Page…. New Lore Page… in a folder (from its **+** or
its right-click menu) asks for a template, the folder's own first
(Character in `characters/`, else Blank), then the page's name, and writes
`<folder>/<name>.md` (`Sun King` → `sun-king.md`, numbered past a page
there) headed `# Sun King`, and opens it in Edit.

Right-click menus, as cards':

- a lore page: **New Lore Page…** (in its folder), **Duplicate**,
  **Rename…** (in place, as `F2`), **Move to Archive**, Copy Path and Copy
  Relative Path. Duplicate (also the ⧉ on hover) writes
  `<name>-copy.md` beside it (numbered past one there) with the title
  `# <Title> Copy` and every other line kept, `Creature type:` and
  `Agent: always` too, so a copied creature-type page describes the same
  type until you change its line; the copy opens.
- a folder under `lore/`: what its **+** has, **New Folder…**,
  **Rename…** and **Move to Archive** (its pages as one archive entry);
  `lore/` itself has no Rename or Move to Archive.

Like a new card or a duplicated card, a new or duplicated page goes into
the set's history with the next burst of changes, and can be moved to the
archive and restored from there.

## Cards and lore

A card links pages with an optional `lore` field
([card-format.md](card-format.md)):

```toml
lore = ["characters/keiga", "places/kamigawa"]
```

(also `lore = "world"`; `lore/` and `.md` may be written too). The card's
sidebar has a **Lore** section listing the pages it links, then the
creature-type pages for its type marked *by type* (click to open), and
two agent actions: **Write flavor text from the lore** and **Link to
lore**.

Lint (info) `lore-speaker-missing`: the card's flavor text quotes someone
(its last line is `—Name`, or `—Name, title`, a proper name) and no lore
page is about them (none of the page's names holds the speaker's name or
the other way round). It shows only once the set has a `lore/` folder.

## The agent and lore

A card's name and art from the lore start from what the card does: the
agent reads its rules text, type, stats and keywords, then picks the
moment in the lore that shows that happening (a card that gives another
creature power: someone is handed a sword), not the most famous or first
scene. It names the card after that moment, keeps the art prompt to it and
says in a line which moment it chose and why. The rule (`LORE_RULE` in
`agent/prompt.rs`) is in the agent's instructions; the requests that write
a name or an art prompt (Suggest name, Suggest art prompt, Art prompt +
art, Suggest text for missing fields, Write missing art prompts first)
carry their part of it, with what kinds of effects look like in a story.
**Write flavor text from the lore** picks its part of the lore the same way.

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

The system prompt also explains `lore/creature types/` and the
`Creature type:` line: a new creature takes its type from those pages when
one fits and follows its page, and a new creature type gets a page there
with the line. `update_lore` keeps a page's `Creature type:` lines: an
answer that leaves them all out of a rewrite gets them back under the
title (`card::lore::keep_type_lines`).

Every message also carries a compact digest of the lore
(`card::lore::digest`): a line per page, `id: title — first line` (with
"(always read)" after a marked page's title and "(Creature type: Drake =
Dragon)" after a creature-type page's, "(…, from its name)" for one in
the folder without the line; marked pages first, then creature-type
pages, so the cap never drops them), at most 4,000 characters
(then "… and N more pages"). When there are creature-type pages, a note
above the list says "Lore pages marked 'Creature type: X' describe that
creature type: follow them (look, behavior, art direction) when writing
a card of that type and its art_prompt", and that a new creature takes
its type from them (`card::lore::TYPE_NOTE`): the agent can't know a new
card's type in advance, so it picks from the list. Then in full
(`card::lore::in_full`):

- the open lore page, as its editor has it, up to 100,000 characters
  (`OPEN_PAGE_CHARS`, as many as a file referenced with `@`,
  [agent.md](agent.md#referencing-files)): it is what "this page"
  means, and the quick actions below rewrite it whole;
- the pages linked to the open card and to the cards referenced with
  `@`, then the creature-type pages for those cards' types, each once
  and none marked `Agent: always` (which come above), up to 6,000
  characters each and 12,000 in all (`PAGE_CHARS`, `FULL_CHARS`). Only
  those few cards are matched, so a big set costs nothing more. They come with every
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
it fills in; the answer's changes show the lines that went. A page an answer
writes is at most 100,000 characters too, so the agent can read back
whole whatever it writes. Each page is written at once and is a row of
the answer's changes, ¶ and its title, whose click shows its changed
lines (`+ line` / `− line`, the first eight; a new page's first lines)
([agent.md](agent.md#applied-changes)). The first one written opens,
and **Undo this reply** takes them back (a created page goes to the
archive). The agent links cards with `set_fields` and a JSON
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
the lint, the digest, templates, the README; creature types, their
matching, the folder's migration and New Creature Type's page in
`lore_types.rs`), `card::markdown` (the
Preview's reader), `app::card_tab::lore` and `card_tab::markdown_view`
(the tab), `app::agent::lore` (the prompt's lore, the actions, the
quick-action prompts, Add Creature Types to Pages…'s request),
`app::workspace::lore` (New Lore Page…, New Creature Type…, the
migration on opening, the actions, writing pages).
