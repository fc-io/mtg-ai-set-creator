# TODO

The project's roadmap. Keep it current: when you start something, move it
to "Now"; when it lands, delete it here (the commit log is the record) or
note what's left of it.

## Now

- **Replaceable card parts**: a project `assets/` folder whose images
  replace the renderer's frame parts, set up when a project is created.

## Later

- More card types through a `faces` model: tokens first, then saga,
  adventure, DFC/MDFC, split and battle.
- Scryfall comparison for balance checks (similar real cards at the same
  cost and rarity).
- A `.app` bundle and macOS CI.
- A settings panel (agent backend, model, art generator).
- A command palette.
- Overview filters (colour, rarity, type, lints) and a virtualised grid for
  large sets.
- Set design follow-ups: per-archetype common targets (not only a count),
  a lint for colour-pie breaks, the keyword order beyond the common
  evergreen pairs, and "Fill skeleton gaps" in rounds past five cards.
- Printing follow-ups: call `card::pickorder::create` from project
  creation ("New Set"/`init`) once that lands; use the pick order in a
  booster/draft tool if one comes; a 2-up/4-up or poker-size option; CMYK
  or an ICC profile for print shops.
- Art follow-ups: try the OpenAI and fal.ai backends with real keys (only
  the placeholder backend has been run for real; `docs/art.md`); "Generate
  art for every card without art" as one batch; show a version's prompt
  and backend (a manifest in `.mtg/`); per-backend options in the settings
  panel.
- History follow-ups: generated PNGs make `.mtg/history.git` grow (a
  `git gc` now and then, or leave `art/` out); undoing an agent reply
  leaves the placeholder art of the cards it created and the art versions
  it generated; a history view for `set.toml` and the whole set, not only
  per card.
- Agent thread persistence across launches.
- An agent diff preview before changes are written.
- Replace the real sample cards with original ones before distributing.
- UX rough edges:
  - "saved" shown on open, before anything was edited;
  - Counterspell always opens at startup (the first file), not the last
    open tab;
  - the card fills only half the pane at 100%;
  - overlay labels overlap in the layout overlay;
  - small `{T}`/`{C}` symbols on Sol Ring;
  - flavor-text attribution (`—Name`) not right-aligned.

## Not doing (for now)

- Playtesting (booster/sealed generator, draft simulator, bot drafting):
  a game engine's worth of work; export to Cockatrice covers playing.
- Real-time collaboration/sync: a set is plain files, so git is enough.
- Linux/Windows support: GPUI could, but nobody tests there yet.
- Using WotC frame assets or Scryfall images on custom cards: we draw our
  own frames so sets stay shareable without copyright trouble.
