# The set's own checks

A set can have rules of its own, beside the built-in lints
([set-format.md](set-format.md#lints)): "no hexproof at common", "every
creature has a creature type from the lore", "common rules text stays
under 180 characters". They are `[[check]]` tables in `checks.toml`, at
the set's root, and run as lints on every card:

- the card tab lists them with the other lints, Cards badges the cards
  that have them and Issues groups them by their id
  ([features.md](features.md#issues-i));
- the agent sees them: the request lists the set's checks, its lints for
  the open card include theirs, and when an answer brings a new problem
  of one, the check of its changes asks the agent to fix it
  ([agent.md](agent.md#the-sets-own-checks));
- they follow the file live: save `checks.toml` (in the app, another
  editor or by the agent) and every card is checked again.

The checks are declarative on purpose: each picks cards and says what
they must or mustn't have, with no scripting.

```toml
# The set's own checks, run as lints on every card (docs/checks.md).

[[check]]
id = "no-hexproof-at-common"
severity = "warning"                  # error, warning or suggestion
message = "No hexproof at common"
fix = "Use ward {1}, or make it uncommon."
rarity = "common"
forbid_words = ["hexproof", "shroud"]

[[check]]
id = "lore-creature-types"
message = "Creatures use the set's creature types"
type = "creature"
lore_creature_type = true

[[check]]
id = "short-commons"
severity = "suggestion"
message = "Common rules text stays short"
rarity = "common"
max_rules_length = 180

[[check]]
id = "cheap-green"
message = "Green commons cost 5 or less"
rarity = "common"
color = "G"
max_mana_value = 5

[[check]]
id = "quoted-flavor"
severity = "suggestion"
message = "Flavor text is a quote"
rarity = ["rare", "mythic"]
field = "flavor_text"
matches = '^“.+”'
```

A card that fails a check gets a lint with the check's id, severity and
message, followed by what is wrong and the fix hint: `No hexproof at
common: uses “hexproof”. Fix: Use ward {1}, or make it uncommon.` A
check's lint has no one-click fix; Issues' ✦ Fix all of this kind asks
the agent ([agent.md](agent.md#fix-all-lints-of-a-kind)).

## A check's fields

| Key | What |
| --- | --- |
| `id` | Required. Its lint's id: kebab-case (`a-z`, `0-9`, `-`), once per file. Pick one that isn't a built-in lint's |
| `severity` | `error`, `warning` (the default) or `suggestion` (`warn` and `info` work too). The agent's check of its changes counts errors and warnings, as for the built-in lints |
| `message` | Required. What is wrong, short |
| `fix` | Optional. How to fix it, added to the message after "Fix:" |

**Which cards**: each is optional, a word or a list; a card must match
every one given.

| Key | Matches |
| --- | --- |
| `rarity` | `common`, `uncommon`, `rare`, `mythic`, `special`: any of them |
| `color` | `W`, `U`, `B`, `R`, `G`, `C` (colorless) or `M` (multicolor), or the color's name: a card of any of them, by [its colors](card-format.md#a-cards-colors) (both halves of a split card or an adventure). A white-blue card is `W`, `U` and `M` |
| `type` | Words of the type line, any case, as whole words (`creature`, `Elf`, `Legendary`): a face with any of them |

**What it checks**: at least one. A check with several gives a lint for
each one the card fails.

| Key | The card fails when |
| --- | --- |
| `forbid_words` | Its rules text uses one of these words or phrases (any case, whole words), outside reminder text in parentheses |
| `require_fields` | One of these fields is empty (on the front): `name`, `mana_cost`, `type_line`, `rarity`, `rules_text`, `flavor_text`, `art_prompt`, `artist`, `power`, `toughness`, `loyalty`, `defense` |
| `max_rules_length` | A face's rules text has more characters than this (`<i>` tags not counted) |
| `min_mana_value`, `max_mana_value` | Its mana value is under or over this |
| `require_reminder` | A line of its rules text uses one of these keywords without reminder text in parentheses, unless the app draws it (a set keyword with a reminder and `auto_reminder`, on a card without `auto_reminder = false`; [keywords.md](keywords.md)) |
| `lore_creature_type = true` | A creature face has none of the creature types of the lore's creature-type pages ([lore.md](lore.md)) among its subtypes; the lint names the lore's types |
| `field` + `matches` | The field (one of `require_fields`' list; `rules_text` when left out) doesn't match the regular expression ([Rust's syntax](https://docs.rs/regex/latest/regex/#syntax); `(?i)` for any case) |
| `field` + `not_matches` | The field matches it; the lint quotes what matched |

Conditions on the card's fields (`require_fields`, the mana value) look
at the front; those on its text at each face, a later face's lint
starting with its name ("Bat Form: No flying: uses “flying”."), the type
selector reading that face's type line.

## Mistakes in the file

A `checks.toml` that doesn't parse runs no checks; a check that is wrong
(a key it doesn't know, a pattern that isn't a regular expression, no
id, an id used twice, nothing to check) is left out and the others run.
Either way Issues shows one error, `checks-file`, on `checks.toml`:
"checks.toml has a mistake (the others run): check bad-regex: the pattern
"(" isn't a valid regular expression: …". The app never stops over it.

## The agent writes checks

"Add a check that commons have no hexproof" works through the agent, as
keywords do: it answers with a `set_check` action (the check's keys, as
in the file), which adds the check or replaces the one with that id, or
`remove_check` with an id. The change is a row of the answer's list
("Checks: checks.toml", with "Add no-hexproof-at-common: …"), written
with the answer and undone with it; the file keeps its comments and the
other checks. A check that is wrong isn't written: the answer gets the
error instead ([agent.md](agent.md#the-sets-own-checks)).

Code: `card::checks` (the format, parsing and running), the agent's
`agent/custom_checks.rs`.
