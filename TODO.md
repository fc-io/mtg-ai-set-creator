# TODO

The project's roadmap. Keep it current: when you start something, move it
to "Now"; when it lands, delete it here (the commit log is the record) or
note what's left of it.

## Now

- **Set design tools**: set targets in `set.toml` (size, rarities, colours,
  curve, creature share, archetypes), a rules-text linter, target-vs-actual
  and a colour × rarity skeleton in the overview, lints on the card tab
  with one-click fixes, and lint results and target gaps in the agent's
  prompt.
- **AI art + undo/safety**: generating art from `art_prompt`, undoing the
  agent's changes through git, hardening the agent's actions.
- **Replaceable card parts**: a project `assets/` folder whose images
  replace the renderer's frame parts, set up when a project is created.
- **Pick order + printing**: a `pickorder.toml` at the set root and
  print/PDF export (in progress, separate worker).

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
- Agent thread persistence across launches.
- An agent diff preview before changes are written.
- Replace the real sample cards with original ones before distributing.
- UX rough edges:
  - "saved" shown on open, before anything was edited;
  - Counterspell always opens at startup (the first file), not the last
    open tab;
  - the card fills only half the pane at 100%;
  - raw `{2}{G}` in agent replies instead of mana symbols;
  - the overview's Types box wraps onto a row of its own;
  - the black dot in the overview's colour legend is invisible on the
    dark theme;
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
