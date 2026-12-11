# Lore

This folder holds the set's lore: Markdown pages about its world, written by you or with the agent. Nothing here is required, any layout works and subfolders are fine. A layout that works well:

- `world.md`: the plane, its history and what makes it different
- `factions/`, `characters/`, `places/`: one page per faction, character or place
- [creature types/](creature%20types/): one page per creature type (see below)
- `timeline.md`, `story.md`: what happened when, and the set's storyline beat by beat

## What the app picks up

- **The title.** A page's first `# Heading` is its title.
- **Other names.** A line `Also known as: A, B` under the title gives the page more names. A card that names the page (by its title or one of these) in its name, rules or flavor text shows up on the page.
- **Always read.** A line `Agent: always` under the title has the agent read the page in full with every request: the set's own rules, such as a wording guide (`sprakbruk.md`) or naming conventions. Keep these pages short. A wording page is the prose side of the set's dictionary, `locales/<lang>.toml` (`locales/sv.toml`): the words the app and the agent use for Magic's terms (type lines, keywords, reminder text, the glossary); the agent records a page's word choices there too.
- **Creature types.** Each page in [creature types/](creature%20types/) describes one creature type: what it looks like, how it behaves, how to draw it. A line `Creature type: Dragon` under the title names the type as cards write it on their type line, in English (several: `Creature type: Dragon, Drake`); without it the page's title or file name is used. The cards of that type are listed on the page by themselves, and the agent follows the page when it makes such a card and writes its art prompt. A page elsewhere becomes a creature-type page with the same line.
- **Links from cards.** A card links pages with `lore = ["characters/keiga"]` (the path inside `lore/`, without `.md`). A page lists the cards that link to it, name it or are of its creature type.

## The agent

The agent gets a short list of every page and, in full, the pages for the card it is working on. It writes new pages where the layout above puts them (`characters/`, `places/`, a new creature type in `creature types/`, …) and keeps the lines above when it rewrites a page. Set ▸ New Lore Page… and Set ▸ New Creature Type… start a page from a template.
