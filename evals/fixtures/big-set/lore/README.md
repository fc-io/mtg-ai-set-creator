# Lore

This folder holds the set's lore: Markdown pages about its world, written by you or with the agent. Nothing here is required and any layout works; subfolders are fine. A layout that works well:

- `world.md`: the plane, its history and what makes it different
- `factions/*.md`: one page per faction, guild or tribe
- `characters/*.md`: one page per character
- `places/*.md`: one page per place
- `timeline.md`: what happened when
- `story.md`: the set's storyline, beat by beat

A page's first `# Heading` is its title. A line `Also known as: A, B` gives it other names. Cards link to pages with `lore = ["characters/keiga"]` (the path inside `lore/`, without `.md`); a page lists the cards that link to it or mention one of its names. Use Set ▸ New Lore Page… for a page from a template.