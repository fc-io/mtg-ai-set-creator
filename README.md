# mtg-ai-set-creator

A native Rust/GPUI prototype for designing Magic: The Gathering sets with
AI. Each set is a folder; every file in `cards/` is one card as TOML.

- **Project panel** (left): the set folder — `cards/`, `art/`, `set.toml`.
- **Card tabs** (centre): one card per tab, shown as a printed card
  (frame in the card's colour, mana symbols, art, type line with a
  rarity-coloured set symbol, rules and flavor text, P/T or loyalty), or
  as its TOML in an editor (`⌘E` toggles). Edits save themselves and the
  preview follows as you type.
- **Agent panel** (right): a chat that creates and edits cards. For now a
  stub that understands simple sentences ("create a red creature named
  Ember Hound with haste, 3/2", "make it blue", "add flying"); a real LLM
  plugs in behind the `AgentBackend` trait.
- Changes made outside the app (another editor, git) show up live.

```bash
script/run                  # build and open the sample set
script/run path/to/my-set   # open another set folder
```

Shortcuts: `⌘B` project panel, `⌘R` agent panel, `⌘E` preview/TOML,
`⌘⇧A` focus the agent, `⌘N` new card, `⌘O` open folder, `⌘W` close tab.

- Card format: [docs/card-format.md](docs/card-format.md)
- Development: [docs/development.md](docs/development.md)
- Agent/contributor rules: [AGENTS.md](AGENTS.md)

Sample cards use their real Oracle text for illustration; all art in the
repo is generated placeholder art. Magic: The Gathering is a trademark of
Wizards of the Coast; this project is unofficial and not affiliated.
