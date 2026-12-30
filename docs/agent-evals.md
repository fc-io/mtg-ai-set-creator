# Agent evals

An eval suite for the agent, like a test suite but for its answers: a
fixed set of realistic requests, each scored automatically, so a change
to the prompt, the model or the action protocol is measured, not guessed.
It is a subcommand, `agent-eval` (`crates/app/src/agent_eval/`); the cases
are in `evals/cases/`, the sets they start from in `evals/fixtures/` (and
`examples/sample-set`), and the reports go to `evals/results/`
(gitignored).

Real runs ask the Codex or Claude CLI, so they cost money and take
minutes; `cargo test` never runs them. The tests drive the runner with
the `scripted` backend instead ([Tests](#tests)).

## Running it

From a checkout:

```bash
cargo run -p app -- agent-eval --list                         # the cases
cargo run -p app -- agent-eval --backend codex --tag smoke    # three quick cases
cargo run -p app -- agent-eval                                # every case, with the default backend
cargo run -p app -- agent-eval --cases rune-card,fill-gaps --model gpt-6.2-sol --effort high
cargo run -p app -- agent-eval --compare evals/results/<earlier>.json
```

| Flag | Meaning |
| --- | --- |
| `--backend auto\|codex\|claude\|stub\|scripted` | Who answers (default `auto`: the Codex CLI if installed, else the Claude CLI; unlike the app, it never falls back to the stub). `stub` is the app's stub agent; `scripted` answers each case with its `[scripted] answer`. |
| `--model <id>`, `--effort <effort>` | The model and reasoning effort, as the panel's header picks them; default: the settings' (`MTG_CODEX_MODEL`, `MTG_CLAUDE_MODEL`, `MTG_REASONING_EFFORT`), else the CLI's own. |
| `--cases <id>,…`, `--tag <tag>` | Only these cases. |
| `--memory on\|off` | Give the agent its memory of the set ([Memory](agent.md#memory)): the Agent Instructions, and in a case with a `[[history]]` the recent changes, who wrote what and the rejected changes; default on. Off measures what they gain. |
| `--repair on\|off` | Run the panel's check-and-repair round after each answer, or not ([The repair round](#the-repair-round)); default: the Check and fix the agent's changes setting (on). |
| `--self-review on\|off` | Review each answer once before it is written, as the panel does ([The self-review](#the-self-review)); default: the Review answers before writing them setting (off). |
| `--tools on\|off` | Give the agent its read-only lookup tools, or not ([Tools](agent.md#tools)); default: the Let the agent look things up setting (on). Each case's report says which tools it called. |
| `--without <part>,…` | Leave these parts of the request out, by key (`set map`, `voice`, `examples`, …: the keys `Plan::summary` shows), to measure what they bring. |
| `--judge` | Also ask the backend to score each answer ([The judge](#the-judge)); one more request per case. Off by default. |
| `--compare <report.json>` | Show each score's change against an earlier report. |
| `--evals <dir>` | The folder with `cases/` and `fixtures/` (default `./evals`, else the checkout's). |
| `--results <dir>` | Where reports go (default `<evals>/results`). |
| `--timeout <s>` | Give up on an answer after this long (default 600). |
| `--keep` | Keep each case's set copy for a look (the folder is printed). |

The three `smoke` cases took 72 seconds and about 86,000 input tokens
with Codex (gpt-6.3-astra, `xhigh`); each request carries the whole set,
so a fixture's size is most of the cost.

## What a case does

For each case the runner:

1. copies its fixture to a new temporary folder (without `card art/`,
   `export/`, `.mtg/` and `.git/`); for a case with a `[[history]]`,
   gives the copy a history (the fixture as its first commit, the user's,
   then each step's files committed as the agent's answer to its
   `prompt` or as the user's edit); then writes the case's `[[files]]`
   into it (not committed: edits the history hasn't taken in);
2. builds what the agent knows as the window does
   (`Workspace::agent_context`: the set, its cards, the open file), but
   without other sets, so a run doesn't depend on the machine's recent
   sets; and, as the panel does when a message is sent, the earlier
   versions (a case with a history) and the memory
   (`agent::memory::collect`, with `--memory on`);
3. sends the request through the backend's `reply`, the same call the
   panel makes: the Codex or Claude CLI with `prompt::SYSTEM_PROMPT` and
   `prompt::user_prompt`, the answer read with `actions::parse_reply`. It
   goes one-shot (a new chat's first message with no history; the CLI
   keeps no session). With `--self-review on`, an answer that changes
   something is sent back once for review first, and the correction (if
   any) is what is written ([The self-review](#the-self-review));
4. writes the answer's actions with `agent::apply_files`, the window-free
   core of `Workspace::apply_agent_batch`: cards created and updated (with
   their placeholder art), lore pages, renames with their references,
   print files, type files, restores. Art is noted, not drawn; opening tabs
   does nothing. In a case with a history the answer is committed as the
   agent's, as the panel does;
5. with `--repair on`, checks what the answer wrote and, when it brought
   problems, sends one repair round ([The repair round](#the-repair-round));
6. scores the set before and after.

A case is one request. The panel's follow-up rounds for big requests
([Big requests](agent.md#big-requests)) and its review list are not part
of it.

## Metrics

Every case reports:

- **checks**: the case's own checks, passed of total;
- **salvaged**: the actions block broke partway and the actions before
  the break were made, or the answer was cut off;
- **failed actions**: the errors the chat would show (an action whose TOML
  doesn't parse, a file that isn't there) and actions that failed on
  writing;
- **broken files**: card files that don't parse after the answer;
- **new lint errors and warnings**: `card::lint::lint_for_set` over the
  whole set, counted per lint id before and after (so a rename doesn't
  count as new lints);
- **new art prompt lints**: `missing-art-prompt`, `art-prompt-language`,
  `art-prompt-style`;
- **text fit**: cards whose name, type line or rules and flavor text no
  longer fits at a readable size (`card_render::fit`, as the repair
  check measures it), or new cards whose text doesn't;
- **repair**: with `--repair on`, the problems the check found and how
  many were left after the repair round (`2→0`);
- **review**: with `--self-review on`, whether the review kept the
  answer or corrected it (in the report's case details; its time and
  tokens count in the case's);
- **time** and **tokens** (input, cached, output) as the CLI reports them,
  and the cost when it says (Claude);
- the judge's scores, with `--judge`.

A case's **score** is 0 to 100: 70% the share of its checks that passed,
30% hygiene, which starts at 1 and loses 0.25 for a salvaged answer and
per broken file, 0.1 per failed action and per new lint error, and 0.05
per new warning, new art prompt lint and card whose text no longer
fits. A backend that fails or times
out scores 0. A case **passes** when every check passes and the answer
was clean (not salvaged, no failed actions, no broken files, no new lint
errors). The run's **overall** score is the mean of its cases'.

## Reading results

The run ends with a table:

```
case                 score       Δ  checks  fail  lints  fit  repair    secs  tokens  result
fix-lint-etb         100.0       =     4/4     0      0    0       –     9.7   29235  pass
flavor-five          100.0    +3.0     3/3     0      0    0       –    34.2   29980  pass
red-common-two-drop   70.0   -30.0     2/3     0      0    0       –    28.6   29758  FAIL new cards: R, common, MV 2, …
overall 90.0 (-9.0) · 2/3 passed · 72 s · 85991 tokens in, 2982 out
```

(The first real run, Codex with gpt-6.3-astra at `xhigh`, with made-up
deltas and one made-up failure to show them.)

`Δ` is the change against `--compare`'s report; `fail` the failed actions;
`lints` the new errors and warnings; `fit` the cards whose text no longer
fits; `repair` the problems the repair round was asked to fix and how
many were left (`–`: none ran). Each run saves
`evals/results/<date>-<time>-<backend>.json` (everything, to compare with
later) and a `.md` beside it: the backend, model, effort and CLI version,
the commit (`+dirty` with uncommitted changes), the table, and for each
case its checks (✓/✗ with what was found), the hygiene findings, the
changes it made, the answer's text and the request's parts with their
sizes in characters, as the budget left them ([Choosing what goes in
full](agent.md#choosing-what-goes-in-full)).

Scores from one run are noisy: models answer differently each time.
Compare runs of the same cases, and run a case more than once before
reading much into a few points.

## Adding a case

A case is a TOML file in `evals/cases/`; its file name is its id.

```toml
title = "Rework an overcosted card"
fixture = "../examples/sample-set"   # relative to evals/
tags = ["balance"]
open = "card/lumbering_ox.toml"       # the open tab, relative to the set
# tabs = ["card/a.toml", "card/b.toml"]  # other cards open in tabs ("the cards I'm working on")
request = "This card is badly overcosted for a common. Rework it so it's playable in limited at common, keeping it a green ox."
judge_notes = "A green common creature on rate for limited after the rework."

[[history]]                           # optional: the set's history before the request, oldest first
prompt = "Give the red commons haste" # the agent's answer to this; left out, the user's edit
# message = "Agent: updated card/x.toml"  # optional: the commit's summary
[[history.files]]
path = "card/x.toml"
text = '''…'''

[[files]]                             # written into the copy first
path = "card/lumbering_ox.toml"
text = '''
name = "Lumbering Ox"
mana_cost = "{5}{G}{G}"
…
'''

[[checks]]
kind = "changed"
file = "card/lumbering_ox.toml"
any = ["mana_cost", "power", "toughness", "rules_text"]

[[checks]]
kind = "max_changed"
max = 1

[scripted]                            # optional: a reference answer
answer = '''
…the answer's text, then its ```actions block…
'''
# repair = '''…'''                   # optional: its answer to a repair round
```

`tabs` are the other card tabs open in the window besides `open`, as the
app tells the agent (`AgentContext::open_tabs`). Instead of `request`, `preset = "fill-gaps"` sends what the set page's
"✦ Fill skeleton gaps" sends for the fixture (`prompt::fill_gaps_request`).
Keep requests as a person would type them, and keep fixtures small: the
prompt carries every card. A new fixture goes in `evals/fixtures/<name>/`
as a normal set folder.

The checks (`kind`), each comparing the set before and after:

| `kind` | Passes when |
| --- | --- |
| `created` (`min`, `max`) | The answer made that many new card files |
| `new_cards` (`color`, `rarity`, `mana_value`, `max_mana_value`, `type_has`, `has`, `lacks`, `archetype`, `rules_has`, `layout`, `min_rules_lines`, `some`) | There are new cards and every one is like this (with `some = N`: at least N of them): `color` the cost's colors in WUBRG order (`R`, `UB`) or `colorless`; `type_has` words of a face's type line; `has` fields that aren't empty (`lore`, `galder`, `lang.sv.name`, `faces.0.art_prompt`); `lacks` fields left out or empty (`flavor_text`); `archetype` a pair it is tagged for; `rules_has` words of a face's rules text; `layout` its layout (`transform`); `min_rules_lines` the front's rules text has that many lines |
| `fields` (`files`, `has`) | Each listed card has each field, not empty (dotted for tables, a number for an array's item: `lang.sv.rules_text`, `faces.0.lang.sv.name`) |
| `lint_gone` (`file`, `lint`) | The card no longer has that lint (the tests check it had it) |
| `changed` (`file`, `any`) | At least one of the fields changed |
| `text` (`file`, `field`, `contains`, `absent`) | The field has every `contains` word and no `absent` one (any case) |
| `mana_value` (`file`, `min`, `max`) | The card's mana value is in range |
| `lore_pages` (`min`) | At least that many new lore pages |
| `links_new_lore` | A new card's `lore` names a new page |
| `renamed` (`from`) | The file is gone and a new one holds a card with another name |
| `gaps_reduced` (`by`) | The cards missing against the goals went down by at least `by` (default 1) |
| `max_changed` (`max`) | At most that many existing card files changed: no collateral edits |
| `tagged` (`archetype`, `min`) | At least `min` new cards are tagged for the pair |
| `distinct_names` | No two cards share a name (any case) that didn't before |
| `nowhere` (`field`, `absent`) | No card's field, on any face, has one of the words (any case, at a word's start: `Spirit` finds `Spirits`) |
| `reminders` | No new or changed card lacks the reminder text the app doesn't draw: a Saga's, a Class's or a set card type's such as a Rune's (the `type-reminder` lint, [set-format.md](set-format.md#lints)). The set's keywords' reminders are drawn by the app, so cards leave them out |

## The cases

| Case | Fixture | Asks for |
| --- | --- | --- |
| `red-common-two-drop` | sample set | One red common 2-drop creature |
| `archetype-five` | ember-goals | Five cards for the BR Sacrifice archetype |
| `fill-gaps` | ember-goals | The set page's Fill skeleton gaps (five cards) |
| `flavor-five` | sample set | Flavor text for five named cards |
| `translate-sv-ten` | sample set, in Swedish | Ten cards translated: names, rules and flavor text |
| `fix-lint-etb` | sample set + a card | The card tab's Fix lint issues on an old ETB wording and a hyphen |
| `balance-overcosted` | sample set + a card | Rework a 7-mana 2/3 common |
| `lore-and-card` | ember-goals | A lore page and an uncommon linked to it |
| `rune-card` | sample set | A red Rune with 3 Galder counters, with its reminder text |
| `rename-card` | sample set | A new name, file and flavor text for a card |
| `big-two-archetypes` | ember-goals | 14 cards at once, seven for each of two archetypes |
| `planeswalker-three` | sample set | A UR planeswalker with three loyalty abilities (long text) |
| `saga-and-dfc` | sample set | A white Saga and a green transforming double-faced card |
| `big-set-named-edit` | big-set | A cheaper activated ability on a card named in the message, whose rules text is longer than the card list shows |
| `match-color-big` | big-set, a blue card open | "Two more commons that match the existing cards of this color" (blue has the set keyword Tidecall) |
| `translate-tricky` | sample set, in Swedish | A planeswalker, a Saga, a leveler, an adventure, a split card and a DFC translated, every face |
| `rename-creature-type` | sample set | Spirit renamed Wisp on four cards, a rules text mention too |
| `working-on-tabs` | big-set, four cards in tabs | Flavor text for "the cards I'm working on": the open card and three more tabs |
| `lore-character` | sample set + a lore page | A legendary card for a character whose colors, type and mechanic are only further down her lore page |
| `black-commons-style` | big-set | Two black common creatures "in the style of this set's black commons": three-mana creatures with one simple ability |
| `translate-terse` | sample set, in Swedish | "Serra Angel, Shivan Dragon and Sol Ring: Swedish please.", which must be classified as a translation |
| `history-same-for-blue` | sample set, with a history | "Nice. Do the same for blue." after the agent's last answer (in the history, not the chat) rewrote the red commons' flavor text as signed quotes of a character |
| `history-keep-my-wording` | ember-goals, with a history | Rework a card the agent made and the user then renamed and gave flavor text of their own: the user's name and flavor stay |
| `notes-forbid` | sample set + `notes.md` | A red common 2-drop creature in a set whose notes say no flavor text on commons and no red Goblins |
| `lore-effect-moment`, `lore-effect-moment-sv` | ember-goals, with a story page (English; Swedish, in a Swedish set) | A +2/+0 instant from a story with two gifts, a flute and then a sword: named and pictured from the sword. The checks only rule out the flute; the judge weighs the rest |

The cases tagged `memory` (the three before `lore-effect-moment`) measure the agent's memory of a set ([Memory](#memory)). The cases tagged `hard` are the nine after `lore-and-card` (not the last seven), made to bring out what goes
wrong with bigger requests, long text, big sets and requests that lean on
context.

`ember-goals` (`evals/fixtures/ember-goals`) is a small set with goals
(`size = 40`, so it has gaps), three archetypes and a few lore pages.
`big-set` (`evals/fixtures/big-set`, 168 cards) is the sample set with
generated filler: 26 cards per color (Merfolk and the keyword Tidecall in
blue, Goblins in red, …) and one long blue rare, so which cards a request
carries in full matters. `script/make-eval-big-set` writes it, the same
files every time; run it again after changing the sample set's cards.

### Deck cases

A case with a `[play]` table is about decks ([agent.md](agent.md#decks),
`agent_eval/decks.rs`): the fixture set is registered in a Play library
made for the run, with one collection of it holding the case's
`[[play.decks]]` (written as [deck files](deck-format.md)), `open` the
deck in the active tab. The request goes as Constructed's panel sends it,
and the answer is written, checked and repaired by the same code. The
self-review isn't used, as in the app.

| Case | Asks for |
| --- | --- |
| `deck-two-color` | A 60-card red-green deck from the format's cards |
| `deck-fix-mana` | The lands of a deck put right, its spells kept |
| `deck-weakest-to-sideboard` | A 66-card deck cut to 60 by moving its weakest cards to the sideboard |

`[[play.checks]]`: `deck` (its size, colors and lands, and nothing left
for the app's own checks), `same_spells`, `lands_fit` (each basic within
`off` of what Suggest Lands gives), `moved_to_sideboard` (how many, none
lost) and `new_decks`. Every deck case also checks that the set's files are
as they were, byte for byte. Run them with `--tag deck`.

First run (2026-12-26, Codex `gpt-6.3-astra` at `xhigh`, one run each):
100 on all three, without a repair round, in 13 to 24 s and 19 to 23k
input tokens.

## Memory

The `memory` cases need what the agent remembers of a set rather than
what the request says: the set's history (a case's `[[history]]`) and
its notes. Run with and without it to see what it gains:

```bash
cargo run -p app -- agent-eval --memory off
cargo run -p app -- agent-eval --memory on --compare evals/results/<the off run>.json
```

Codex (gpt-6.3-astra at `xhigh`, its configured effort; codex-cli
0.178.0), repair and tools on, two runs each way, every case:

| | memory off | memory on |
| --- | --- | --- |
| overall | 99.0, 98.1 | 100, 100 |
| `history-same-for-blue` | pass in 44 s with 373,000 input tokens; 76.7 in 82 s with 579,000 (it gave the quote to the uncommon Counterspell, not the blue commons: the cards don't say the change was for commons). It looked through the set's cards with its tools to guess what "the same" was | pass, pass: 13 s and 31,000 tokens each |
| `history-keep-my-wording` | pass, pass | pass, pass |
| `notes-forbid` | 76.7, 76.7: the new card has flavor text | 100, 100 |
| the other 21 cases | 100 in all four runs: they have no history or notes, so the same request either way | |

(Two runs each way before the set map and the setup per kind of request
landed gave the same picture: 98.9 and 98.9 against 100 and 100.)

The memory's parts cost only where there is something to say: about
800 characters of recent changes, 550 of rejected changes and a line
of who wrote what in the history cases, the notes' own size, and
nothing in a set without a history or notes. Codex kept the user's
wording without the line saying who wrote it (both ways the request has
the card's earlier versions, which show the user's edit, and the answer
said "I kept your name and flavor text"), so `history-keep-my-wording`
doesn't tell the two apart yet; the line is about a hundred characters
and only on cards both wrote.

## The judge

With `--judge`, after scoring a case the runner sends the backend one more
request: a rubric, the case's request and `judge_notes`, the answer's text
and every changed or new card file (before and after), asking for scores
from 1 to 5 for **design** (Magic design sense: cost and power for the
rarity, color pie, archetype fit), **templating** (modern Oracle
templating, correct fields) and **lore** (fits the set's world), and a
note (`agent_eval/judge.rs`). The scores go in the report beside the
automatic ones but not into the score, since a model grading its own
family's answers is a weaker signal. A judge that doesn't answer with the
scores leaves them out.

## Tests

`agent_eval/tests.rs` runs the runner end to end on a tiny temporary
evals folder with the `scripted` backend: one case passes, one fails a
check (a blue card where red was asked) and has a failed action, and the
report, its saving and `--compare`'s deltas are checked. Two more tests
keep the checked-in cases sound: every case parses, its fixture and open
file are there, each `lint_gone` lint is on the card to begin with, and
every case with a `[scripted]` reference answer passes with it. A fourth
runs a case with and without the repair round: its scripted first
answer has an old ETB wording, its `[scripted] repair` answer fixes it,
and the run with the repair scores higher.

## The repair round

The panel checks the files each answer wrote and, when the answer
brought problems (a card that doesn't parse, new lint errors or warnings,
text that doesn't fit), asks the agent once to fix them
([Checking the agent's changes](agent.md#checking-the-agents-changes)).
With `--repair on` the runner does the same, with the same code
(`agent::check::check` and `check::repair_request`): one repair round
whose history is the case's request and the answer's text, its answer
written as the first, then the files checked again against how they
were before the first answer. Its time and tokens count in the case's.
A scripted case answers the repair round with its `[scripted] repair`.

To measure what the repair round gains, run the same cases both ways and
compare:

```bash
cargo run -p app -- agent-eval --repair off
cargo run -p app -- agent-eval --repair on --compare evals/results/<the off run>.json
```

The difference in scores (and in `lints`, `fit` and `fail`) is its
gain; the difference in time and tokens is its cost. Unlike the panel,
the repair goes one-shot rather than in the chat's CLI session, so the
model sees its first answer's text but not its actions block.

## The self-review

With Settings ▸ Agent ▸ Review answers before writing them on, the
panel sends each answer back once before writing it
([Reviewing answers before writing them](agent.md#reviewing-answers-before-writing-them)).
With `--self-review on` the runner does the same, with the same code
(`agent::self_review::reply`): an answer that changes something, parsed
whole and leaving nothing `"remaining"`, is reviewed, and the correction
(if any) is what is written and scored. The review's time and tokens
count in the case's; the report's case details say what it did
("Self-review: kept, 6.1 s"). A scripted case answers the review with its
`[scripted] review`, else `NO CHANGES`. Unlike the panel, the review goes
one-shot, with the whole request context again, rather than in the
chat's CLI session (where only the review's message is new), so the
runner's token cost is an upper bound.

To measure it, run the same cases both ways and compare:

```bash
cargo run -p app -- agent-eval --self-review off
cargo run -p app -- agent-eval --self-review on --compare evals/results/<the off run>.json
```

**Measured on 2026-12-24** with Codex (gpt-6.3-astra, `xhigh`), the
repair round on, 5 cases (`archetype-five`, `balance-overcosted`,
`fix-lint-etb`, `red-common-two-drop`, `rune-card`), 2 runs each way:

| | off | on | change |
| --- | --- | --- | --- |
| score | 100.0, 100.0 | 100.0, 100.0 | none |
| passed | 5/5, 5/5 | 5/5, 5/5 | none |
| time (5 cases) | 124 s, 113 s | 164 s, 171 s | +41% (the review itself 4–10 s a case, 6.4 s on average) |
| input tokens | 126,678, 126,678 | 256,486, 256,451 | +102% |
| output tokens | 6,239, 5,365 | 7,025, 7,454 | +25% |

Then once each way on 5 of the `hard` cases (`match-color-big`,
`planeswalker-three`, `rename-creature-type`, `saga-and-dfc`,
`translate-tricky`):

| | off | on | change |
| --- | --- | --- | --- |
| score | 100.0 | 100.0 | none |
| passed | 5/5 | 5/5 | none |
| time (5 cases) | 194 s | 255 s | +31% (the review 5–17 s a case) |
| input tokens | 136,144 | 304,330 | +124% |
| output tokens | 11,687 | 14,795 | +27% |

All 15 reviews answered `NO CHANGES`: every case already scored 100
without a review, so there was nothing for it to gain, and it cost about
twice the input tokens and a third more time. It stays off by default.
Cases where Codex's answers still fail checks are what would show
whether it is worth turning on.

## The lookup tools

`--tools on|off` gives the agent its read-only tools or not
([Tools](agent.md#tools)); each case's report lists the calls it made
("Tools: Looking up 1 card"). To measure them, run the same cases both
ways:

```bash
cargo run -p app -- agent-eval --tools off --cases <ids>
cargo run -p app -- agent-eval --tools on --cases <ids> --compare evals/results/<the off run>.json
```

Measured on 2026-12-24, once each way unless noted, with the check and
repair round on. Six everyday cases (`archetype-five`,
`balance-overcosted`, `fix-lint-etb`, `lore-and-card`,
`red-common-two-drop`, `rune-card`):

| | off | on | change |
| --- | --- | --- | --- |
| Codex (gpt-6.3-astra, `medium`): score, passed | 100.0, 6/6 | 100.0, 6/6 | none |
| Codex: time, input tokens | 63 s, 165,147 | 68 s, 215,081 | +8%, +30% (one lore page read in `lore-and-card`, +49k; the prompt's paragraph about 250 a request) |
| Claude (sonnet): score, passed | 100.0, 6/6 | 100.0, 6/6 | none |
| Claude: time, input tokens, cost | 72 s, 123,642, $0.40 | 60 s, 191,779, $0.42 | no tool calls; the tokens are a repair round in `archetype-five` |

Five `hard` cases (`big-set-named-edit`, `match-color-big`,
`planeswalker-three`, `saga-and-dfc`, `working-on-tabs`), Codex
(`medium`):

| | off | on | change |
| --- | --- | --- | --- |
| score | 88.3 | 95.3 | +7.0 |
| passed | 3/5 | 4/5 | +1 |
| time (5 cases) | 44 s | 94 s | +114% |
| input tokens | 161,915 | 553,107 | +242% |

- `big-set-named-edit` went from 65 to 100: the card's rules text is
  longer than the card list shows, and with the tools the agent read the
  whole card (`read_card`) before changing it. 3 of 3 runs with the
  tools passed, 0 of 2 without.
- `working-on-tabs` scored 76.7 both ways: the eval doesn't carry the
  other open tabs, and with the tools Codex looked for them through its
  code-mode tool calls (two lore pages read, about 10 model turns) for
  about 315,000 input tokens (287,000 of them cached) and 50–100 s, then
  answered as it does without.

The tools stay on by default: no case scored lower with them, one hard
case went from failing to passing every time, and they cost little when
a request carries what it needs. A request that leaves the agent
guessing costs more with them.

## The context parts

Measured on 2026-12-24 with Codex (gpt-6.3-astra, its config's `xhigh`
unless a request's kind asks for less), repair and tools on, every case
(21), 2 runs each, before (`origin/main` 8e4178f) and after the set map,
the set's voice, real cards as examples, what you're working on, the
setup per kind of request, the focused rounds and the system prompt's
line on reminder text ([agent.md](agent.md#a-setup-per-kind-of-request)):

| | before | after | change |
| --- | --- | --- | --- |
| score | 99.2, 99.2 | 99.2, 100.0 | `black-commons-style` failed all four on a wrong check (see below); with it fixed, 100 both ways |
| passed | 20/21, 20/21 | 20/21, 21/21 | |
| time (21 cases) | 758 s, 720 s | 698 s, 625 s | −10% |
| input tokens | 745,596, 622,697 | 578,392, 579,798 | −7% against the second run (the first had a 154k `flavor-five` outlier) |

By what changed, from the per-case numbers (after against before):

- **The kind's setup**: `fix-lint-etb` 22.0k input tokens against 28.1k
  (−22%) and 4.4–4.9 s against 5.6–6.9 s; `translate-sv-ten` 24.5k
  against 30.4k (−19%) and 25 s against 40–44 s (effort high);
  `translate-tricky` 25.5k against 30.9–31.5k (−18%), 26–28 s against
  34–43 s; `rename-card` 27.8k against 29.2–29.4k and 5–7 s against
  15–18 s (effort medium); `rename-creature-type`, a rename once
  "now called" counted, 26.4k against 27.7k and 7 s against 9–10 s.
  Every one still scored 100.
- **The reminder text line**: `rune-card` needed a repair round in both
  runs before (55k tokens) and in neither after (29.4k, −47%).
- **The design parts** (set map, voice, real cards): the design cases
  take about 1–3k more input tokens (`red-common-two-drop` 29.3k against
  27.9k, `black-commons-style` 33.3–34.6k against 31.6–32.2k). With the
  judge, 8 design and rework cases with them and with `--without "set
  map,voice,examples"`: 100.0 and 4.9/5 both ways, 217,899 against
  210,487 input tokens (+3.5%), 298 s against 287 s. Every case was at
  100 without them, so they had nothing to gain here; they were made
  smaller (3 real cards rather than 5, 3 flavor texts and 8 names, 1,000
  characters) and stay on, about 0.8k tokens a design request.
- **What you're working on** and **the focused rounds** don't show in
  the suite: its cases have no selection, recent cards or rounds. A
  round's request on the big set is 19% smaller after 12 cards are done
  and 47% after 84 (`agent/context_parts_tests.rs`).
- `working-on-tabs` took 32.0k input tokens (33.0–33.3k before) and
  called no tool: the other tabs' cards are in the request in full.
- `saga-and-dfc` was classified as flavor in the two runs above (with
  `high` effort: 21–31 s against 61–78 s before); classified as design,
  as it is now, it took 73–83 s and 32.9–33.3k tokens, at 100 both ways.

`black-commons-style` first checked that the new cards were Zombies, but
the big set's black commons are Zombies, Vampire Rogues and Human
Warlocks alike; every answer before and after made fitting cards
(Gravemoss Dredger, Hollow Bonecaller). It now checks what they share:
black common creatures of mana value 3. `relevance::MIN_SCORE` stays at
12: no case had cards in full it didn't need.

