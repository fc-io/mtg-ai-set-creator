# The agent

The panel in the right dock (`⌘R`, focus it with `⌘⇧A`) is a chat about
the open set. The agent can design new cards, rework the open card, write
flavor text, fill in art prompts across the set, and so on. Its changes
are written to real files as soon as the answer arrives, the first of
them opening in a tab, and listed under the answer, a row per card or
file with its diff a click away, with **↶ Undo this reply**
([Applied changes](#applied-changes)). There is no Accept step.

New cards go in `card/`, unless the request clearly targets a subfolder
of it (`agent/placement.rs`): a folder the message names with `@`
(`@card/red/`, made if it isn't there) decides, else the open card's
folder (with a card from `card/red/` open, new cards go in `card/red/`).
Several folders named: `card/`. The follow-up rounds of a request put
theirs where its first answer did.

- `⏎` sends, `⇧⏎` starts a new line.
- A message can be 100,000 characters at most. A longer one isn't sent,
  queued or kept: its text stays in the composer, which says so under it
  ([A message too long](#a-message-too-long)).
- `@` references a file of the set, which goes with the message
  ([Referencing files](#referencing-files)).
- The agent reads your other sets (the Recent list's and the Sample Set)
  and copies cards from them with their art and translations
  ([Other sets](#other-sets)).
- Mana and other symbols in braces (`{2}{W}{U}`, `{T}`) are drawn as the
  card renderer's symbols, in messages and in update diffs
  (`agent/mana_text.rs`); braces that aren't a symbol stay text.
- While the agent answers, its text streams in with animated dots and a
  status with the time the request has taken, "Thinking… 0:42" (then
  "Preparing changes…" or "Writing…"; a round's clock goes on from the
  first), and what Codex art does meanwhile: "Thinking… 0:42 · art is
  generating (3 images)" ([Art waits for the agent](#art-waits-for-the-agent)).
  **Stop** cancels it (the backend's process is killed). Switching to
  another chat doesn't: the answer keeps coming in the background
  ([Chats](#chats)).
- A message sent while the agent answers waits in a queue and goes when
  the answer is done ([Queued prompts](#queued-prompts)).
- Text in the panel can be selected and copied, and the composer takes
  pastes ([Copying text](#copying-text)).
- An answer that created, updated or renamed files, or archived print
  files (the only ones it can archive), has "↶ Undo this reply": the
  updated cards get their text from before the answer back, created
  cards go to the set's archive and renamed files get their names back.
  Generated images, the art they replaced and a comment a flag posted
  stay. Each answer that changed files is also a commit in
  the set's history (`docs/development.md`, "History").
- Chats are saved with the set and survive restarts (see "Chats" below).
  Each goes on in a session of the Claude or Codex CLI, so a long chat
  sends only what changed with each message, and is summarized when it
  must start over in a new session ([Sessions and compaction](#sessions-and-compaction)).
- The agent can look things up while it answers, with read-only tools
  the app provides: a card's whole file, searches of the set's cards and
  lore, lint and fit checks of its drafts, real cards on Scryfall; the
  status line says what it looks up, "Looking up 3 cards…"
  ([Tools](#tools)). Its changes still come only from the answer.
- Once an answer's changes are written, the app checks them (the card
  parses, new lint errors and warnings, text that doesn't fit the card)
  and asks the agent once to fix what it got wrong
  ([Checking the agent's changes](#checking-the-agents-changes)).
- The agent finishes a whole request in one answer (up to 200 changes,
  written a batch at a time); a job bigger than that ("translate all 380
  cards") goes on in rounds by itself until it is done, with safeguards
  that stop a run going nowhere and Continue ▸ to go on
  ([Big requests](#big-requests)).

## AI card filters

In the set editor or Constructed, try **Show green hexproof** or **Visa
gröna hexproof i filter**. Both open **Cards overview**. You can also ask
**Show green hexproof in Creature overview**, then **Show the same cards
in Mana cost overview**. Switching views keeps the results. **Clear
filters** starts over. Ask for **Issues** or **Set overview** in the
editor, or **Collection overview** in Constructed.

With AI on, the selected chat agent reviews ordinary requests, even a
recognized shortcut or a repeated question with cached results. Ask in your own language. The
app suggests a shortcut when it knows one. The agent can confirm it,
correct the criteria or destination, request a view with no suggestion,
or just answer a question. A view action cannot edit cards or decks. If
the agent fails, the shortcut doesn't run behind its back. With AI off,
the built-in helper handles the shortcuts it recognizes locally.

After review, simple colors, card types, common keywords and mana values
are checked locally. Green includes multicolor cards. A card with hexproof
can have it conditionally; a spell that gives another card hexproof doesn't
count.

In Constructed, the **Collection** line in the agent sidebar shows which
collection a card search will use. It follows the active tab. A deck tab
searches the whole collection, not just the deck. If no tab identifies a
collection, the only collection is used automatically. When the sidebar
says **No active collection**, open a deck or collection before searching.

For any description, use **/filter** followed by your criteria, such as
`/filter payoffs for drawing a second card`. The Cards overview shows
matches in the current set or the active collection's sets. Existing
filters and search text normally narrow them further. Ask **Show me
another filter with all burn spells** to start fresh instead. The old
criteria are cleared only when the new results are ready. **Only red
ones under three mana** refines the open search locally. Remove the chip
with **×** to keep the other criteria.

**Recent AI filters** lists successful searches automatically, including
searches with no matches. In the set editor or a Constructed collection,
use the compact card filter bar or open **Filters**. Pick a search to
start fresh. Picking a current entry or typing its command, for example
`/recent-filter red burn spells`, opens the saved results without sending
any AI messages. This requires complete, current answers for every set.
Otherwise the usual review and search rules apply. The current filter stays
in place if you cancel or the search fails. **Filters** also shows why each card
matched. Recent searches appear newest first and stay on this computer
across restarts, not in the set or deck.

A current count covers all the sets being searched, before other filters.
**Needs refresh** explains whether a set changed or the search hasn't
covered every set yet. If a set is missing, relink it first. **Refresh**
appears only when the active search needs an update. It keeps your other
filters and reuses unchanged answers, including cards that didn't match.
Changes to shared rules can require checking a whole set again.

For example, after **Show all burn spells**, ask **Show all red burn
spells**. After the chat agent reviews the request, the app can narrow
the earlier answer by color without another round of card checks. It doesn't assume two questions mean the same thing
just because they share words.

The chat turn itself is separate from checking individual cards. Only
cards that still need AI count toward the warning. A card several sets
print (a Magic card's reprints, at any rarity) is checked once, and its
answer is kept for every set with the same keywords, language and card
types, so a set added to a collection later asks only about cards not
checked yet. The AI is shown a card's rarity only when the question is
about rarity (common, rare, pauper, sällsynt…); then each rarity is
checked. If a search
would send **five or more messages**
to AI, the agent sidebar opens and shows the card and message counts
under your search before sending any. Click **Cancel**, **Allow Once**,
or **Always Allow** for card searches. Pressing Return doesn't approve it.
To ask again, turn on **Settings ▸ Agent ▸ Ask before large card searches**.
The agent shows progress. **Stop** cancels the search and keeps the previous
filter; it can't take back messages already sent.

For those additional checks the selected model sees up to 32 cards per
message, up to three
messages at a time, without tools or chat history. It receives the filter,
card faces, costs, rules and reminders (and rarity, for a question about
it), not decks or design notes. Its
answers can only select cards, never edit them. The built-in helper also
recognizes burn spells and common card roles locally. It treats burn as
instants or sorceries that can deal direct damage to an opponent, including
Adventure spells.

If you ask to show results in **Creature overview**, the view shows only
matching creatures, including when none match. The full result is still
available in Cards and Mana cost overview. Opening Creature overview by
hand in the editor keeps an unrelated mixed filter inactive. An AI filter applies only to your cards, never to
the goal set. There is no inferred goal for a category such as burn.
Set overview's statistics still count the whole set.

## Reconnecting Codex

If Codex reports a revoked, expired or reused refresh token, click
**Reconnect Codex** under the error. Complete the [Codex sign-in](https://developers.openai.com/codex/auth/)
in your browser, then send the message again. For a stopped multi-round
job, choose **Continue** instead. Reconnecting never replays a request.

The button runs `codex login` with the configured Codex CLI. The CLI
handles the credentials. If the browser doesn’t open, choose **Cancel
sign-in** and run `codex login` in a terminal. The app stops waiting after
five minutes. If the CLI is missing, **Set up AI** opens the setup guide.

## Referencing files

Typing `@` in the composer opens a picker over the set's files above it
(`agent/refs.rs`, `agent/panel/mention.rs`): cards (by name, with their
type and file), `set.toml`, lore pages, art styles, print runs, booster
files and art images, cards first. What follows the `@` filters it with
the pickers' fuzzy matcher, by name, then by path, so `@serra` finds
Serra Angel and `@card/shi` Shivan Dragon. Any other TOML file with a
top-level `name` (an art style, a print run, a booster file, a card file
that doesn't parse) is found by that name too, so `@sea of glass` finds
`art styles/glass.toml`. Only close matches are listed
(`refs::matches_closely`): the text as typed somewhere in the name or
path, or the starts of its words in order (`@sa` and `@ser ang` for Serra
Angel); letters scattered through a name don't count, so `@serra`
doesn't list `stasis-era.toml`. `↓`/`↑` (or `⌃N`/`⌃P`) choose,
`⏎` or `⇥` insert, `Esc` closes; a click inserts too. The file goes in as
a token, `@card/serra_angel.toml`: a pill that `⌫` deletes as one, and
that copies as its text. A path typed out whole (`@lore/world.md`)
counts as well.

On sending, each referenced file (at most 20) goes with the request,
ahead of the open card (`refs::prompt_section`, “Files referenced with
@” on the [AI Prompts page](#the-ai-prompts-page)), read as it is then:

- a text file (a card's TOML, a lore page, an art style, a print run,
  `set.toml`): whole, up to 100,000 characters (`refs::MAX_FILE_CHARS`),
  and 150,000 for all of them (`MAX_TOTAL_CHARS`). That is enough for a
  set's design documents whole: a world page listing 200 creatures (82,000
  characters, some 25,000–30,000 tokens) is small next to the models'
  context, and the backends have no tools to read files, so what isn't in
  the request they can't see. Past that a file is cut, or left out, with
  a note. The cut note tells the model to work from the part it has and
  not ask for the rest mid-run (no later round gets more); if the request
  needs what is cut, it does what the part allows and says in its message
  where the file stops (not in `remaining`, which would only send the same
  part again), so the user can reference the rest as a smaller file. A
  lore page the request carried cut can't be rewritten
  ([lore.md](lore.md#the-agent-and-lore));
- an image: its format, size and pixels and which card's art version it
  is ("art version 2 of 3 of Serra Angel (card/serra_angel.toml), the
  version the card shows"), not the picture;
- a file that is gone says so.

So "@card/serra_angel.toml make a variant" works without opening the
card. The message keeps the `@path` text, so the model sees where each
file was named; under it the chat shows each file as a chip that opens
it, and the chat's file keeps them (`references`). Follow-up rounds
([Big requests](#big-requests)) send the files again.

## Applied changes

An answer that creates or changes cards, lore pages, keywords, art
styles, print files or names, or asks for art, is written at once: its
actions become a list under the answer (`agent/review.rs`,
`agent/panel/review.rs`), one row per card or file, and the list is
written straight away, a batch at a time ([Big requests](#big-requests);
renames in the last batch), the header saying "Applying 24 of 120…"
meanwhile, then "3 changes". Each row has the card's name and file
("Bolt · Update · bolt.toml", "+ Ember Hound · New card ·
ember_hound.toml", "⇄ Rename singe.toml → sveda.toml"). The name is a
link (underlined on hover, its file as the tooltip) that opens the card,
lore page, keyword or art style as a click in the tree does (a rename's
new file; a file archived since, the Archive tab); a click on the rest of
the row opens its diff:

- an update: the fields it changed, `field: before → after` (the before
  struck through; a later face's fields prefixed with its name), whole
  values up to about 220 characters;
- a new card: all its fields. Its collector number is the model's while
  no other card has it, else the next after the highest taken, counting
  the set's cards and the new cards of any chat's answers not written
  yet (every round, open chats and saved ones), so two cards never share
  `#036` (`agent/numbers.rs`); the set renumbers itself once they are
  written ([set-format.md](set-format.md#collector-numbers));
- a lore page (¶, made or rewritten): its changed lines, `+ line` /
  `− line`, the first eight ([lore.md](lore.md#the-agent-and-lore));
- a print action (▤): what it does in a few lines ("New boosters: Draft
  night 2" with its type and sources, "Size runs for 24" with each run's
  copies and sheets, "Collate: 24 boosters, 360 cards, 43 pages", "⚠ will
  discard 3 hand edits"). Its files always show, a row each with what
  happened to it ("print runs/proxies.toml · archived", "· +12 −3
  lines"), each opening its TOML diff against the text it replaced
  ([Print runs and boosters](#print-runs-and-boosters)).

Shown without a click: art asked for, "✦ Generate n art images" (on its
own row, or on the card's update or new card), which starts at once; and
warnings, such as "⚠ Art prompt isn't in English: the image model follows
English best" under an update or a new card whose proposed `art_prompt`
isn't in English (`card::lint::art_prompt`; the system prompt asks for
art prompts in English in every set, quoting the card's names as they
are), "⚠ Art prompt has style words ("sepia ink", "gouache"): the look
comes from the card's art style" under one with medium, palette,
lighting or artist words (`card::lint::art_prompt_style`; art prompts
describe only the content, [art.md](art.md#content-not-style)) or a
keyword's "⚠ No Swedish name". The answer's errors (an action
that didn't parse, a file that isn't in the set) are messages after it,
as before.

Writing an answer's changes: a new card, then its art on the
file it was written to; an update as the answer made it, over what the
card holds then (through its tab when it is open, unsaved typing
included). Several updates of one card are one change: each builds on
those before it, and what a later one that sends the whole card only still
has as it was before the answer undoes none of them. Each answer (each round of a big job) is one commit in the
set's history ("Agent: …"), saying who asked and which AI answered
([Who asked, and which AI](#who-asked-and-which-ai)). Archiving (a print file the agent archives)
applies too and is listed ("print runs/proxies.toml · archived"):
Undo, or the Archive, brings it back.

**↶ Undo this reply** (one per answer, under its list once it is all
written) reverts the whole answer: updated and archived files get their
text from before back, created ones go to the archive and renamed files
get their names back (`Workspace::undo_agent_reply`). Changes made since
are committed first, so nothing is lost: Undo puts the answer's "before"
text back over them, and the history has both. The list then says "3
changes, undone". There is no per-row undo: a row can't be reverted on
its own (a new card's file, and a card both updated and renamed by the
answer, aren't tied to one row), so Undo is answer-level only.

**↷ Redo** then stands in its place ("↶ Undone · ↷ Redo") and makes the
answer's changes again (`Workspace::redo_agent_reply`), and Undo is back,
any number of times. An Undo keeps with each change how to make it again
(`agent::Back`: the text it wrote over, the archive entry it made), so a
Redo is exact, with what you changed before the Undo in it, and new files
come back out of the archive. It is kept in the chat's file, so it is there
when the chat is opened again and after a restart, as Undo is; an answer
undone in an older version has none. A Redo never writes over a file that
changed since the Undo (by you, another answer or a sync), nor to a place
another file has: that one is left as it is and the chat says so, and the
rest is redone. Of several answers that changed the same card, redo the
earliest first. A Redo is an ordinary commit, "Redo Agent: …".

"Open" actions are carried out at once. The one-field suggestions,
"Suggest text for missing fields", Review Flagged Cards, Fix all of a
lint and the balance check's suggestions come the same way: applied,
with Undo.

### Who asked, and which AI

Every commit the agent makes records who asked for it and which AI made
it, in the commit itself, so it goes to GitHub with the set's history
and every collaborator sees it (`crate::attribution`,
`card::attribution`). The commit's author is the person, the same as for
their own edits: the GitHub account in a shared set, else the app's own
name. The commit message is the summary, as before, followed by git
trailers:

```text
Agent: created card/frost_kite.toml

Agent: codex
Model: gpt-5.2-codex
Reasoning: high
Tool: codex-cli 0.177.3
Requested-by: Fredrik Carlsson <1+fc@users.noreply.github.com>
Prompt: Make a white flyer for the common slot
```

- **Agent**: `codex`, `claude` or `stub` (the built-in helper). For
  art it is the image backend: `Codex image`, `OpenAI image`, `fal.ai`,
  `mflux`, or the backend's name.
- **Model**: the exact model id the run used, never an alias. Claude's
  stream-json `init` event names it (`--model opus` runs
  `claude-opus-4-5-20251101`, say). `codex exec --json` doesn't, so it
  comes from the run's rollout file
  (`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-…-<thread id>.jsonl`, its
  last `turn_context`; `agent/ran.rs`). When the CLI doesn't say, it is
  the model asked for (or Codex's configured one), and the `Tool`
  trailer still makes it traceable. For art it is the image model
  (`gpt-image-2.6-sunburst`). For Codex art it is the model Codex runs with: Codex
  doesn't report which image model its image tool uses.
- **Reasoning**: the thinking level the run used: Codex's effort from
  the rollout (the one picked in the chat's header, else Codex's
  configured one), Claude's `--effort`. A CLI given none records
  "default". The built-in helper has none.
- **Tool**: the CLI and its version, from the run's events or
  `<cli> --version`: `Claude Code 2.1.311`, `codex-cli 0.177.3`.
- **Requested-by**: the GitHub account ("Name <id+login@users.noreply…>")
  when signed in, else the git user name in the set's folder, else the
  computer's user name.
- **Prompt**: the first 200 characters of the message, on one line, as
  the chat shows it (a command's short text, not the whole request the
  app builds). A round of a big job records the job's message. Anything
  that looks like a key or token (`sk-…`, `ghp_…`, a long run of letters
  and digits) becomes "[redacted]". It is left out for art.

This covers every path where the agent commits: answers (the first
batch and each later one), new cards copied from other sets, lore,
dictionary, keyword and print-run changes, Fix with the agent, and art,
both single images and batches (from the app or `generate-art`). Undo
is your own change, so it is committed as yours: "Undo Agent: …". Set News
and History show these commits as "You via Agent (Codex gpt-5.2-codex
· high)" or "@anna-b via Agent (Claude Opus 4.5 · thinking high)": a
Claude id is named by family and version, other models by their id. A
tooltip gives who asked, the full model id, the thinking level, the
tool's version and the request
([features.md](features.md#set-news-n)). Older agent commits, which have the
author "Agent" and no trailers, still read "Agent".

## Big requests

There is no per-answer cap of a dozen cards any more: the system prompt
tells the model to finish the whole request in one answer, and the app
takes up to **200** card, lore page and print changes from one answer
(`actions::MAX_ACTIONS`). What is over
200 isn't made, with an error saying so ("The agent asked for more than
200 changes in one reply; the other 5 weren't made"). Images stay at 8 an
answer (`actions::MAX_ART_IMAGES`; they can cost money): a new card over
that is made without its art.

**Batches.** A big answer is written a batch at a time
(`agent/panel/apply.rs`): at most 12 card writes, 8 images, 12 lore pages
and 8 print actions each (`actions::batch`: each kind in its order, a new
card always with its art), one batch per turn of the event loop, so the
window stays responsive. Each batch's rows are marked written as it is,
so switching sets midway leaves the rest "not written", with a note
saying how many. The first batch opens a card as answers do. Meanwhile
the list says "Applying 24 of 120…" and Undo waits.

**Big jobs, in rounds.** When a request is too big even for one answer
("translate all 380 cards to Swedish", notes for 60 cards, a whole set),
the model works through it in batches: each answer makes as much as fits
and says what is left in the actions block, `"remaining"` (a count, or
a text starting with one: `"312 cards left: card/m* to card/z*"`, or
`"remaining_count": 312`) and `"more"` (what they are). The system prompt
has a paragraph on big jobs: batches, a count with every one, never
"done" while items are left. The app then asks for the next batch by
itself, round after round, until nothing is left
(`agent/panel/rounds.rs`, the job's model in `agent/job.rs`): a
follow-up round, with no message of yours in the chat. Its message
(`prompt::follow_up_request`) carries what the model needs, since the
thread it sees cuts long messages to 1,200 characters:

- the user's message that started the request, in full (as sent, when
  the chat shows a shorter one, as Review Flagged Cards does), and the
  files it referenced with `@`;
- what the last answer said is left;
- what the run has done, kept short however big it gets: counts per kind
  ("Done for it so far (110: 98 cards changed, 12 new cards); the last
  50, after 60 more:") and the last 50 files, each with what it is and
  whether it was applied or undone. The run keeps
  one entry per file changed (at most 2,000, the rest counted), not the
  answers;
- after an answer that was cut off, the most items to do ("Do at most 6
  items this round");
- after an answer whose actions weren't valid JSON, the parser's error
  and the text around the break (marked `<<HERE>>`), how many of its
  actions before the break were read, and a reminder to escape `"` and
  `\` inside JSON strings, the `toml` of create_card and update_card
  above all; what is left is then "What was left before your last
  answer", since that answer's own count was lost.

Each round is an answer of its own, written at once, so a 400-card job
builds no 400-row list and each round has its own Undo (and its own
commit in the set's history); the next round waits until the last one's
changes are written, so the model sees them.

Below the chat, above the composer, where it shows however long the
chat is:

- while a round runs, its status: **Round 7 · 68 done · about 312 left ·
  14:32** (the run's time; the round's answer streams into the chat with
  the dots as any answer). **Stop** ends the run (what earlier rounds
  made stays);
- when the run has stopped with something left: where it got to ("Round
  7 · 68 done · about 312 left") and **Continue ▸**, which goes on from
  what is left and what was done.

There is no limit on the rounds: a run goes on as long as its answers
say something is left, and ends by itself when one says nothing is (no
`"remaining"`, or 0, and no `"more"`). It stops early, with a note and
Continue, only when it stops getting anywhere:

- **No progress**: three rounds in a row that changed nothing (no
  actions, or only changes the run already made, with the same result)
  and whose remaining count didn't go below the lowest so far: "Stopped:
  the last 3 rounds changed nothing (still left: about 162). Continue ▸
  to try again." A round that changes files is progress whatever its
  count says, and so is a lower count.
- **Cut-off answers**: an answer whose actions block breaks off (the
  "looks cut off" error) is tried again at once, asking for half as many
  items as it had begun ("Your last answer was cut off… Do at most 10
  items this round"), and the batch stays smaller after; it doesn't count
  as a round. One over the 200-change cap keeps its first 200 and the
  next round asks for half. Three cut-off answers in a row stop the run.
- **Invalid JSON**: an answer whose actions block breaks partway without
  being cut off (an unescaped `"` inside a string, often in a
  create_card's TOML; a missing comma) keeps the actions that came whole
  before the break (`answer_json::salvage`), and the chat says so:
  "The agent's actions aren't valid JSON: expected `,` or `}` at line 17
  column 67, near “…name = "<<HERE>>Ash Hound…”. Only the 60 before the
  break were read; action 61 and the ones after it weren't made". What
  the answer said is left isn't believed (it may come after the break,
  and counts the lost actions as made): the count before it stands, and
  the next round asks for the rest, saying where the JSON broke ("Round
  4 (after an answer that wasn't valid JSON)"). One that made nothing is
  asked again at once, with "Asking the agent again" after its error; it
  doesn't count as a round. Three answers in a row that weren't valid
  JSON and made nothing new stop the run ("Stopped: the last 3 answers'
  actions weren't valid JSON, so nothing came of them"); Continue's
  first round still says where the last one broke. A new request's
  answer starts a job for the retry, as a cut-off one does.
- **Kept answers**: an answer whose actions block didn't parse (invalid
  or cut off) is written as it came to
  `<set>/.mtg/agent/failed/<date>_<time>.txt`, the last 10 kept
  (`agent/failed.rs`; the CLIs' own session logs are no place to look
  for it), and its error says where ("The whole answer is
  kept in .mtg/agent/failed/2026-12-07_110700.txt"). `.mtg/` is neither
  in the set's history nor synced.
- **A failed round** (the backend's error) is tried again once, after 5
  seconds ("Round 3 (trying again after an error)"); failing again, the
  run stops with the error and Continue.

The job is saved with the chat (`job` in its file, `agent/threads.rs`):
quitting (or switching sets) mid-run stops the answer, and the chat
opens again with "Interrupted (the app quit or the set was switched) ·
Round 7 · …" and Continue ▸; a chat saved while a round ran (a crash)
reads the same. A message you type yourself ends a stopped run's
Continue. Chats saved before jobs load as they were. A request for one
fresh field value never gets rounds.

This replaced **Continue** under an answer that left part of its
request (over the old caps of 12 cards, or with a `"more"` note), and
then a fixed 5 rounds. Chats saved with that old Continue load without
it: its saved state is ignored and dropped the next time the chat is
saved.

The stub makes "make 30 test cards" (up to 400) 12 at a time with
`"remaining"`, so 30 runs three rounds and 380 runs 32; tests script
rounds (progress, the same again, nothing, cut off, broken JSON,
failing, paused) with `agent/stub_script.rs`.

## Checking the agent's changes

Once an answer's changes are written, the app checks the files it wrote
and, when the answer got something wrong, asks the agent once to fix
it, the way a coding tool compiles and runs the tests after each edit:
the model sees whether what it wrote is valid instead of only the user
seeing it (`agent/check.rs`, the panel's `agent/panel/repair.rs`).
Settings ▸ Agent ▸ **Check and fix the agent's changes** (on by
default, `check_changes`, [settings.md](settings.md)) turns it off. The
eval suite measures what it gains: `agent-eval --repair on|off`
([agent-evals.md](agent-evals.md#the-repair-round)).

**What is checked.** Each file the answer created or updated (an
answer's "Created" and "Updated" chips; opened cards, art, renames and
restores aren't checked):

- a card file: it parses as a card; its lints (`card::lint::lint_for_set`:
  errors and warnings, not suggestions; the art prompt not in English,
  art prompts with style words and the set's own checks among them); and its text fits the
  frame at a readable size: the name in the title bar, the type line and
  the rules and flavor text in the text box, on each face drawn on a
  frame of its own (`card_render::fit`, the renderer's own shaping and
  fitting, without drawing a pixel). The renderer shrinks text down to
  the layout's smallest size (a third of the rules text's size), so
  "readable" is 60% of the normal size (`fit::READABLE_SHARE`): about
  5.5 pt for rules text;
- any other TOML file (a keyword, a print run, an art style, a card
  type): it parses; `checks.toml` also has no wrong check. Lore pages
  are Markdown and aren't checked.

**New problems only.** A card's lints and overflows are compared with
those of its text before the answer (the "before" its Undo keeps; a new
card had none). A problem the card already had counts only when the
answer changed a field the problem is about (`check::problem_fields`:
the art prompt for the art prompt lints, the rules text for templating,
the rules and flavor text for text that doesn't fit, …), so an old
warning on a field the user didn't ask about, or on a card the answer
didn't write, never starts a repair. A problem new to the card counts
wherever it is.

**The repair round.** Anything found goes back to the same chat (and CLI
session) as one more request, with no message of the user's in the chat
(`check::repair_request`, AI prompt `agent-repair`):

```text
The app checked the files your last answer wrote and found problems. Fix only these problems, in these files, with set_fields (or update_card); change nothing else, and keep the rest of each card as it is. Don't give "remaining" or "more": this only fixes your last answer. A problem you can't fix without changing what the user asked for: leave it and say why.

card/ash_hound.toml (Ash Hound):
- warning (etb-wording): Modern templating says "enters", not "enters the battlefield". Fix: Use "enters"
- warning (art-prompt-style): Art prompt has style words ("oil painting", "sepia ink"): an art prompt says only what is in the picture; …

How to fix art-prompt-style: Rewrite each card's art_prompt to describe only the content. …
```

Each problem says error or warning, its id (`parse`, `text-fit` or the
lint's), its message and its fix (the lint's fix, or what to shorten);
at most 40 are listed. Its answer goes through the usual pipeline: its
own list of changes, written at once, its own history commit and its
own **↶ Undo this reply**. Undoing the first answer still puts back the
text from before it (the repair's change is then undone with it; the
history has both).

**Limits.** At most one repair round per answer
(`check::REPAIR_ROUNDS`); the repair's answer is checked again, against
the files as they were before the first answer, and what is left then
only shows: under the answer, and in Issues as before. A repair never
starts another, a repair round that fails or makes nothing just ends,
and Stop ends it as any answer.

**In the chat**, as notes under the answers, like a round's status:

- under the answer: "Checked the changes: 2 problems, asking the agent
  to fix them";
- while the repair runs, its status: "Fixing 2 problems… 0:04";
- under the repair's answer: "Fixed 2 problems", "Fixed 1 of 2 problems.
  1 problem left: card/ash_hound.toml: Art prompt has style words…" or
  "2 problems left: …".

**Big jobs.** Each round is checked and repaired after its changes are
written and before the next round is asked for (the run's strip says
"Round 3 · … · checking the last round's changes" meanwhile). So the
next round's model sees the fixed files, and a repair never piles up
problems from many rounds into one request. The repair isn't one of the
job's rounds: it counts for neither the job's progress nor its
safeguards, and its changes aren't in the job's list of what was done.
Queued messages wait for the repair too.

The stub takes part, for trying it and for tests: "create a sloppy red
creature named Ash Hound" makes a card with old wording and style words
in its art prompt, "… wordy …" one whose text is too long to read, and
it answers a repair round by fixing what it lists (`agent/stub_repair.rs`;
the scripted stub's `Step::Sloppy` and `Step::Unfixed`).

## The set's own checks

A set's `checks.toml` ([checks.md](checks.md)) holds rules of its own
that run as lints, so the agent works with them as with the built-in
ones:

- **The request** has a section, "The set's own checks
  (checks.toml)", that says how to write a check and lists the set's, a
  line each (`- no-hexproof-at-common (warn): No hexproof at common`),
  with the file's mistake when it has one (`agent/custom_checks.rs`).
  The open card's lints include the checks' lints.
- **Writing checks.** "Add a check that commons have no hexproof"
  gives a `set_check` action, the check's keys as in the file:

  ```json
  {"type": "set_check", "id": "no-hexproof-at-common", "severity": "warning", "message": "No hexproof at common", "fix": "Use ward {1}, or make it uncommon.", "rarity": "common", "forbid_words": ["hexproof", "shroud"]}
  ```

  It adds the check, or replaces the one with that id whole (its comment
  above it stays); `{"type": "remove_check", "id": "…"}` takes one out.
  The answer's list shows one row for the file, "Checks: checks.toml",
  with a line per check added, changed or removed; several in one answer
  build on each other. A check that is wrong (an unknown key, a pattern
  that isn't a regular expression, nothing to check) isn't written, and
  the answer's errors say why, as Issues would.
- **The check of its changes** counts the checks' lints as any others:
  a new error or warning of a check on a card the answer wrote starts
  the repair round, listed as `- warning (no-hexproof-at-common): No
  hexproof at common: uses “hexproof”. Fix: Use ward {1}, or make it
  uncommon.` An old one counts once the answer changed a field the check
  is about (the rules text for `forbid_words`, the mana cost for a mana
  value, the field of a pattern, …). A `checks.toml` the answer wrote
  with a mistake is a problem of that file.

## Reviewing answers before writing them

Settings ▸ Agent ▸ **Review answers before writing them**
(`review_answers`, off by default, [settings.md](settings.md)) adds one
pass before an answer's changes are written: the model reviews its own
draft and returns a corrected one (`agent/self_review.rs`, AI prompt
`agent-self-review`). It costs a second answer each time, so it is off
unless you want the extra care.

**How it goes.** When the answer to your message arrives and its actions
block parses, nothing is written yet. The app sends one more message in
the same chat and CLI session, with no message of yours in the chat;
meanwhile the status says **Reviewing the answer… 0:12** (none of the
review's text streams in). The message has your request, the whole
draft (its actions block too, up to 30,000 characters) and what to
verify:

1. the request is fulfilled exactly: every card, field and change asked
   for, with the names, counts, colors and rarities asked for, and
   nothing else;
2. modern Oracle templating;
3. numbers from the set's facts, goals and card list, not the model's own
   counting;
4. consistent with the lore, the set's own rules, creature types and
   keywords, and the existing cards;
5. no card breaks the set's own checks ([checks.md](checks.md)) or the
   lints.

The model answers `NO CHANGES`, or a sentence on what it corrected and
the whole corrected actions block (every action, changed or not), which
replaces the draft's. Then the answer goes the usual way: its list of
changes, written at once, checked, and repaired once if the check finds
problems ([Checking the agent's changes](#checking-the-agents-changes)).
The chat shows the draft's text with a note under it:

- "Reviewed before writing: no changes.";
- "Reviewed before writing: corrected the answer. Used “enters”, and
  made the third card common as asked.";
- a review whose actions don't parse, or that fails, leaves the draft as
  it came: "Reviewed before writing: the review's actions didn't parse,
  so the first answer is written." / "Couldn't review the answer (…); it
  is written as it came."

**What isn't reviewed.** An answer with no changes (only text, or only
opening a card), one whose actions block was cut off or broken (it gets
the usual retry instead), a request for a fresh value of one field, a
repair round, and big jobs: an answer that says something is
`"remaining"` and the job's follow-up rounds
([Big requests](#big-requests)). A job's rounds are batches of one
request; reviewing each would double the time and tokens of a run that
can be hundreds of rounds, and a batch can't be judged against the whole
request anyway. The mechanical check and repair still runs after every
round, which catches what is checkable (templating, the set's checks,
text fit).

Stop ends the review with the answer (nothing is written). The stub
answers a review with `NO CHANGES`. The eval suite measures what it
gains: `agent-eval --self-review on|off`
([agent-evals.md](agent-evals.md#the-self-review)). On ten cases (five
of them the hard ones) that already scored 100 without it, every review
kept the answer, at about twice the input tokens and a third more time;
hence off by default.

## Queued prompts

While a chat's request is under way (its follow-up rounds and writing its
changes included), **Send** (`↵`, the button reads **Queue ⏎**) queues the
message instead of sending it, and the composer clears for the next one
(`agent/panel/queue.rs`). The files it references with `@` are taken when
it is queued.

- Queued messages show above the composer, "Queued · 1", "Queued · 2",
  each with its first line, **✎** (back into the composer; text already
  there takes its place in the queue) and **×** (remove). The pending
  status says how many: "Thinking… 0:42 · 2 queued".
- A queue belongs to its chat: switching chats leaves it there, and it
  goes on in the background like the chat's answer.
- When the request is done, its last round in and its changes written,
  the next queued message goes as if just sent: built from the set as it
  is then, so it sees what the answer changed.
- A failed request doesn't hold the queue up; its error shows as usual.
- **Stop** stops the current request and pauses the queue: nothing more
  starts until **Resume queue (2)** under the queued messages. Sending a
  message yourself while the chat is idle sends it at once.
- The queue is saved with the chat (`queue` in its JSON file). Reopened
  after a restart or a set switch, it waits for **Resume queue**.

## Chats

Each set keeps its chats in `<set>/.mtg/agent/chats/<id>.json`
(`agent/threads.rs`), one JSON file per chat: its title (the first line of
its first message), when it was started and last used, and each message
with its time, the backend that answered, the chips of what it changed
(with the text from before, so "↶ Undo this reply" still works after a
restart), its list of changes, a balance check's real cards and
the files a message referenced with `@`; the backend and model the
chat's header picked; its queued messages ([Queued prompts](#queued-prompts));
and its CLI session and summary ([Sessions and compaction](#sessions-and-compaction)).
Paths in it are relative to the set. A chat is saved after every message;
an empty one isn't saved at all.

- Opening a set (or switching back to it) shows its most recent chat.
  Reopening Play Mode starts a new chat in both Constructed and Limited.
  Older conversations are still in **Chats**. Switching modes without
  closing the window keeps the current chat in each.
- **+ New chat** in the panel's header starts an empty one; **Chats ▾**
  lists the set's past chats, newest first, with how many messages they
  have and when they were last used. Click one to open it; **×** deletes
  it (the file is removed, not archived). In a narrow panel they are
  **+** and an icon, named in their tooltips.
- Each chat has its own answer on its way: switching chats (Chats ▾, +
  New chat) doesn't stop it. The chat waits in the background (in
  memory, its messages saved as usual) and the answer lands in it and in
  its file, its changes written, whichever chat is shown; two chats can wait at once. **Chats ▾**
  shows "1 thinking…" beside it while other chats wait and a dot when one
  has an answer not read yet; in the list a waiting chat reads
  "thinking…" and an unread one has a dot. Only **Stop** cancels an
  answer, the shown chat's (`agent/panel/run.rs`). Deleting a chat stops
  its answer.
- Switching sets stops every chat's answer (each says "Stopped."): an
  answer applies its changes to the set that is open, so it can't finish
  in another. Quitting stops them too and kills every CLI the agent, the
  Play Mode bots or the art started, with what each started in turn
  (`cli_process::kill_all`; quitting doesn't drop the tasks that would
  kill them).
- `.mtg/` is neither in the set's history nor shared on GitHub (it is in
  the set's `.gitignore` and the history's `info/exclude`), so chats stay
  on this computer: a collaborator doesn't see them, and a copied or
  downloaded set starts without them.

A message that starts a CLI session (and every request of the stub)
sends its chat; later messages of a session don't, the session has it
([Sessions and compaction](#sessions-and-compaction)). What it sends
has a budget of 120,000 characters
(`threads::HISTORY_CHARS`, applied once, by `threads::capped_history`
when the prompt is built): the newest messages go whole, the user's and
the agent's alike and any number of them, as long as they fit together,
so a pasted text the next message refers to ("copy the clothing from
above") arrives all there. The messages before the first that doesn't
fit become one summary: a line per earlier request of the user (the last
12, each cut at 90 characters) and the fields the older answers changed,
with their values before and after and whether they were undone (the
last 30; the answers' prose isn't repeated). Only a newest message over
the budget by itself is cut, ending `… [cut: 1784 more characters of this
message not shown]` so the agent knows it is incomplete. A new session
for a chat over the budget gets a summary the model wrote instead of
that mechanical one ([Compaction](#compaction)). Each answer goes
to the model with its changes (`threads::changes_note`: from its list of
changes with whole values cut at 300 characters, else from its chips).
The app's errors go too, labeled "App (error): …" beside "User: …"
and "You: …" (`threads::speaker`), and count toward the budget like any
message, so the agent can put right what didn't apply ("There is no card
file x.toml. Did you mean …?"); the mechanical summary leaves them out.
A request for a fresh value of one field sends no chat at all.

### Earlier versions

The chat isn't the record of a card's old values; the set's history is
([development.md](development.md#history)). Each message carries the
recent versions of the cards it is about (`agent/card_history.rs`): the
open card, then cards referenced with `@`, then cards whose names it
mentions, three at most. Per card, its last 12 versions newest first,
each with when, whether the agent or the user made it and the fields it
changed, before → after (values cut at 400 characters, 5,000 characters
a card); versions that change no field are left out. Edits the history
hasn't committed yet (it commits a burst of edits 5 s after the last,
`card::history::commit_due`) come first, against the card as its tab
has it:

```
# Earlier versions (the set's history, newest first: when, by whom, and each field the version changed, before → after)
## kilnwick_fanatic.toml
- 2 h ago, your change: flavor_text: "The kiln remembers every name." → "Burn bright, burn brief."
- 1 d ago, by the user: its first version in the history
```

The system prompt tells the model to take an earlier value from there
("bring back the previous flavor") and make it as any edit, rather than
ask for it. The panel reads the versions with
git off the main thread when the message is sent (`panel/run.rs`); a
request for a fresh value of one field doesn't carry them.

## Memory

Besides the chat, the agent remembers a set through its history and two
files of its own (`agent/memory/`): what changed lately and why, who
wrote each field, which of its changes the user rejected, and the
[Agent Instructions](#agent-instructions). The panel reads them with git off the main thread when a message
is sent, with the [earlier versions](#earlier-versions)
(`memory::collect`); each is a part of the request
([Choosing what goes in full](#choosing-what-goes-in-full)) only when it
has something to say, so a set without a history or instructions pays nothing
for it. The system prompt says what each means.

### Recent changes

The set's last 8 history commits of the past 7 days that touched cards,
lore pages, keywords, art styles or the Agent Instructions, newest first
(`memory/recent.rs`, from the commits [Set News](features.md#set-news-n)
reads): when, who (the user, a collaborator, or the agent's answer to
the request in its `Prompt` trailer, [Who asked, and which
AI](#who-asked-and-which-ai)), and per file (4 at most) whether it was
new, archived or renamed and the fields it changed, before → after
(values cut at 120 characters). An Undo says so; a commit that only
adds many files (the set's first snapshot, an import) is left out. At
most 4,000 characters:

```
# Recent changes (the set's history, newest first: when, who, the request each came from, and what it changed, before → after; a follow-up such as "do the same for blue" means the latest of these)
- 5 min ago, your answer to "Rewrite the red commons' flavor text as quotes from Ysolde, the harbor warden" (asked by the user):
  - card/lightning_bolt.toml (Lightning Bolt): flavor_text: "The sparkmage shrieked, …" → "\"The storm keeps no ledger. I keep it for her.\"\n—Ysolde, harbor warden"
```

So "Nice. Do the same for blue." works in a new chat, or after the
chat that made the red change is gone. What a commit changed is read
once per process (a commit never changes); a resumed session gets the
part again only when a commit changed it (it is hashed without its
times).

### Who wrote what

For the open card and each card the request carries whole, the app
works out who wrote each field's current text from the card's last 20
versions (`memory/authorship.rs`): the author of the newest version
that changed it, else of the card's first version. Edits not yet
committed are the user's, and so is the text an Undo puts back. A card
both wrote some of gets a line under its TOML naming the user's fields
(a card only one of them wrote gets none):

```
Written by the user (keep their text unless the request asks to change these fields): name, flavor_text
```

The system prompt asks the model to keep that text exactly unless the
request asks to change the field (by name, or the whole card: "rework
this card") and to make its change in the other fields. The result is
kept per card version (its newest commit and its text now), so a
message costs one `git log` of all the cards it shows (a shared set's,
one per card at the same time), and the versions not read yet come in one
`git cat-file --batch`. The [repair
round](#checking-the-agents-changes) says the same for each file with
problems ("(Written by the user: flavor_text. Leave these as they are
unless the problem is in one of them; fix it in your own fields
first.)"), so fixing text that doesn't fit shortens the agent's own
rules text before the user's flavor text.

### Rejected changes

An agent change the user undid (↶ Undo this reply, an "Undo Agent: …"
commit), or a field of it the user rewrote within two hours, is recorded
as a negative example in `.mtg/agent/memory.json` (on this computer
only, as the chats are): the card, the field, what the agent wrote, what
the user kept, how (undone or rewritten) and the request it came from
(`memory/rejected.rs`). It is found in the set's history, so an Undo,
an edit in the card's tab and one in another program all count; each
commit is read once. A Redo ("Redo Agent: …") takes the rejection of the
Undo before it back, and the text is the agent's again; undone once more, it
is rejected again (the file keeps the commits it read and the last
100 rejections). Fields the app rewrites by itself never count, as they
say nothing about what the user wants (`rejected::APP_WRITTEN`): the
collector number (renumbering moves a new card from the next free
number to its sorted place), `art` and `card_image` (a generated art
version is set as the card's art; moving, renaming or deleting files
rewrites the paths), `printed_art` and `parts` (deleting a version or a
part override takes its number out); older records drop them when
read. The request carries the 3 most relevant: those of the
open card and the cards in full, then those of a field the message
names ("flavor", "rules", "art prompt", "name"), newest first; others
only from the past day:

```
# Rejected before (your changes the user undid or rewrote soon after: don't make them again; follow what the user kept)
- Kilnbound Acolyte (card/gravecall_acolyte.toml) flavor_text, asked "Make a black common creature for the BR sacrifice deck": you wrote "The acolytes sing as they fall."; the user kept "\"Kneel, and the kiln will remember your name.\""
```

When the same kind of edit comes up 3 times (the same field shortened,
lengthened, emptied or undone), the panel suggests an instruction for
the [Agent Instructions](#agent-instructions) above the composer
(`panel/memory.rs`):

> You shortened the agent's flavor text 3 times.\
> Suggested instruction: “Keep flavor text short: 12 words at most.”\
> Agent Instructions are standing instructions sent with every AI
> request for this set, so the agent follows them from now on. They're
> kept in notes.md in the set's folder, where you can view and edit them.\
> **Add to Agent Instructions** · **Not now** · **Open notes.md**

The first line says why; the instruction is written to the agent and
reads plainly as it is ("Don't change rules text unless asked.", "Leave
art prompts empty unless asked.", "Write fuller rules text: at least 20
words."), never about "the user". **Open notes.md** shows once the file
exists. A plain rewording (the text changed but neither shorter,
longer, emptied nor undone) suggests nothing: the app can't tell what
the rule would be. Nothing is added by itself; either answer is
recorded, and that instruction isn't suggested again. The panel looks
again after each history commit. Added, the instruction is a line in
`notes.md`, a history step of its own ("Add an Agent Instruction to
notes.md"), and a note in the chat.

### Agent Instructions

Agent Instructions are the user's standing decisions for the set, kept
in `notes.md` in the set's folder
([set-format.md](set-format.md#agent-instructions)); the file kept the
name it had when they were called the set notes, so older sets read the
same. The app only ever calls them Agent Instructions. Every request
carries it in full near the top, right after the set's own rules (lore
pages marked `Agent: always`, [lore.md](lore.md#the-agent-and-lore)),
where it changes least, for the prompt caches; cut at 8,000 characters
with a note. The system prompt asks the model to follow it and, when
the user states a decision for the whole set ("from now on…") or asks
to save the chat's decisions, to propose lines with an action:

```json
{"type": "update_notes", "add": ["Flavor text stays under 15 words."], "remove": ["an outdated line, as written"]}
```

`add` appends list items (a line the file already has, in any case,
isn't added twice), `remove` takes lines out by their text; the user's
own text and order stay. It is written as the dictionary is: a review
item labeled Agent Instructions ("Update notes.md", "1 instruction
added" and each line), a chip and **↶ Undo this reply**; no tab opens.
A chat with three messages of the user's offers **✎ Save this chat's
decisions as Agent Instructions** above the composer, its tooltip
saying what they are: it asks the agent to draft the chat's decisions
as one `update_notes` ([AI prompt: Save this chat's decisions as Agent
Instructions](#the-ai-prompts-page)), shown in the chat as "Save this
chat's decisions as Agent Instructions", and the answer is written with
Undo like any other. The file is the user's, in the set's history and
shared on GitHub with the set. Lore pages marked `Agent: always` stay
the place for the world's rules (names, wording); Agent Instructions are
for decisions about the cards.

## Sessions and compaction

Each chat goes on in a session of the CLI that answers it, as a
conversation in Claude Code or Codex does (`agent/session/`), so a chat
can go on for as long as the CLI's own context management allows:

- **The first message** of a chat starts a session with the whole
  prompt, as every message did before (the request context, the chat so
  far and the message): `claude --session-id <a new UUID>`, or `codex
  exec` keeping its session (its id comes in the `thread.started`
  event). The session is kept in the chat's file (`session`: the CLI,
  its id, the set folder, a hash of the system prompt, how many of the
  chat's messages it has seen, and a hash of each part of the request it
  saw).
- **Later messages** resume it (`claude --resume <id>`, `codex exec
  resume <id>`; [the commands](#codex-cli-agentcodex_clirs-the-default))
  and send only what changed (`agent/session/diff.rs`): each section of
  the request context (set.toml and the goals, the set's own rules, the
  card list, the gaps, the language, the dictionary, the wording, the
  lore, the art styles, the keywords, the print files, the earlier
  versions) in full when it differs from what the session last saw,
  else one line, "# The card list: unchanged since your last message";
  a section gone since (the goals removed) says "none now" once. The
  open card, its lints and the files referenced with `@` go every time.
  Then the chat's messages the session hasn't seen (a note the app
  added, such as "Undid that reply", a balance check's real cards, a
  message whose answer failed, the app's errors, such as an action of
  its last answer that didn't apply, as "App (error): …"), and the
  changes of its earlier answers
  as they are now when it hasn't seen them so (the last answer's, which
  are known only after it; one undone or rejected since), then the
  message. Never the conversation so far.
- Sections are compared by hash, not kept as text: a session needs only
  to know whether its copy is current, and the chat's file stays small.
  The earlier versions are hashed without their times ("5 min ago").
- A big job's follow-up rounds and a balance check's verdict go on in
  the chat's session. A request for a fresh value of one field, an AI
  merge and the stub stay one-shot (`--no-session-persistence`, `codex
  exec --ephemeral`). A chat has one answer on its way at a time
  (`agent/panel/run.rs`; a message sent meanwhile is queued), so a
  session never gets two turns at once.

### A new session for a chat

A chat with messages goes on in a **new** session, seeded from its
file, when its session can't go on: it is another backend's (the header
switched Codex ↔ Claude), the set folder moved, the app's system prompt
changed (a session keeps the instructions it started with), the chat
has none yet (a chat from before sessions), or resuming fails because
the CLI doesn't have the session any more ("No conversation found with
session ID", "no rollout found") or its context is full ("Prompt is too
long", "Codex ran out of room in the model's context window"). A resume
that fails so is tried again once, in a seeded session; any other
failure is shown as before. The answer then says so in a small line
under it: "New Codex session, continued from this chat", with "(the
last one was full)" or "(the last one was gone)" when a resume failed.

The seed is the whole prompt with the chat within the 120,000-character
budget ([Chats](#chats)), the app's errors in it and counted as there:
all of it when it fits; else the chat's summary and the messages after
it, when they fit; else a new summary first.

### Compaction

While a session lives, the CLI owns its compaction: Claude Code
compacts a session's context by itself, in `-p` too (it fails with
"Prompt is too long · automatic compaction failed" only when that can't
make room; its `--autocompact` flag sets the window), and Codex does too
(`model_auto_compact_token_limit` in its config; when that isn't enough:
"Codex ran out of room in the model's context window"). Either error is
a full context: a new session, seeded. Checked by hand (Claude Code
2.1.326 with Haiku, Codex 0.171.0 with gpt-6.2-astra), as the app runs
them: a Claude session compacted four times (167,000 tokens to 36,000
the first time) and a Codex one ran to 268,000 tokens and came back to
105,000, each still knowing its first message. Codex keeps the user's
messages word for word (256,000 characters of them, the newest first)
and compacts its own side; Claude Code summarizes both.

The chat's file is the full record; it keeps every message. When a
seed doesn't fit the budget, the app compacts, modeled on OpenClaw's
(`agent/session/compaction.rs`):

- The older messages, all but the newest that fit 104,000 characters
  (the rest of the budget is the summary's), are summarized by one
  one-shot call to the same CLI ([AI prompt: Chat
  summary](#the-ai-prompts-page)): each request with what came of it,
  card file names, exact field values, decisions and preferences, and
  the user's requests still open. It reads the app's errors too,
  labeled as in the request ("App (error): …"). A request stays
  together with its answer and the app's errors after either (up to the
  next request), all summarized or all whole: the newest whole when it
  is the request the split falls in. The call reads the chat's
  summary so far and up to 300,000 characters of messages.
- The summary is kept in the chat's file (`compaction`: the messages it
  stands for, its text, when, and the CLI that wrote it), and the new
  session gets it, then the newest messages whole. The answer's line
  adds "· earlier messages summarized". The next new session reuses it
  while the messages after it fit, and summarizes again (from it) when
  they don't.
- When the summary call fails, or comes back empty, without its last
  line ("END OF SUMMARY": it was cut off) or with actions, the older
  messages go as the mechanical summary instead (a line per request,
  the fields changed), and nothing is kept: "· earlier messages
  shortened (summarizing them failed)".
- When there is nothing older to summarize (the newest request, with
  its answer and errors, is over 104,000 characters by itself), there is
  no summary call: the messages go as when it fails, the one over the
  budget cut ("… [cut: N more characters of this message not shown]"),
  the chat's summary kept as it was and nothing new kept: "· a long
  message cut to fit".
- Codex can read the set's folder (read-only), so a seeded session that
  had messages summarized is told the whole chat is in
  `.mtg/agent/chats/<id>.json`, the one file it may read, for the exact
  words of an earlier message. Claude has no tools.

The CLIs keep their sessions where they keep any: Claude Code under
`~/.claude/projects/<the set folder>/`, so they show in `claude --resume`
only when it is run in the set's folder; Codex under `~/.codex/sessions/`,
marked as `exec` sessions (`codex exec`'s, not an interactive
conversation's).

### A message too long

One message of the user's can be 100,000 characters
(`threads::MESSAGE_CHARS`, what a file referenced with `@` may be). The
composer checks its text as it changes and on Send
(`panel/run.rs`, `check_length`). Over that, nothing is sent, queued or
written to the chat's file; the text stays to be shortened, and a line
under it says "Too long to send: 1,204,331 characters, and a message can
be 100,000 at most. Shorten it, or save the text as lore pages and
reference them with @." Nor does such a text take a queued message's
place ([Queued prompts](#queued-prompts)).

The CLIs take far more in one message, but not in a way a chat can count
on (by hand, the versions above). Claude Code sends anything up to the
model's context (1,000,000 tokens with Haiku) and past it sends nothing:
"Prompt is too long · … A single-exchange conversation cannot be
compacted". Codex took a message of 1,000,000 characters whole, and at
its next compaction kept the first and last 128,000 with "…186025
tokens truncated…" between, without a word to the user. With the limit,
one message by itself always fits a new session's newest messages whole
(104,000 characters); a request with its answer and the app's errors can
still be over ([Compaction](#compaction)).

## Art waits for the agent

The Codex agent and Codex art use the same signed-in ChatGPT account,
and art runs going at the same time slow an answer down a lot: a
one-line edit took over six minutes with four art runs going, 15 seconds
without. So the agent goes first (`art/gate.rs`): while any chat waits
for an answer (whichever backend answers, its follow-up rounds
included), the Codex art backend starts no new run.

- Runs already going finish; the next ones wait, and start as soon as no
  chat waits any more: after the answer, an error, **Stop**, deleting the
  chat or switching sets. Waiting doesn't count against a run's 5
  minutes ([art.md](art.md#codex)).
- Art the agent asks for itself (`generate_art`) during a request with
  follow-up rounds starts after the last round (the hold is kept while a
  round's changes are written, before the next).
- The pending status says what art does: "· art is generating (3
  images)" for runs going, "· art waits for the answer (2 images)" for
  runs held back, "(2 images, 1 waiting)" for both (`run::pending_status`).
- The other art backends (OpenAI, fal.ai, mflux, placeholder) don't wait,
  nor does `generate-art` without a window (it has no agent).

## Card links

The set's cards in an answer's text are links: a click opens the card as
a click in the tree does (one archived since: the Archive tab;
`agent/card_links.rs`, `agent/panel/links.rs`). The system prompt asks
the agent to write each card, lore page or keyword it names as
`[[Card Name]]`, shown without the brackets (a name the set doesn't have
is plain text); a Markdown link to a set file (`[the giant](card/giant_of_hesterslid.toml)`)
links it too. Older answers and plain mentions are found by name:

- a card's name, any face's and its translations (`Giant of Hesterslid`,
  `Jätten i Hesterslid`), a lore page's title and other names, a
  keyword's (from `keywords/`, its translations too); a card's name wins
  over a page's of the same name;
- file names: `card/giant_of_hesterslid.toml`, `giant_of_hesterslid.toml`,
  `lore/world.md` (or `world.md`, `characters/keiga.md`);
- matched ignoring case and accents (`card::fold`: "Jatten" finds
  "Jätten"), only as whole words ("Islands" isn't "Island");
- not in code (fenced blocks, `inline code`), URLs, images or links
  already there;
- names under three letters, and single common words ("Flying",
  "Draw", "Land", the evergreen keywords, `COMMON` in
  `card_links.rs`), aren't found in plain text; written as `[[Flying]]`
  they link. Real card names such as "Island" or "Counterspell" do link.

The names come from the file tree's search index (`tree_filter::Index`,
read again when the set changes), made once per read; each message's
links are kept until its text or the names change, so a long chat
doesn't match them again each frame. **Copy** copies `[[Card]]` as
`Card`. Your own messages aren't linked; their `@` chips open the file
([Referencing files](#referencing-files)).

## Copying text

Messages (yours, the agent's and errors), the changed fields under a
chip, the answer's diffs and a balance check's cards are read-only
text (gpui-kit's `TextView`, in the window's text selection;
`agent/panel/text.rs`):

- drag to select, across messages too; double-click selects a word,
  triple-click a paragraph;
- `⌘C` (or Edit ▸ Copy) copies the selection: a click in the messages
  gives them the focus, so `⌘C` copies there and not in the composer;
- right-click a message: **Copy** (the selection, or the whole message
  when nothing is selected) and **Copy Message**;
- **Copy**, beside a message's label when the mouse is over it, copies
  the whole message as text: the agent's text as the Markdown it wrote,
  then a balance check's cards, its changes (`Update: Serra Angel
  (card/serra_angel.toml)`, `(undone)` after an Undo, a line per field
  `power: 2 → 3`)
  and the chips with their changes.

The agent's messages are drawn as Markdown (bold, lists, code), the rest
as written. Symbols are drawn inline and copy as their text (`{2}{W}`):
`mana_text::to_markdown` turns each into `![{W}](<mana:W>)`, an image a
Markdown plugin draws as the symbol with `{W}` as its text.

The composer is a text area: `⌘V` pastes (several lines too), and `⌘X`,
`⌘C`, `⌘A` and undo work as in any text field.

## Backends

The header shows the backend and model in use, "Codex · gpt-6.2-sol ▾",
and switches them ([Switching models](#switching-models)). The default
comes from `agent::choose_backend` (in `crates/app/src/agent/mod.rs`),
which picks it at startup, and again whenever the Settings tab's Agent
section changes (`⌘,`, [settings.md](settings.md); no restart). The
backend setting (`MTG_AGENT` overrides it):

| Agent backend | Backend |
| --- | --- |
| `auto` (default) | The Codex CLI if a `codex` executable is found, else the Claude CLI if `claude` is, else the stub |
| `codex` | The Codex CLI (falls back to the stub, with a note on stderr, if there is none) |
| `claude` | The Claude CLI (likewise) |
| `stub` | The stub: no LLM, understands a few fixed phrasings ("help" lists them; "wait 5" answers after 5 seconds, to try chats waiting in the background; "make 30 test cards" comes in three rounds and "make 380 test cards" in 32, to try [Big requests](#big-requests)) |

### Switching models

The header (`agent/panel/header.rs`) is laid out for the panel's width: a
long model name is cut, with the whole of it in its tooltip, then
"+ New chat" becomes "+", and further down "Agent", the word "Chats" and
the menus' carets go, so nothing overlaps at the narrowest.

The header's model button (`agent/panel/model_menu.rs`) opens a menu of
each installed backend and its models (`agent/models.rs`). It is kept
short so every backend shows without scrolling: under each backend's
heading its four most common models (the first of its list below; the
current one too, ticked, wherever it is), then **More models ▸**, a
submenu with the rest and **Custom…**.

- **Codex CLI**: "gpt-6.2-astra (default)" (the `model` in
  `~/.codex/config.toml`; "Default" when it names none, and that model
  isn't listed a second time), then the models Codex lists: `codex debug
  models` (its model catalog; hidden ones left out), else its
  `models_cache.json`, else a curated list.
- **Claude CLI**: the aliases `claude --help` names for `--model`
  (`fable`, `opus`, `sonnet`; each the latest of its family), then the
  curated rest (`haiku`, the full ids such as `claude-opus-5-5`).
- **Built-in helper**: only when neither CLI is installed.
- **Custom…** (under More models) opens a field under the header to type
  any model id (`⏎` uses it); a custom model in use is listed, ticked.

The CLIs are asked once in the background when a window opens (and again
when the Settings tab checks what is installed); until then the curated
lists show. A pick applies to the shown chat from its next request on
(an answer under way finishes with the model it started with) and is
saved with the chat (`agent` in its file), so each chat keeps its own;
it also becomes the default for new chats: the backend and model
settings in `settings.toml`, as Settings ▸ Agent shows them.

### Reasoning effort

Beside the model, a second button shows the reasoning effort the shown
chat asks with, "xhigh ▾" (`agent/panel/model_menu.rs`): how long the
agent thinks; lower answers sooner. Its menu has **Default** and `low`,
`medium`, `high`, `xhigh` and `max` (`models::EFFORTS`, which both CLIs
take; Codex's `ultra` is left out: it hands work to sub-agents, which the
app turns off).

- **Codex CLI**: Default is the `model_reasoning_effort` in Codex's config
  ("Default: high (your Codex default)"), else `xhigh` ("Default: xhigh
  (default)"); the button shows the value it is. A pick is passed as `-c
  model_reasoning_effort="high"`; Default passes nothing when the config
  names one (Codex reads it), else `xhigh` (`models::codex_effort_arg`).
- **Claude CLI**: Default is Claude's own (the button says `default`) and
  passes nothing; a pick adds `--effort <effort>`. A `claude` whose
  `--help` doesn't name `--effort` (too old for it) gets no button and no
  flag.
- **Built-in helper**: no button.

With no pick (Default, and the reasoning effort setting empty), a request
of some kinds asks for its own effort: `high` to translate and for flavor
text, `medium` to fix lints, rename and for print runs; design, balance,
lore and other requests leave it to the CLI ([A setup per kind of
request](#a-setup-per-kind-of-request)). A pick always wins.

A pick is kept as a model is: for the shown chat from its next request
on, saved with the chat, and as the default for new chats (the reasoning
effort setting, `MTG_REASONING_EFFORT`; [settings.md](settings.md#every-setting)).
Picking another model keeps the effort.

While the stub answers, the panel shows one line above the composer,
"✦ AI off · simple commands only" with **Set up AI →**, and each of the
stub's replies ends with the same link; both open the Connect an AI page
([settings.md](settings.md#connecting-an-ai)). A real backend hides them
(`agent/panel/setup_link.rs`). The actions that need an AI are locked
meanwhile ([features.md](features.md#without-ai)).

### Codex CLI (`agent/codex_cli.rs`), the default

Uses the locally installed and signed-in [OpenAI Codex](https://github.com/openai/codex)
CLI (`codex login`), so no API key is needed. `codex` is looked up on
`PATH`, then at `~/.bun/bin/codex`, `/opt/homebrew/bin/codex` and
`/usr/local/bin/codex` (an app started from Finder has a short `PATH`).
For a chat's first message it runs:

```
codex exec --json --skip-git-repo-check --sandbox read-only \
  -c approval_policy="never" -c notify=[] \
  -c mcp_servers.<each configured server>.enabled=false \
  --disable plugins --disable apps --disable hooks --disable computer_use … \
  [-c mcp_servers.mtg_set.command="<this app>" -c mcp_servers.mtg_set.args=["mcp","--set","<set folder>"] \
   -c mcp_servers.mtg_set.enabled_tools=[…] -c mcp_servers.mtg_set.default_tools_approval_mode="approve" …] \
  -c developer_instructions=<prompt::SYSTEM_PROMPT + "don't use tools"> \
  -C <set folder> [-m <Codex model>] [-c model_reasoning_effort="<effort>"] -
```

and for later ones, in the chat's session ([Sessions and
compaction](#sessions-and-compaction)), in the set folder:

```
codex exec resume --json --skip-git-repo-check -c sandbox_mode="read-only" \
  -c approval_policy="never" <the same isolation> \
  -c developer_instructions=<…> [-m <Codex model>] [-c model_reasoning_effort="<effort>"] <session id> -
```

(`codex exec resume` takes no `--sandbox` or `-C`: the sandbox is the
`sandbox_mode` key, and the folder is the process's), with the user
prompt on stdin. A request for a fresh value of one field and a merge
run the first form with `--ephemeral`, keeping no session. The system prompt goes in as Codex's
developer instructions; the user's `~/.codex/config.toml` still applies
for the sign-in and, unless the header picks them, the model and
reasoning effort, but the run is isolated from the rest of it:

- the sandbox is read-only and approvals are never asked for, so Codex
  can't write or run anything that changes files: the app makes the
  changes from the answer's actions block;
- no `notify` hook runs;
- every MCP server in the config (`$CODEX_HOME/config.toml`, else
  `~/.codex/config.toml`) is turned off by name (`-c mcp_servers={}`
  doesn't work: overrides merge into the config's table). A server whose
  name needs quoting can't be named in a `-c` path, so it stays on, with a
  note on stderr;
- with the [tools](#tools) on, the app's own read-only server, `mtg_set`,
  is the one MCP server, with only its tools enabled and no approval
  asked for them (`agent::tools::codex_args`); the shell is turned off
  (`--disable shell_tool --disable unified_exec`, those Codex knows), so
  it reads only through those tools, inside the set, and the developer
  instructions say so (a seeded session then isn't told where its chat's
  file is: it couldn't read it). Without the tools, the instructions say
  not to run commands or read files at all;
- plugins (and the MCP servers they bring), apps, hooks, browser and
  computer use, sub-agents and memories are disabled with `--disable`.
  Codex refuses to start on a feature name it doesn't know, so only the
  names `codex features list` prints (asked once per run of the app) are
  passed.

Login is untouched: no separate `CODEX_HOME` is used, because Codex
refreshes and rewrites `auth.json`, and a copy would leave the user's
sign-in with a spent refresh token. A chat's session is kept in Codex's
session list as an `exec` session. The art backend's Codex runs (`docs/art.md`, "Codex") use the same
isolation, with image generation on and the shell off.
Codex's JSONL events hold whole messages, not deltas, so the answer shows
in the panel when Codex has written it (the dots animate until then); the
last message is the answer.

- The Codex model setting (`MTG_CODEX_MODEL`) picks the model (default:
  none passed, so Codex's configured default). The header shows it, or
  `default`.
- The reasoning effort setting (`MTG_REASONING_EFFORT`) picks the effort
  (default: Codex's configured one, else `xhigh`;
  [Reasoning effort](#reasoning-effort)).
- The codex executable setting (`MTG_CODEX_BIN`) points at another
  `codex`.

A message took 6–11 seconds in testing (the configured default model, on
a fast service tier); a slower model or a higher reasoning effort takes
longer, and so does Codex art going at the same time, which is why it
waits ([Art waits for the agent](#art-waits-for-the-agent)).

### Claude CLI (`agent/claude_cli.rs`)

Uses the locally installed and signed-in [Claude Code](https://claude.com/claude-code)
CLI, so no API key is needed. `claude` is looked up on `PATH`, then in
`/opt/homebrew/bin`, `/usr/local/bin` and `~/.claude/local` (an app started
from Finder has a short `PATH`). For each message it runs, in the project
folder:

```
claude -p --output-format stream-json --verbose --include-partial-messages \
  --model sonnet --system-prompt <prompt::SYSTEM_PROMPT> --tools "" \
  --setting-sources "" --strict-mcp-config --disable-slash-commands \
  [--mcp-config '{"mcpServers":{"mtg_set":{"type":"stdio","command":"<this app>","args":["mcp","--set","<set folder>"]}}}' \
   --allowedTools mcp__mtg_set__read_card,mcp__mtg_set__search_cards,…] \
  --session-id <a new UUID> | --resume <the chat's session id> | --no-session-persistence \
  [--effort <effort>]
```

with the user prompt on stdin: `--session-id` for a chat's first
message, `--resume` for later ones ([Sessions and
compaction](#sessions-and-compaction)), `--no-session-persistence` for a
fresh value of one field or a merge. Every flag but those goes every
time; the system prompt too, though a session keeps the one it started
with (a new one starts a new session). `--fork-session` (a new id for
each resumed turn) and `--name` aren't used: the chat keeps one id. Every built-in tool is off and no settings, hooks,
MCP servers or `CLAUDE.md` files are loaded: the CLI only produces text,
and the app makes the changes. With the [tools](#tools) on, the app's
own read-only server is the one MCP server (`--mcp-config`, with
`--strict-mcp-config` keeping out every other), `--allowedTools` allows
its tools and nothing else, and the system prompt gets the tools'
paragraph. The process runs on a thread of its own, so
the window never waits for it.

- The Claude model setting (`MTG_CLAUDE_MODEL`) picks the model (default
  `sonnet`; `haiku` is cheaper and faster, `opus` stronger).
- The reasoning effort setting (`MTG_REASONING_EFFORT`) adds `--effort`
  when one is picked (default: none, Claude's own;
  [Reasoning effort](#reasoning-effort)).
- The claude executable setting (`MTG_CLAUDE_BIN`) points at another
  `claude`.

A message costs about one cent with Sonnet and takes 10–40 seconds.

## Tools

With Settings ▸ Agent ▸ **Let the agent look things up** on (the
default; `tools` in `[agent]`, `MTG_AGENT_TOOLS`;
[settings.md](settings.md#every-setting)), the agent has read-only
tools while it answers, so it can look things up instead of relying only
on what the request carries. They come from a small MCP server that is
part of the app (`agent/tools/`): the CLI starts it as
`mtg-ai-set-creator mcp --set <set folder>` (the same executable, a
hidden subcommand; [cli.md](cli.md#mcp)), and it speaks the MCP stdio
protocol (JSON-RPC, a message per line: `initialize`, `tools/list`,
`tools/call`, `ping`; `agent/tools/server.rs`, no SDK). Each tool is
marked read-only:

| Tool | What it answers |
| --- | --- |
| `read_card` | A card's whole TOML, by file (`bolt.toml`, `red/bolt.toml`) or name |
| `search_cards` | The set's cards matching every filter given (`text`, `name`, `type`, `color` as WUBRG letters, `colorless` or `multicolor`, `rarity`, `mana_value`, `keyword`), a line each: file, name, cost (and the colors when it does not tell them: `{0} (0) red`), type line, rarity, power and toughness, rules text |
| `read_lore` | A lore page, whole (`characters/keiga.md`) |
| `search_lore` | The lore pages whose path or text mentions the words, with up to three of their lines |
| `lint_card` | The app's lints (`card::lint::lint_for_set`) for a card of the set or for proposed TOML |
| `list_lints` | Every problem on the set's cards counted by kind, with how many [the app fixes itself](#fixing-lints-exactly); each on a line for the kinds or cards asked for |
| `compare_sets` | The set side by side with [real Magic sets](#comparing-with-real-sets) |
| `check_fit` | Whether the name, type line and rules and flavor text fit at a readable size (`card_render::fit`), for a card or proposed TOML |
| `scryfall_search` | Real cards for a Scryfall query, most played first, as compact Oracle lines (name, cost, type, rarity, P/T, text) |
| `set_facts` | The [set facts](#set-facts) |
| `read_comments` | A card's whole [review thread](#flags), or which cards are flagged or have comments |
| `read_history` | What changed in a card, a page, the goals or the whole set, when, by whom and [why](#explaining-a-change-and-bringing-a-version-back) |
| `how_to` | How the actions of a topic work. The instructions sent with every message only name the less common ones (print runs, reviews and so on, `agent/guide.rs`); the agent reads a topic before it uses one. Without the tools the instructions have them whole |

Limits (`agent/tools/calls.rs`):

- Only the open set: cards are found among the set's card files, lore
  pages through `card::lore::checked_path` (nothing outside `lore/`, no
  `..`, no hidden files), and a file whose real path (a symlink
  followed) leaves the set folder is not read. Nothing is ever written.
  Each call reads the set as it is then; a card file unchanged since the
  last call (its size, modification time and inode) isn't read again, so
  a call takes 1–3 ms instead of 12–20 on a 400-card set.
- The only network is `scryfall_search`, through `agent/scryfall.rs`, as
  the balance check uses it: its User-Agent, at most 10 requests a
  second, answers cached for a day (offline, a stale one). A query is at
  most 300 characters.
- Every answer is at most 24,000 characters (longer ones are cut, saying
  how much was left out); searches give 15 lines unless `limit` asks for
  up to 40; proposed TOML is at most 40,000 characters; a request line
  over 256 KB gets an error.
- A tool that fails (no such card, TOML that doesn't parse) answers with
  an MCP tool error the model reads.

The system prompt says what the tools are for (`agent::tools::TOOLS_PROMPT`,
"AI prompt: agent-tools" on the AI Prompts page): look up cards, lore and
real-card precedent when the request doesn't carry enough, check a draft
with `lint_card` and `check_fit` before answering with it, a few calls
rather than every card, and that the tools never change the set:
changes still go only through the [actions block](#the-protocol), so
Undo, the history and the review rows work as before. The request still
carries everything it did; the tools add to it.

While the agent calls tools, the status line says what it looks up so
far, "Looking up 3 cards, 1 Scryfall search… 0:12", until its text
starts (`agent::tools::Calls`): from Claude's `tool_use` stream events
and Codex's `mcp_tool_call` items. Changing the setting starts a new CLI
session for each chat (its instructions changed).

Turned off, both CLIs run as before: no MCP server, no tools.

On by default: in the evals no case scored lower with the tools, and a
big set's card whose rules text is longer than the card list shows went
from failing to passing every time; the cost is the tokens of the calls,
most when a request leaves the agent searching
([agent-evals.md](agent-evals.md#the-lookup-tools)).

## The protocol

Every LLM backend shares two modules, so they behave the same (the eval
suite measures how well a model follows them: [agent-evals.md](agent-evals.md)):

- `agent/prompt.rs` — what the model is told. `SYSTEM_PROMPT` explains the
  card TOML (a compact form of `docs/card-format.md`: tokens, sagas,
  battles, Runes, level up cards written as their Oracle text, and the layouts
  with a second face), design guidelines
  and the action protocol (print runs and boosters too: [Print runs and
  boosters](#print-runs-and-boosters)), and that its actions are all the
  agent can do: it never claims a change that isn't in the actions block.
  `user_prompt` adds, in the order and within the budget of [Choosing what
  goes in full](#choosing-what-goes-in-full), `set.toml` and `goals.toml` (the goals, from that file
  or an older `set.toml`'s `[targets]`), one line per card
  (file, name, cost with its mana value as the rules count it, `{1}{R} (2)`, type, rarity, number, P/T, rules, whether it has
  flavor text and an art prompt, or "3 art_prompts" for a list), the
  set facts ([below](#set-facts)), when the set has goals or
  archetypes the set's goals as counts (`card::design::goals_summary`:
  which set the goals are based on, rarities, colors, types, curve) and the eight biggest gaps
  against them (`card::design::gap_summary`, e.g. "Red common: 1 of 4
  (need 3)", "Instants: 2 of 7"), the open card's full TOML, the art style each of its faces
  is drawn in (name, id and a line, as context only for its art prompt:
  "don't repeat or contradict it"; [art.md](art.md#content-not-style)) and its lints
  (`card::lint`, one line each with its fix), the earlier versions of
  the cards the message is about ([Earlier versions](#earlier-versions)), the set
  notes, the recent changes, who wrote the cards' fields and the changes the user
  rejected ([Memory](#memory)), the cards the
  request is most about in full ([below](#choosing-what-goes-in-full)),
  the last dozen messages of the thread, the lore pages marked `Agent: always` in full near the
  top ([lore.md](lore.md#the-agent-and-lore)), a digest of the set's lore (creature-type pages marked) and, in full, the open lore page and the pages the request is about
  (linked to its cards, of their creature types, named in the message; [below](#choosing-what-goes-in-full)) ([lore.md](lore.md#the-agent-and-lore),
  `agent/lore.rs`), the print runs and booster files with their status
  (`agent/print/prompt.rs`), and the new message. The card tab's "Fix lint issues" and
  the set page's "✦ Fill skeleton gaps" (up to five cards for the biggest
  gaps, with the goals; with a card type picked in the skeleton, cards of
  that type for that type's biggest color × rarity gaps,
  `card::type_skeleton`) are prompts that lean on these. The set page
  follows Fill skeleton gaps' request (`agent/panel/tracked.rs`): how
  much has streamed, then the new cards it created,
  its error or Stop; the stub waits 2.5 s before answering it, so the
  progress shows as it would.
  The system prompt says to use these numbers as they are and never
  count, average or number cards by hand, and to leave `collector_number`
  out: the app numbers new cards ([Applied changes](#applied-changes))
  and keeps the set in order. It also draws the set keywords' reminder
  text by itself, so the model leaves it out.
- `agent/actions.rs` — what the model's answer means. The answer is plain
  text, then optionally one fenced block:

  ````
  ```actions
  {"actions": [
    {"type": "create_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\n…"},
    {"type": "update_card", "filename": "shivan_dragon.toml", "toml": "<the whole card>"},
    {"type": "set_fields",  "filename": "serra_angel.toml", "fields": {"flavor_text": "…"}},
    {"type": "set_fields",  "filename": "delver_of_secrets.toml", "face": 2, "fields": {"flavor_text": "…"}},
    {"type": "open",        "filename": "serra_angel.toml"},
    {"type": "generate_art", "filename": "serra_angel.toml", "n": 1},
    {"type": "copy_art",    "from": "giant_of_uvberget.toml", "to": "the_leaning_tower_of_norrbarke.toml"},
    {"type": "create_lore", "path": "characters/keiga.md", "markdown": "# Keiga…"},
    {"type": "update_lore", "path": "world.md", "markdown": "<the whole page>"},
    {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
    {"type": "restore_archived", "id": "20261211-080102-1"},
    {"type": "update_dictionary", "lang": "sv", "set": {"glossary": {"enters tapped": "kommer in tappat"}}},
    {"type": "update_notes", "add": ["Flavor text stays under 15 words."]}
  ],
   "remaining": 9, "more": "9 more cards from the notes: A Sip of Lampblack, …"}
  ```
  ````

  `"remaining"` and `"more"` (optional) say how much and what is left of
  a request too big for one answer; `parse_reply` reads them into
  `AgentReply::remaining` (`"remaining_count"`, else `"remaining"`: a
  number, or a string starting with one, "312 cards left: …", which is
  then the `"more"` too when there is none) and `AgentReply::more`
  (absent, empty or not text: none), and the panel asks for the rest in
  follow-up rounds ([Big requests](#big-requests)). An answer cut off
  (its block breaks off, or over the 200-change cap) sets
  `AgentReply::cut_off`, how many actions it had begun; one whose JSON
  breaks partway sets `AgentReply::bad_json` (the parser's error, the
  text around the break, how many actions before it were read), and
  either keeps the whole answer in `AgentReply::raw`.

  `parse_reply` turns the block into `AgentAction`s, and checks each one
  first: file names must be plain names of existing files in `card/` (an
  answer can't write anywhere else), or of a card the same answer
  creates ([Cards an answer creates](#cards-an-answer-creates)), and every card's TOML must parse with
  the `card` crate. An action that fails is reported in the chat as an error
  and nothing is written for it; the others still apply. A file that isn't
  there is first looked for with accents folded and by card name, English
  or translated (`uvbergsjätten.toml` finds `giant_of_uvberget.toml`, when
  only one card has the name); else the error names the closest card files,
  the set's and the answer's new ones ("There is no card file
  the_leaning_tower_of_norrbake.toml. Did you mean
  the_leaning_tower_of_norrbarke.toml?", `agent/new_cards.rs`). The
  request's conversation includes the app's errors ("App (error): …"), so
  the next message can put them right. An action `type`
  the app doesn't have is named ("The agent asked for an action the app
  doesn't have: create_spoiler"). The JSON parser decides where the
  block's JSON ends, so a ```` ``` ```` inside a string (a code block in a
  lore page's Markdown) doesn't end it and text after it is ignored; the
  last block counts, and one without its closing fence still applies when
  its JSON is whole. JSON that stops partway through is reported as a
  cut-off answer, and none of the block's actions are made; other bad
  JSON is reported as invalid, and the actions that came whole before
  the break are made (`agent/answer_json.rs`), without the block's
  `"remaining"` and `"more"`. New cards without
  `art` get placeholder art in `card art/<name>.png`, drawn in the
  background once the card is written; the card shows it when it comes, and the reply's history
  commit has it. `set_fields` changes only
  the lines of the fields it sets (comments and the rest of the file stay).
  `set_fields` and `update_card` take an optional `face`: 1 the front (the
  default), 2 the first `[[faces]]` table, …, a face's name, or
  `"front"` / `"back"`; with it, `set_fields` writes in that face's table
  and `update_card`'s TOML is only that face's fields, merged into it. A
  whole `update_card` with `[[faces]]` merges face by face. `update_card` merges: fields the model leaves out keep
  their values (models drop the art path, the artist or unknown fields
  when rewriting a card), and only a field set to `""` is removed. A reply
  makes at most 200 changes and 8 images (`actions::limit`); it is
  written a batch at a time ([Big requests](#big-requests)). Each update's chip lists the fields it changed, as
  `power: 2 → 3` (`actions::field_changes`), a later face's prefixed with
  its name: `Ice: rules_text: … → …`. The card sidebar's quick actions,
  run while its Face switcher is on a back face, ask about that face. While the answer streams, the panel shows only the text
  before the block (`visible_text`).

Several actions on one file (a `set_fields` per face, say) make one
update: each builds on the one before, and the chip lists every change.

`set_fields` takes dotted keys for a field in a table: `"lang.sv.name"`
writes `name` in the card's `[lang.sv]` (in `[faces.lang.sv]` with
`face`), making the table before the `[[faces]]` if it's missing and
changing only that line otherwise; `""` or `null` takes the field out,
and the table once empty (`face_edit::set_path`). Only the printed
fields (`card::lang::FIELDS`: name, type_line, rules_text,
flavor_text) go in `[lang.*]`: a `lang.sv.art_prompt` (or any other
field), in `set_fields` or an `update_card`'s or `create_card`'s TOML, is
an error naming the allowed ones, and the action's other fields still
apply: a card has one art prompt, in its own field, in English for the
image model. An `art_prompt` may be a list, the first the default
([card-format.md](card-format.md#art-prompts)): `set_fields` writes one
from a JSON list (`"art_prompt": ["…", "…"]`), as `update_card` does from
TOML. A new prompt replaces the whole value on that face with one string.
Earlier prompts stay in History. Only ask for a list when you want
[alternatives](art.md#several-art-prompts). To revise one numbered prompt,
the agent writes the full list back with the other entries unchanged.
The chip lists such a
field by its path (`lang.sv.name: — → Fespejare`), and a table changed
by `update_card` field by field too. `update_keyword` and
`create_keyword` take `"lang": {"sv": {"name", "pattern", "reminder"}}`.
In a set in another language, the request lists translated names beside
the English, the dictionary's words and how the most alike translated
cards are already worded (English → translation pairs, to reuse); the system prompt says how to
translate ([languages.md](languages.md#the-agent)).

`update_dictionary` sets and removes single entries of the set's
dictionary, `locales/<lang>.toml` (`agent/dictionary.rs`,
`card::lang::edit`): when the set's wording rules decide how a Magic
term is translated, the agent records it there besides using it. Only
the keys it names change (comments and order stay); replaced terms are
also recorded in [the dictionary's term history](languages.md#terminology-in-issues). An unknown table is
an error in the chat. It is written as print files are, with a chip
naming what it set (`1 subtype, 2 glossary terms`), each entry in the
review list and Undo; the locale reloads at once. The request lists the
set's own entries so the agent doesn't repeat them
([languages.md](languages.md#the-agent)). Issues’ **Review translations**
asks for a report only; the panel drops all actions and continuation
requests before processing the reply.

`create_lore` and `update_lore` write a Markdown page inside `lore/`
(checked with `card::lore::checked_path`: nothing outside `lore/`, only
`.md`; `create_lore` only for a page that doesn't exist; `update_lore`
not for a page the request carried only part of, nor one longer than a
request carries, [lore.md](lore.md#the-agent-and-lore)), written 12 pages
a batch (`agent::lore::BATCH_LORE`); two writes to one page make one.
Their chips say *Created* (with the line count) or *Updated* (`+12 −3
lines`), and Undo takes them back ([lore.md](lore.md#the-agent-and-lore)).
`set_fields` writes a JSON array of strings as a TOML array (a card's
`lore`, `archetype`).

`create_art_style` writes a new art style file, `art styles/<id>.toml`
(`agent::art_style`: the id must be new and only lowercase letters,
digits and dashes; nothing outside the folder), as a review item;
`update_art_style` edits one in place (the fields given, `""` removing
one, comments and unknown fields kept; a built-in with no file in the set
copied in first; `new_id` renames it, the cards and `set.toml` that use
it following), as one review item with each file's diff. The request
lists every style's id and one line and the set's default, so the agent
sets `art_style` on cards with `set_fields`, and the whole file of the
open style, the default, the set's own and edited styles and those the
message names, so it can edit them; asked to change a style it updates
it rather than writing a new one
([art-styles.md](art-styles.md#the-agent)).

`update_card_type` edits [existing type files](card-types.md#custom-card-types) by `path` and dotted `fields` (`null` removes an optional field).

`create_keyword` and `update_keyword` write a reviewable file in `keywords/`
(`agent::keyword`: `<slug>.toml` or an existing file by name or path, preserving other fields and comments); an update's
`new_name` renames the keyword on the set's cards too, in the same item;
the request lists every keyword file with how it's written, its reminder
text and rules note ([keywords.md](keywords.md#the-agent)). In a set in
another language the prompt asks every `create_keyword` for its `lang`
name and reminder; one without a name there gets a warning line in its
review item ("⚠ No Swedish name: the Swedish cards won't get reminder
text"), with nothing translated for it.

### Set facts

The request has a section of facts the app computes from the cards, so the
model doesn't count or derive them (`card::set_facts`, a line each, lists
cut to their top 10 so it stays small in a big set; basic lands left out
of the counts, as the goals leave them out; none for a set without
cards). From the sample set:

```
# Set facts (computed by the app; don't recount)
- 37 cards (1 basic land apart): 13 common, 9 uncommon, 8 rare, 6 mythic
- Color (common/uncommon/rare/mythic): White 8 (2/2/2/2), Blue 7 (2/1/2/2), Black 2 (1/0/0/1), …
- Types (an artifact creature counts in both): 19 creature, 7 instant, 1 sorcery, …
- Nonland curve, mana value 0 to 7+: 2 / 8 / 5 / 6 / 4 / 5 / 5 / 1
- Creatures by mana value (count, average P/T): 0: 2 (0.5/1.5), 1: 4 (1.0/1.0), 3: 3 (2.0/2.0), …
- Creature types (top 10 of 19): Dragon 4, Human 4, Spirit 4, Angel 3, Wizard 3, …
- Keywords: Flying 10 (W4 U2 R2 M1 C1), Vigilance 3 (W3), First strike 2 (W2), … (cards, by color group W U B R G M C L)
- Archetypes (tagged cards; signpost uncommons): WU Skies 0 (no signpost), …, UR Spells 0 (signpost Fire, Turn), …
- Flavor text on 20 of 37 cards; art_prompt on 37 of 37
```

The keywords line counts the set's own keywords ("set keyword") and
Magic's evergreen ones; a card counts once per keyword. A "Duplicate
names" line (`Shock ×2`, any case, basic lands apart) shows only when
two cards share a name, and the art prompt count names the first five
cards without one.

### Choosing what goes in full

The card list gives every card a line, its rules cut at 160 characters
and its flavor text only as "flavor". So the request also gives in full
the cards it is most about (`agent/relevance.rs`, `agent/card_map.rs`),
under "The cards this request is most about, in full", each with why it
was chosen. The app scores each card against the message and the open
card, deterministically and without an embeddings service:

| Signal | Score |
| --- | --- |
| Named in the message: its name, a face's or its translation (a one-word name only as written, so "turn" isn't Turn // Burn), its file (`bolt.toml`, `fire_ice`) | 100 |
| Open in another tab ("the cards I'm working on"; `AgentContext::open_tabs`) | 80 |
| Linked to the open card: a token it makes (or that makes it), its meld partner | 40 |
| Shares a lore page with the open card | 25 |
| Of a creature type the message names ("Spirits") | 30 |
| Has a keyword the message names (evergreen or the set's) | 20 |
| Tagged for an archetype the message names (`BR`, "Sacrifice") | 10 |
| The colors the message names, else the open card's: the same (8) or one shared (3) | 8 / 3 |
| The rarity, and the card types (creature, Saga, Equipment, …), the message names, else the open card's | 3, 4 each (2 at most) |
| A keyword (2 at most) or a creature type shared with the open card | 8 each / 6 |
| Words of its name, type and rules that few cards have and the message has (weighted by rarity) | up to 12 |

A card needs 12 to go (more than a shared color and rarity); the best
`relevance::top_k` go (6 in a small set, one more per 12 cards, 16 at
most), and those scoring 40 or more (named, in a tab, linked) beyond
that up to `refs::MAX_FILES` (20). The open card and the `@`-referenced
files are whole already and aren't ranked.

Lore pages are chosen the same way (`relevance::rank_lore`): the pages
the message names (a title or an "Also known as" name), those linked to
the open card, the referenced cards and the cards scoring 40 or more,
the creature-type pages of the types the message names and of those
cards, then up to two pages sharing two or more rare words with the
message. They go in full after the pages marked `Agent: always`, within
`lore::FULL_CHARS` (12,000 characters, 6,000 a page, with
`lore::cut_note` under a cut one); the digest lists every page.

The request is a list of named parts (`prompt::all_sections`, each a
`prompt_parts::Section` with a key, label, text, size and priority), in
an order that puts what changes least first, for the backends' prompt
caches: the system prompt; `set.toml`, the goals and card types; the
set's own rules (lore always) and the Agent Instructions; the keywords, language and dictionary;
print runs and other sets; the set facts; the set map; the goals and gaps; the card
list; the lore digest; the recent changes. Then what depends on the message: art styles,
wording, other sets' cards, the archive, the set's voice, real cards as
examples, the changes the user rejected, the lore pages in full, what you're working on, the
cards chosen in full, the `@` files, the open card, its earlier
versions, the thread and the message, last. Which of them go in depends
on the request's kind ([A setup per kind of
request](#a-setup-per-kind-of-request)) and, in a big job, on the round
([A focused context per round](#a-focused-context-per-round)).

The budget (`prompt_parts::budget_chars`) is 100,000 characters plus
250 a card, at most 400,000 (about four characters to a token); the
sample set's request takes about a third of its 109,000. When the parts
outgrow it, `prompt_parts::fit` trims by fixed priority from the bottom:
the rest (art styles, wording, print runs, other sets, the archive, the
voice, real cards), then
the lore digest, the card list, the lore pages in full with the recent
and rejected changes, the lore always pages with the Agent Instructions, the goals and gaps (and the set map), the set facts. A part goes in a smaller form
when it has one (the card list grouped by color and rarity as "file
Name {cost}", then file names only, `card_map::smaller`), else it is left
out with a note naming it and its size. The thread, the message and the
cards the request is about (open card, `@` files, the chosen cards,
earlier versions, what you're working on) are never trimmed. `prompt::plan` gives the parts with
their sizes and what was trimmed (`Plan::summary`, which the eval
reports show for each case).

To add a part: build its text in its own module, push a `Section::new(key,
label, text)` in `prompt::all_sections` where it belongs in the order
(above the per-message parts if it changes only with the set), give it
`.priority(…)` (a new `Priority` if none fits), `.per_message()` when it
depends on the message (`.always()` when a resumed session must get it
every time), and `.smaller(vec![…])` when it has smaller forms; then a
test in `agent/prompt_tests.rs` for where it goes and how it trims. A
resumed session compares parts by key ([Sessions and
compaction](#sessions-and-compaction)), so a key is never reused.

### The set map

The set facts count the set as a whole; the set map (`card::set_map`,
`agent/set_map.rs`) says what it is made of, a line per color group
(rarities, card types, creature types, keywords, mana values and a few
cards, commons first), the cards tagged for each archetype, and the
set's mechanics by rarity (the set's own keywords first: New World Order
shows in how much of a mechanic is at common). It stays within 3,000
characters however big the set is (fewer names, then fewer types and
keywords a line, then whole lines). From the big eval set:

```
# Set map (computed by the app: what each color is made of; the commons first in each e.g.)
- Blue 34 (C24 U5 R3 M2): creature 26, instant 3, sorcery 3, planeswalker 2 · types Merfolk 16, Wizard 11, Bird 7, Illusion 7 · keywords Tidecall 10, Flying 7 · mana value 1–6 · e.g. Brinewise Mystic, Brinewise Navigator, Brinewise Seer, Deepcurrent Cartographer
- Black 28 (C23 U4 R0 M1): creature 22, instant 3, sorcery 2, enchantment 1 · types Zombie 8, Human 7, Rogue 7, Vampire 7 · keywords Menace 5, Deathtouch 4, Lifelink 4 · mana value 1–4 · e.g. Ashen Embalmer, Ashen Leech, Ashen Stalker, Bonechill Embalmer
- …
- Mechanics by rarity (common/uncommon/rare/mythic): Tidecall 10 (7/2/1/0; set keyword), Flying 19 (10/2/5/2), Lifelink 10 (7/2/0/1), …
```

It changes only with the set, so it goes with the set's parts, and the
budget trims it with the goals.

### The set's voice

A few of the set's own flavor texts and card names, as tone examples
(`agent/voice.rs`): 3 flavor texts and 8 names, 1,000 characters at
most. The choice is deterministic: the cards the request is most about
first (`relevance::rank_cards`), then the rest by file, flavor texts of a
usual length (40 to 160 characters) before others; never the open
card's, which is whole already. The set's history doesn't say who wrote
a line, so the user's own aren't told apart from the agent's. Fixing
lints, translating, print runs and balance checks go without it.

### Real cards as examples

A request that designs or reworks cards (the design and balance kinds)
gets 3 real Magic cards like the one it asks for, from Scryfall, most
played first, a line each: name, cost, type, P/T, rarity and Oracle text
(`agent/examples.rs`), as worked examples of cost and templating that the
model is told not to copy. What is looked for comes from the message
(its colors or an archetype it names, the card type, creature by
default, the rarity and the mana value: "a red common 2-drop creature"
is `c=r t:creature r:common mv=2`), or for a rework from the card it is
about (named in the message, else the open card), without that card. A
request naming no color and no card looks nothing up. The lookup is the
balance check's (`scryfall::search`: the cache, the rate limit, the
User-Agent), runs off the main thread before the request goes, and gives
up after 4 seconds: offline, with nothing cached, the request goes
without, as it does when fewer than 3 are found. Settings ▸ Agent ▸ Show
the agent real cards as examples turns it off (`MTG_AGENT_EXAMPLES`).
The stub never looks them up, so tests don't touch the network.

### What you're working on

Besides the open card (whole) and the other tabs (chosen in full, "open
in a tab" in the table above), the request says what you're working on
(`agent/working_on.rs`): the text selected in the open card's editor,
whole up to 2,000 characters ("this" may mean it), and the cards opened
lately in the window and edited lately (the card files of the set
history's latest commits, read off the main thread), five of each, a
line each. When the message points at them ("the cards I just edited",
"these", "the last ones"), they go whole, within 8,000 characters. Cards
already whole in the request aren't repeated. The budget never trims it.

### A setup per kind of request

Each request is classified, without a model, into one of nine kinds
(`agent/request_kind.rs`): **design**, **translate**, **flavor**, **fix
lints**, **balance**, **lore**, **rename**, **print** and **general**.
The app's own requests are classified by the command that sent them,
which starts its message the same way every time: Fix all lints of a
kind, the repair round and the card's Fix lint issues are fix lints;
the balance check is balance; Write flavor text, the art prompt quick
actions and the art batch's prompts are flavor; Fill skeleton gaps,
Suggest text for missing fields, Review flagged and Make a variant are
design; the lore actions and Add creature types to pages are lore; a
fresh value of one field goes by its field (flavor text: flavor; name:
rename; others: design); a big job's round by the request it carries on
with. A message you type is classified by its words, the first that
fits: translate (translate, or a language named without names or new
cards), print (print runs, boosters, sheets, sealed), rename (rename,
"now called", a creature type changed), fix lints (lints, templating),
balance (overcosted, power level, playable…), lore (lore, world,
story… with no card asked for), flavor (flavor text, art prompts, with
no new card asked for), design (design, create, a kind of card to make:
"make a red creature…", a rarity, a 2-drop…), else general.

The kind's setup (`request_kind::setup`) says which parts it leaves out
(`Section::skip`: no text, and a resumed session keeps its last copy),
which it keeps whatever the budget, whether it looks up real cards, and
the reasoning effort it asks for when none was picked:

| Kind | Leaves out | Keeps whatever the budget | Real cards | Effort |
| --- | --- | --- | --- | --- |
| design | nothing | | yes | the CLI's |
| balance | voice, print runs, lore digest | facts, set map | yes | the CLI's |
| translate | real cards, voice, set map, goals, facts, print runs, art styles, lore digest | language, dictionary, wording, the set's rules | | high |
| flavor | real cards, set map, goals, facts, print runs, other sets | voice | | high |
| fix lints | real cards, voice, set map, goals, facts, print runs, other sets, art styles, lore digest and pages | the set's checks, keywords | | medium |
| lore | real cards, set map, goals, print runs, facts | voice | | the CLI's |
| rename | real cards, set map, goals, facts, print runs | | | medium |
| print | real cards, voice, set map, goals, art styles, wording, lore digest and pages, other sets | print runs | | medium |
| general | real cards | | | the CLI's |

The open card, the `@` files, the chosen cards, the earlier versions,
what you're working on, the thread and the message always go. The
classifier's tests are `agent/request_kind_tests.rs`; the eval reports
name each case's kind.

### A focused context per round

A big job's round ([Big requests](#big-requests)) has the job, what is
left and what was done in its message, so its request carries only what
the round's own items need (`agent/round_scope.rs`): the set's rules
(set.toml, the card types, the lore always pages, the keywords, the
language, the dictionary and the wording: the decisions so far), the
card list without the cards the job did already (a line says how many
are left out), the cards chosen in full among those left (the ranker
skips the done ones), and the open card and `@` files. The facts, the
set map, the goals, the lore digest, the other sets, the voice, real
cards, what you're working on and the recent changes (the job's own
earlier rounds, which its message lists as done) are left out, and print
runs unless the job is about them. In the chat's session these parts are skipped
without a word, and the session keeps its copy: the next message of your
own sends them again only if they changed. On the 168-card eval set a
round's request is 19% smaller after 12 cards are done and 47% smaller
after 84 (51,782 characters, then 41,717 and 27,409).

### The context inspector

Under each answer, **Context ▸** opens what its request carried
(`agent/panel/context.rs`, from `AgentReply::plan`, which the CLI
backends and the stub fill in): the characters it took of the budget
(and about how many tokens), its kind and the effort that kind asks for,
what the thread and message took, and a row per part with its priority,
its size and what happened to it: smaller to fit, left out to fit,
skipped for the kind or a big job's round, or, in a resumed session,
unchanged and sent as one line. A row opens to the part's text as it
went (the first 20,000 characters). It is read-only and kept only while
the chat is in memory: a chat opened again shows no Context.

### Cards an answer creates

A `create_card` isn't written until the answer is, so the answer's other
actions on the new card (`set_fields`, `update_card`, `copy_art`,
`generate_art`, `open`) can't find its file on disk: they find it among
the answer's creates (`agent/new_cards.rs`), before or after it in the
answer, by the create's `filename` or the card's names (the English
name, the file the app names it, `<slug>.toml`, or a translated name),
with or without `.toml`, accents folded: `det_lutande_tornet_i_norrbärke`
finds the card `name = "The Leaning Tower of Norrbärke"` with `[lang.sv]
name = "Det lutande tornet i Norrbärke"`. The create's own `filename`
always means the new card; a name alone means it only when no card on
disk has that file. Such an action is read just after its create and
changes the `AgentAction::CreateCard` itself, so the card is written
once, as the answer left it, and its row in the list shows it whole.
`open` on it does nothing (a new card opens by itself). The system prompt
tells the agent how the app names the file (the snake_case of the
English name, `_2` when taken), and the "Created" row shows the file it
got.

`copy_art` (`{"from": <card file or image path>, "to": <card file>}`)
shows another card's image on a card: the image `from` shows now (its
`art`, else its lowest version by name) or an art-folder image path.
`set_fields` with `art` set to another card's image does the same. The
card doesn't share the file: when the change is written
(`workspace/agent_apply.rs`), an `art` that names an image that isn't one
of the card's own versions is copied to the card's next version, named
after the card as new versions are (`card::art_versions::own_copy`;
`card art/the_leaning_tower_of_norrbarke.png`, accents folded as in card
file names, [art.md](art.md)), and `art` points at the copy. So
each card owns its art: new versions go beside its own, and the art
picker doesn't list the other card's. The copy has a "Copied" chip, and
Undo archives it with the card. Sharing one file between two cards (`art`
naming the other's image) would make that image's versions the new
card's too; the `art-key-shared` lint is about names, not files, and
doesn't fire either way.

`generate_art` asks the art backend for 1 to 4 new versions of a card's
art (at most 8 images per reply, `MAX_ART_IMAGES`, counting art for new
cards; more aren't made); see `docs/art.md`. Art for a card the answer
creates ([above](#cards-an-answer-creates)) goes with the new card (`AgentAction::CreateCard`'s `art`, on the card's row of the answer's
changes) and starts once the card is written, on
the file it got. A card and its art always come in the same batch, and
one new card gets at most 8 images. Art for a file that neither exists nor is created is an error
("There is no card file …").

The workspace then carries the actions out (`Workspace::apply_agent_actions`):
new cards are written with `card::project::create_card` (a free file name
after the card's name, `card::project::slug`: snake_case with accented
letters plain, so `Bjära` is `card/bjara.toml` and its placeholder art
`card art/bjara.png`; `card::fold` has the letters) and then get their art, updates go through the open tab if there is one (so
autosave, undo and the watcher behave as for typing) or straight to the
file. The first card a reply creates, updates or asks art for opens; the
rest are chips, as lore pages after the first are (a tab for each of a
dozen new cards would crowd the tabs and slow every change after).

## Other sets

The agent can read your other sets and copy cards from them
(`agent/other_sets/`). The other sets are the sets in the Recent list
(File ▸ Open Recent) whose folders are still there, and your copy of the
Sample Set, but not the open set. A GitHub set counts only if it is
already cloned on this computer; nothing is cloned or downloaded for this.
They are read-only sources: the agent never changes them.

- **The request** has one line naming them, "Sample Set (SMP, en, 38
  cards); Swedish Folk Tales (SWE, sv, 201 cards)" (`summary_section`).
  A set's card list goes in only when the message is about it: it names
  the set (by name, or by code as written: `SWE`), `@`-references one of
  its cards, or asks to copy or borrow from "another set" (then every
  other set's). The list is a line per card: file, name, translated name,
  type and cost. It holds at most 150 cards of one set and 400 in all, and
  ends "…and N more; ask by name" when that cuts it (`cards_section`).
- **`@`** lists other sets' cards in the picker under "Other sets", below
  the open set's files (at most 5 rows), by name, type and set. The token
  is `@SWE:card/giant_of_hesterslid.toml`; typed out,
  `@SWE:giant_of_hesterslid` works too, and `@swedish/giant` finds it in
  the picker. The card's whole TOML goes with the request, headed as
  another set's card (read-only).
- **`copy_card_from_set`** brings a card over:

  ```json
  {"type": "copy_card_from_set", "set": "SWE", "card": "giant_of_hesterslid",
   "as": "Giant of the Fells", "with_art": true, "with_keywords": false, "with_style": false}
  ```

  `set` is the code or name, `card` the file or the card's English or
  translated name. Only `set` and `card` are needed. The app reads the
  card's TOML and turns the action into a `create_card` in the same
  answer, so later actions can change the copy by its file ("copy X from
  SWE and make it blue": a `set_fields` on it, as for any
  [card an answer creates](#cards-an-answer-creates)). The file is the
  slug of its name (of `as` when given), with `_2` when that is taken.
  - Its `[lang.*]` translations come along. When the open set's language
    differs, its lints flag what is missing as usual. With `as`, the card
    is renamed and its translated names are left out.
  - Its collector number is cleared. It gets the next number after the
    set's highest, as a new card does, and the set renumbers once it is
    written.
  - `with_art` (on unless `false`): the image the card shows there (its
    `art`, else its first version), and only that one, is copied into
    `card art/` under the new card's own name, as `copy_art` makes a
    card's own copy. Its other art versions, part overrides, card image,
    flag and the lore links to pages this set doesn't have stay behind.
    A card without art there gets placeholder art.
  - A set keyword it uses that this set doesn't have (`keywords/*.toml`)
    is noted on its row ("uses Stonecast, which this set doesn't have").
    With `with_keywords: true` the keyword file is copied to the same
    place in `keywords/` and gets a row of its own.
  - An `art_style` this set doesn't have is dropped, so the set's default
    applies, and noted. With `with_style: true` the style file is copied.
  - Creature-type lore pages aren't copied: the card follows this set's
    own pages.

  The copy is applied at once like any change: a row "Copied
  card/giant_of_hesterslid.toml · Giant of Hesterslid from SWE" with any
  notes, a "Copied" row for its art, and a "Created" row for a copied
  keyword or style. Undo removes all of them.
- **Safety**: only another set's `card/`, `card art/`, `keywords/` and
  `art styles/` are read, never its `.mtg/` or `.git/` (`safe_path`). A
  path with `..`, a hidden part or a symlink that leads out of the set is
  refused, and such files aren't listed.

## Renaming files

The agent renames card files, and lore pages (`agent/rename.rs`,
`card::rename`, `workspace/agent_rename.rs`), so "rename all card files to
the Swedish names" renames them in the set's folder, and for a set shared
on GitHub in its repository too, where git sees them as renames:

````
```actions
{"actions": [
  {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
  {"type": "rename_lore", "path": "characters/keiga.md", "to": "keiga-tidvatten.md"}
]}
```
````

- **A lore page's new name.** `to` alone (`keiga.md`) stays in the page's
  folder; with any `/` it is a path from `lore/`'s top
  (`places/keiga.md`), and `lore/keiga.md` or `./keiga.md` moves it to the
  top itself. Every lore path the agent writes may start with `./`,
  `lore/` or the set's full path to `lore/` (`card::lore::checked_path`).
- **The new name.** `to` alone (`sveda.toml`, `.toml` optional) stays in
  the card's folder; with a folder (`red/sveda.toml`, `card/` in front
  optional) it is a path in `card/`, the folder made if needed. It is
  made a file name: accented letters plain (`å`, `ä` → `a`, `ö` → `o`,
  `ß` → `ss`), then snake_case (`Häxans kittel` → `haxans_kittel.toml`,
  `card::project::slug`, as every new card file is named). Refused, with an error in the chat: a name
  outside `card/`, hidden, without letters, a file the set has (also one
  another rename of the same answer frees), or another rename's new name
  in the answer. A rename to the file's own name changes nothing; a card
  renamed twice (`a → b`, then `b → c`) is renamed once, `a → c`. A lore
  page's `to` keeps its folder the same way and must be a free `.md` in
  `lore/`. The system prompt tells the model to name files with the
  snake_case of each card's name in the set's language when asked for
  translated file names.
- **What moves with a card** (`card::rename::plan`): its art versions
  named after the old file, every image in `card art/` (any subfolder)
  whose name matches it and the versions beside the card's own `art`
  (`singe.png`, `singe-2.png` → `sveda.png`, `sveda-2.png`; folder,
  number and format kept); not when the card is still named after its
  old file (`Singe` in `singe.toml` renamed to `brand.toml`), since that
  art is the name's ([card-format.md](card-format.md#art-versions)). Its
  part overrides in `template/cards/` named after the old file move when
  the card's name matches the new one (`frame-Singe.png` →
  `frame-Sveda.png`); the others match by the name and stay. A file
  another card uses (by its name or `art`) stays, and so does one whose
  new name is taken.
- **What follows**, as for a move in the file tree
  (`card::moves::fixups`): the print runs' and booster files' card ids,
  the cards' `art` and `card_image` paths (`printed_art` names version
  numbers, which stay), the cards' `lore` links to a renamed page, open
  tabs, the tree's selection and art being drawn for the card. Links
  inside lore pages' Markdown aren't rewritten.
- **Order.** The renames are read before the answer's other actions, so
  those may name a renamed card by its old or its new file name, before
  or after the rename. The renames are made after the answer's other
  changes to files (updates, lore pages, print files, written to the old
  paths), all together, then new cards, art and tabs follow at the new
  paths (`rename::order`): a card's new name is written before its file
  follows it. In a big answer they are all in its last batch.
- **In the answer's list.** Each rename is a row; a change to the card
  written while its rename isn't yet goes to the old file, one written
  with or after it to the new one, and an update worked out before the
  rename keeps the art path the rename gave the card
  (`card::rename::keep_art`). The renames are made in the last batch.
- **Many at once.** Up to 500 renames an answer (`rename::MAX_RENAMES`),
  apart from the 200 other changes; more are refused with an error. They
  are made together: one pass over the set's files for the references,
  one history commit ("Agent: renamed card/singe.toml to
  card/sveda.toml, renamed …, and 298 more"), one burst for the watcher
  and the renumbering. 300 renames, each card with its art, took 0.16 to
  0.3 s in a debug build's test (`workspace/agent_rename_tests.rs`).
- Each rename's chip reads "⇄ Renamed card/sveda.toml", "from
  card/singe.toml, with 2 art versions". "↶ Undo this reply" moves every
  file back, the references following; the chat's file keeps what moved
  (`moved`).

The file tree's own Rename… of a card still moves only its file and
follows the print runs.

## Archived files

Deleted files live in the set's archive (`<set>/.mtg/archive/`,
[development.md](development.md#the-archive)), and the agent leaves
them alone (`agent/archived.rs`):

- What the request holds never includes them: the card list and its
  count, the goals' gaps, the color, rarity and curve figures, lints,
  `@` references, lore, art styles, keywords, print runs and earlier
  versions all read the set's own folders (`card/`, `lore/`, …), and
  `.mtg/` is hidden from all of them.
- The Claude CLI runs with no tools, so it can't read files at all. The
  Codex CLI's read-only sandbox can read the set's folder with shell
  commands, `.mtg/` included; Codex has no cheap way to hide one
  folder from it, so the system prompt says it: `.mtg/` is the app's
  internal folder, `.mtg/archive/` holds deleted files, and the model
  never reads, counts, references, copies from or edits them unless the
  user asks about archived or deleted cards or wants one back.
- A message that mentions the archive (archive, archived, unarchive,
  deleted, restore, undelete; Swedish arkiv, arkiverad, raderad,
  återställ) gets a "# Archive" section, one line per entry, newest
  first (200 at most): `id | kind | original path | card | date`. Any
  other message gets no mention of the archive beyond that one rule.
- `{"type": "restore_archived", "id": "20261211-080102-1"}` (or `"path"`,
  `"filename"` or a card's `"name"`, the newest entry that matches)
  restores the entry as File ▸ Archive…'s Restore does: back at its path,
  or at the next free `name-N`, with its art and part overrides, the
  card changes its deletion made undone. Its chip reads "↺ Restored
  card/x.toml"; files whose fix-ups it undid are "Updated" chips. "↶ Undo
  this reply" puts the entry back in the archive as it was, under the
  same id.

**Archiving** (`archive_files`, `agent/archiving.rs`). Asked to delete, remove or
archive cards, lore pages or keywords it names, the agent moves them to the
archive as deleting them in the sidebar does: a card goes with its art, part
overrides and review thread, and leaves the print runs and booster files. Undo
brings each back to its place, and Redo archives it again; File ▸ Archive…
has them too.

Up to ten go at once, one row in the answer's list that opens to each. For more, the app writes under the answer how many and
which, and archives nothing until you answer yes; the agent can't say it for
you, and a yes is only to the files named. Every card of a set is yours to
delete, in the sidebar. In a shared set the others lose the files too, at the next
sync.

## Flags

The card list in every request ends a flagged card's line with
`FLAGGED`, then, when its review thread
([Review threads](card-format.md#review-threads)) has comments,
`comments: @anna: … / @fredrik: …`, the thread's last three comments in
300 characters, read once per request: what to look at is the thread's
first comment, so there is no separate note. The system prompt tells the
agent what a flag is: it may flag a card that needs a person's look with
`set_fields {"flag": "short note"}`, which the app turns into
`flag = true` and a comment in the thread by "Agent" (no login) when it
applies the change (`Workspace::agent_flag_note`,
`card::flag_notes::move_note`); `{"flag": true}` flags without a comment
and `{"flag": ""}` clears the flag once its issue is fixed. A flag is
never a face's (`card-format.md`, [Flags](card-format.md#flags)).

**Reading and answering comments.** The agent reads a whole thread, of a
flagged card or not, with `read_comments` ([Tools](#tools)), and which cards
have one. Asked to reply ("reply to Anna that two mana is enough"),
`reply_to_review` posts its words in the thread as "Agent"; the flag stays as it
is, and Undo takes the comment out again. It does so only when you ask for
it: an answer to you goes in the chat. In a shared set or collection the answer
says that the others see it once it syncs. Resolving a review is always
your own click. (`agent/set_step.rs`, `workspace/agent_steps.rs`.)

Review Flagged Cards (Agent ▸ Review Flagged Cards in the palette,
"✦ Review flagged" on Cards and Issues) sends `prompt::REVIEW_FLAGGED` and each
flagged card's file and name with its thread's last comments, or
"(no comments)", then the cards' files within the same 40,000
characters as [Fix all lints of a kind](#fix-all-lints-of-a-kind)
(`prompt::review_flagged_request`, AI prompt `review-flagged`; a
follow-up round lists the cards still flagged, with their files then): for each card, check the comments and propose a fix,
clearing the flag in the same `set_fields` when the fix settles it, or say
what a person must decide and leave the flag. Its changes are applied as
any answer's are ([Applied changes](#applied-changes)), with Undo
(`AgentPanel::ask_shown`).

In Constructed a deck's flag works the same (`agent/play/flagged.rs`): the
library's list marks a flagged deck `FLAGGED`, and the open deck, while
flagged, comes with its thread's last three comments. `set_deck_flag`
takes a note, posted to the thread by "Agent" as the deck is written, or
`""` to clear the flag; the agent never writes a Resolve comment, for a
card or a deck. Review Flagged Decks (the palette) sends
`REVIEW_FLAGGED_DECKS` with each flagged deck's comments and its list
without the layout (AI prompt `review-flagged-decks`). Undo puts the flag
back; a note already posted stays, as on a card.

## Fix all lints of a kind

Issues' "✦ Fix all of this kind" (`Workspace::fix_lints`), shown for a
kind whose lints have no one-click fix (those with one are applied
directly, `Workspace::quick_fix_lints`), sends
`prompt::FIX_LINTS`, the lint's id and each card with it: its file, name
and the lint's message (`prompt::fix_lints_request`, AI prompt
`fix-lints`); images that match no card are left out, as the agent can't
fix them. After the list come the cards' texts, so the agent needn't open
each card (`agent::lint_texts`): per card the fields the lint is about
(`lint_texts::lint_fields`: `art_prompt` for `art-prompt-language` and
`art-prompt-style`, each card's with the style it is drawn in as context
and, for `art-prompt-style`, how to rewrite it to the content only
(`lint_texts::how_to_fix`; [art.md](art.md#content-not-style)); a card
with several prompts has one lint per prompt ("Art prompt 2 …"), shows
its whole list, and is asked to fix the prompts named and write the list
back in its order,
`rules_text` for the templating lints, `type_line`, `mana_cost`, …) on
the front and on each face that sets its own, or the whole file (cut at
3,000 characters) for a lint with no clear field, the translation lints
included (the file holds the `[lang.*]` tables). The texts take at most
40,000 characters (`lint_texts::TEXT_CHARS`), the first cards in the
list's order; past that the request says "Texts for 52 of 130 cards
follow; the rest come in the next round". The agent fixes every card
whose text is given with `set_fields` (or `update_card`), changing only
what the lint is about, or says what a person must decide, and gives
`remaining` for the rest ([Big requests](#big-requests)). Each
follow-up round lists again the cards of the first list that still have
the lint, read from their files then, with their texts
(`lint_texts::fix_lints_follow_up`), so the next round gets the next
cards' texts. As with flags, its changes always wait in the review
list.

## Comparing with real sets

"Compare our creatures with Zendikar" and "do we have as much removal as
Bloomburrow?" are answered from `compare_sets` ([Tools](#tools)): a column for
your set and one for each set asked for, up to four, with a row each for the
cards, rarities, colors, types, creatures among commons, mean mana value,
curve, and mean power and toughness, as counts and as shares of each set's own
cards (`card::compare::side`), those your set differs most in first. They are counted as the [Creature and Mana
cost overviews](set-page.md) count, basic lands and tokens left out.

It takes the real sets whose numbers the app comes with (the ones the
[goals](set-format.md) can be based on), the Magic sets you have added with **File ▸ Add
Magic Set…**, and your other sets in the Recent list. Of any other it says that
the set isn't on this computer and how to add it; nothing is downloaded or
guessed. For sets with their cards' text it also counts cards by what
they do: removal, sweepers, counterspells, card draw, mana ramp, discard,
tokens, life gain, pump and evasive creatures, read from the rules text's own words
(`card::roles`). The numbers the app comes with have no text, so those rows are
left out and the answer says so; add the set to compare them too.

## Goals and set settings

"Aim for 101 commons" and "base the goals on Bloomburrow" change `goals.toml`
(`set_goals`), as its Preview does: the size, a rarity's, color's or card
type's count, the share of commons that are creatures, the curve and each
color's commons by mana value, one or several at once; or the real set they
are all based on. "Add a UR archetype" and "make ink wash the default style"
change `set.toml` (`update_set`): its name, code, description, language,
default art style, copyright line and archetypes. Only the lines asked about
change, comments kept, and the answer's list shows each value before and
after; Undo puts the file back. (`agent/set_settings.rs`, by
`card::targets_edit` and `card::set_edit`.)

Two settings reach further, so the answer says so: the language is what every
card is drawn in, and decks in Play Mode go on calling the set by the code it
had. The set symbol, the app's own settings, keys and sharing aren't the
agent's to change.

## Fixing lints exactly

"What are all our lint errors?" and "fix all the simple wording lints" are
the app's work, not the AI's. `list_lints` ([Tools](#tools)) gives the agent
every problem Issues lists, counted by kind and severity, with how many the
app fixes by itself and, for a kind or a card, each on a line.

`fix_lints` applies the one-click fixes Issues' **Fix** buttons apply
(`card::lint::fix_many`), to one card, some or the whole set, of the kinds asked
for or every kind: only the fields a fix is about change, translations with
them, and each card is linted again after every fix. The app writes the
numbers under the answer, each kind in words ("Fixed 11 problems on 9 cards:
“Enters the battlefield” instead of “enters” (8), …", `card::lint::words`), and
what is left without a fix of the app's. Kinds can be asked for that way too: "fix
the type lines". Undo and Redo take all of them back and forth as one step. A fix that would
rename an image is left to its own button. What has no such fix the agent
may offer to rewrite; that is an edit of its own, with `set_fields`.

## Print runs and boosters

The agent makes and changes print runs and booster files
([print-runs.md](print-runs.md)) with eight more actions
(`agent/print/`):

````
```actions
{"actions": [
  {"type": "create_boosters", "name": "Draft night 2", "booster_type": "draft", "count": 24},
  {"type": "size_runs", "file": "draft-night-2", "n": 24},
  {"type": "generate", "file": "boosters/draft-night-2"},
  {"type": "check", "file": "boosters/draft-night-2"}
]}
```
````

| Action | Fields | Does what |
| --- | --- | --- |
| `create_print_run` | `name`, `template` (`rare-sheet`, `uncommon-sheet`, `common-sheet`, `commons-split`, `basic-lands`, `all-cards-nx`, `cube-pool`, `custom`; the file's keys too), `file`, `sheets`, `total`, `copies` (a number for every rarity but basics, or per rarity), `cards`, `counts`, `exclude`, `order`, `seed`, `print` | New Print Run…: a run from the template (two for commons-split), generated |
| `update_print_run` | `file` and the fields to change (`template` refills the sheet) | the configuration page: the recipe changes, the print doesn't |
| `delete_print_run` | `file` (a run, or `boosters/<file>`) | the file goes to the archive |
| `create_boosters` | `name`, `booster_type` (`play`, `draft`, `classic`, `classic-timespiral`, `custom` with `slots`), `file`, `count` (a number or `"fill"`), `sealed` (`players`, `boosters`), `sources` (slot → runs; left out: the set's runs whose templates match, as New Boosters…), `extras`, `foil_one_in`, `seed`, `print` | a booster file, not collated yet |
| `update_boosters` | `file` and the fields to change | the configuration page |
| `size_runs` | `file`, `n` (default: the file's count) | Size runs for N: runs made where missing, sized and generated, the boosters collated |
| `generate` | `file`, `reshuffle` | Generate / Regenerate a run or booster file |
| `check` | `file` | its warnings, into the answer's text; changes nothing |

They are worked out when the answer arrives, one after another, on the
set's print files with the answer's earlier changes over them
(`print::Desk`), so create, size, generate and check in one answer each
see what the one before made. Each uses the code the UI and CLI use: the
templates (`templates::run_text`, `booster_text`, `matching_sources`),
the recipe edits (`edit::set_value`, `set_template`, `set_sources`),
sizing (`sizing::size_with`, which `size` calls with the runs on disk),
generation (`generate_text_with`) and the checks (`print_run::check`).
Each action becomes one row of the answer's changes holding its files'
new texts, and they are written at once (through their tabs when
open; a new or changed file is a chip, `Created` / `Updated` / `Archived`)
and opens the last; Undo puts back what each file held and archives the
files made.

- Field values go into the file and are read back with its parser: a
  value it doesn't take (`sheets = 0`, an unknown key, a slot that isn't
  one) refuses the action with the parser's reason; runs named in
  `sources` or `extras` must exist (or be made earlier in the answer).
- File names are plain names (letters, digits, `-` and `_`) in
  `print runs/` or `boosters/` (`draft-night`, `draft-night.toml`,
  `boosters/draft-night`); anything else is refused. A new file takes a
  free name after its `name` unless `file` says one; `create_*` refuses a
  file that exists.
- An action builds on the earlier ones that wrote a file it writes
  (sizing the booster file made just before); they are written in the
  answer's order.
- `generate` of a file edited by hand says "⚠ will discard N hand edits"
  (the copies that differ from what regenerating makes); sizing too.
  Sizing runs other booster files use says they will warn that a run
  changed. A `generate` with nothing to do (right after `size_runs`, which
  collates) is a note: "is generated by the changes above".
- `check` adds "Check boosters/x.toml: ✓ no warnings." or its warnings
  (✗ blocking, • notes) to the answer's text, saying "(with the changes
  above)" when it checked the answer's changes.
- Print actions are written 8 a batch (`print::BATCH_PRINT`; `check`
  doesn't count), each worked out on top of the earlier ones.

The request lists the cards that print by rarity and every run (template,
sheet × sheets, copies printed, the booster files using it) and booster
file (type and count, sources, extras), each with its status from the
warnings: ✓ ready, not generated, out of date, a run changed, shortfall,
short boosters, leftovers. So "create print runs for 24 draft boosters"
is create_boosters + size_runs + generate + check in one answer,
"regenerate draft night" generate + check, "add a 4x proxies run" a
create_print_run.

The stub understands "create print runs for 24 draft boosters" (play,
draft or classic; "for an 8-player draft": 3 boosters each), "make a
sealed event for 8 players" (6 each), "add a 4x proxies run", "regenerate
<file>" and "check <file>" (`agent/print/stub.rs`).

## The AI Prompts page

Help ▸ AI Prompts (also "Help: AI Prompts" in the palette, and a link in
Settings ▸ Agent and Settings ▸ Art) opens a read-only tab with every
prompt the app sends to an AI: the agent system prompt and request
context, the earlier versions of cards, a follow-up round's request, the print runs and boosters digest, Suggest a field and Suggest missing fields, the card quick
actions, the balance check verdict, Fill skeleton gaps, the lore actions,
the art prompt ([art.md](art.md#the-prompt)) with the set's art style and
its parts and the default style, "Write an Art Style from the Lore" (with
the lore actions), the Codex art instructions, the art batch's
"write missing art prompts" request, the GitHub AI merge, the draft bots
and the game table's strategist, tactician, judge, coach and reviewer
([play-mode.md](play-mode.md#games)). Each section
says what the prompt is for, which backend gets it and what is added at
request time, shows the fixed text (selectable, with Copy), and "Show
example for the open card/set" assembles the whole prompt for the set and
the active card tab (else the first card) without sending anything.

The page reads the same constants and builders the app sends
(`ai_prompts::all`, `crates/app/src/ai_prompts/`), so it can't drift. A
new prompt is a `PromptDoc` there, and its builder or call site carries
an `AI prompt: <id>` comment: a test fails when a file that sends to an
AI (`agent.ask(`, `backend.reply(`, `--system-prompt`,
`developer_instructions=`, …) has no marker, or a marker isn't
registered. Editing the prompts isn't possible yet.

## Balance check

**Balance check** (the card sidebar's Agent section, Card ▸ Balance Check,
the palette's "Card: Balance Check") compares the open card (the face the
sidebar is on) with similar real cards (`agent/scryfall.rs`,
`agent/panel/balance.rs`):

1. It searches [Scryfall](https://scryfall.com/docs/api) for cards in the
   same colors (`c=`), of the same main type (creature, planeswalker,
   battle, instant, sorcery, enchantment, artifact, land, in that order of
   preference), with a mana value within one and a rarity within one step
   (common to uncommon for a common, common to rare for an uncommon, …), in
   paper, not tokens or joke cards, the most played first (EDHREC rank):

   ```
   c=w t:creature mv>=4 mv<=6 r>=common r<=rare game:paper -is:funny -t:token
     (keyword:"flying" or keyword:"vigilance")
   ```

   The keywords (flying, trample, lifelink, ward, flashback, …, read from
   the rules text) narrow the first search; when it finds fewer than 16
   cards a second search goes without them. Text only: no images are
   fetched.
2. Each card found is scored: the mana value (closer is better), the
   rarity (same, or one step), the share of keywords in common, for
   creatures how close power and toughness are, a shared creature type,
   and a rules text of similar length. The top 8 (not the card itself)
   show under a message in the chat: name (a link to its Scryfall page),
   cost, type, P/T or loyalty, rarity, set and rules text.
3. They go to the agent with the card (`scryfall::verdict_request`) for a
   short verdict that starts with a line such as "Above curve for common:
   compare Wind Drake (2/2 flier for 3)" and names the cards it compares
   with, and at most one `set_fields` action with concrete changes. The
   changes are applied as any answer's are, with Undo.
   Later messages in the chat include the real cards, so a follow-up ("make
   it more like Herald of the Host") works.

Scryfall is asked through `curl` with a User-Agent and at most 10 requests
a second. Answers are kept in the app's cache folder
(`~/Library/Caches/mtg-ai-set-creator/scryfall/` on macOS) for a day; a
check within the day makes no request ("(cached)"). Offline, an older
answer is used if there is one ("Scryfall unreachable: results from an
earlier check"), else the chat says Scryfall is unreachable and nothing is
sent to the agent. A balance check took about 0.5 s for Scryfall and
20–60 s for Codex's verdict in testing.

## Decks

In Play Mode's [Constructed](play-mode.md#constructed) the same panel
works on the Play library instead of a set (`agent/play/`): ask for a
deck, a better mana base, a trim to 60 or a sideboard, and the answer
changes the decks and collections themselves. It is this agent with other
instructions and actions; chats, queued messages, the list of changes,
[Undo](#applied-changes), the [check and its repair
round](#checking-the-agents-changes), the marks on its commits and the
backends (Codex, Claude, the stub) are the ones described above.

**What it can do**, each an action of its answer's block
(`agent/play/desk.rs`):

| Action | Does |
| --- | --- |
| `create_deck` | A deck in a collection, whole: its main deck, sideboard, cards of interest, basic lands and notes; with a `folder` (`Aggro/Red`), in that [folder](play-mode.md#folders) of its decks, made if it is new |
| `restore_version` | The deck as an earlier version of its history had it ([Explaining a change](#explaining-a-change-and-bringing-a-version-back)) |
| `swap_card` | A card for another, in one deck or every deck that has it ([below](#decks)) |
| `deck_from_list` | A deck of a list pasted in the message ([below](#decks)) |
| `add_cards`, `remove_cards`, `set_cards` | More copies, fewer (or `all`), or exactly this many, in a section |
| `move_cards` | Copies from a section to another |
| `set_basics` | The basic lands of a section, by type, whichever printings it has: [the format's own card](play-mode.md#which-basic-land) where a set has one, else an ordinary one. A basic land named without its set in the other actions is the same |
| `suggest_lands` | The main deck's basic lands as [**Suggest Lands**](play-mode.md#building-a-deck) gives them, by the colors of its spells, to a total (60 unless another is asked for); when it can't come to that total, the answer says why |
| `sort_deck` | Lays out a section (or several, or `all`) as its **Sort** and **Layout** dropdowns do: `sort` by mana value, by color or `custom` (by hand), `layout` `columns` or `free`; one left out stays as it is. `free` or `columns` as the sort, from before they were two, still does what it did |
| `place_cards` | Cards of a section to the columns and rows asked for ([below](#decks)); the others keep their place |
| `set_deck_notes`, `rename_deck`, `duplicate_deck` | The deck's notes, its name (its file follows), a copy beside it |
| `set_deck_flag` | Flags the deck for review with a note, or clears its flag ([Flags](#flags)) |
| `reply_to_review` | A comment in the deck's review thread, only when you ask for one; its flag stays, and the answer says who sees it ([Flags](#flags)) |
| `move_deck`, `copy_deck`, `move_folder`, `copy_folder` | A deck, or a folder of decks, to another folder or [collection](play-mode.md#deck-collections) ([below](#decks)) |
| `restore_deck` | A deck, or folder of them, back from the [Archive](play-mode.md#deck-collections) to where it was, by its name; when several have it, the answer asks which, with where each was and when it was archived, and takes "the first" or "the one from Cube" |
| `create_folder`, `rename_folder`, `remove_folder` | A [folder](play-mode.md#folders) of a collection's decks, made, renamed with its decks in it, or removed while nothing is in it |
| `rename_collection` | A collection's name, and its folder after it; for everyone when it is shared, as **Rename Collection** does it |
| `archive_deck` | The deck to the [Archive](play-mode.md#deck-collections) |
| `create_collection`, `set_format_sets` | A collection whose format is sets the library knows; all the sets of one's format |

It can't delete anything for good, delete a collection, change games or `sets.toml`, or touch a set: a set's
actions are errors here, and the workspace refuses them again before it
writes (`Workspace::check_play_actions`).

**Sorting** goes by everyday words ("sort by CMC", "sortera efter mana").
The request says how each section of the open decks is laid out, so an
answer needn't guess from the order of a list; a section that has the sort
already isn't changed, and the answer says so. An answer that only sorts is
a step of the deck's own [undo](play-mode.md#undo-in-a-deck) too.

**Putting cards in places** ("removal in column 3", "lands on the second
row", "creatures left, spells right") names each card and how many copies,
or all of them, with a column and a row counted from 1 (`agent/play/placing.rs`,
`card::decks::DeckFile::place_cards`). Cards an answer adds without a place go
in [piles of eight](play-mode.md#piles-of-eight), as the deck's preview shows
it if it is open, all of one answer's together (`card::play::Laying`); asked
for one column, `place_cards` makes it one. The request lists the open deck's
columns with their cards, by the rows its preview draws. As with a drag, a
sorted section becomes columns arranged by hand, cards not named stay
where they lie, and no copy is made or lost; two places in one answer never
take each other's copies. Without a column, cards go in a new one after
the row's last. At most 64 columns in a row and 32 rows; a row farther down
than the next is the next, and the answer says so. A **Free** section has
no columns, so it is left alone and the answer says that; the agent may
offer to make it columns first. Like a sort, it is a step of the deck's own
undo.

**Moving and copying** is the sidebar's own (`card::play::Library::transfer`),
with its rules: a name taken there gets a number ("Burn 2"), comments and
earlier versions follow a move, and the status bar offers the sets the new
format lacks. A folder that isn't there yet is made. Each is a step of its
own in the history, after the answer's other changes, so a deck changed and
moved in one answer moves changed. A line under the answer says what came
of it ("Moved Burn to Modern as Burn 2").

Out of a [shared collection](play-mode.md#sharing-a-collection) others would lose the
deck, so the app asks **you**, with the same question as when you move it
yourself; the agent never answers it. Until you do, the answer's list says
"Waiting for your answer to the app's question…", what it waits for counts
as not written, the rest of the answer and messages you send wait too, and
Enter answers nothing (it may be meant for a message). Cancel leaves the
deck, Copy makes a copy instead, and the line under the answer says which.
The app closed meanwhile, nothing was moved. (`workspace/constructed/agent_run.rs`,
`agent/panel/play_asks.rs`.)

**Swapping a card.** "Swap Shock for Lightning Strike in all my decks" takes
the copies out of each section and puts as many of the other in. Each deck
stays in its own format and at four copies; one that can't have the card is
left, and the answer says why. In one deck it is done at once. When more
than one deck would change, the app first lists what changes in which deck and
does nothing until you answer yes; the agent can't say it for you
(`agent/play/desk/swap.rs`). "What could replace Shock?" and "find a cheaper card that
does the same" are answered by `suggest_swaps`: the format's cards of the
card's colors with a role of it (removal, card draw, mana ramp and so on,
read from the rules text by `card::roles`), nearest in cost and type first. A
role is a guess, so the agent gives you a few to choose from.

**A pasted list** ("make a deck of this list" with the list under it) is read by
the app from your own message, not by the AI, as [Paste Deck List](play-mode.md#decks-from-and-to-other-programs)
reads one (`card::deck_list`): the same formats, the same matching among the
collection's sets. The text around the list is left out. A card no set of the
format has stays in the deck by name, and the answer names it, with the set
of yours that has it or a card of nearly that name; adding that set to the
format is your choice. A name several cards share is kept by name until you say
which. The check doesn't call such a deck too small or ask for its cards to be
replaced. (`agent/play/desk/pasted.rs`.)

**Finding things.** An action names a deck or collection by its name (a deck
with its folder, `Aggro/Burn`, as the request lists it, when two of a
collection share the name, or by its key, `SWE + NOR/Aggro/Burn`), left out the open one's;
a card by its key (`SWE:shock`), or by a name only one card of the format
has. They are looked up among what the library holds and what the same
answer makes, so nothing in an answer is ever read as a path. The
actions are made on copies first, in order, and become one change per deck
however many there were. An action on a deck that isn't there is an error
under the answer. One bad line of a list (a card the format's sets don't
have, a token, a count of 0 or over 250, more copies than there are to
take) is left out, shown as "⚠ Not made: …" on the deck's row, and goes to
the repair round.

**Writing them** (`card::play::Library::apply`, `play/edits.rs`): an
answer's changes are all checked before any is written, then written
together and recorded as one step of each collection's history ("Agent:
updated collections/SWE + NOR/decks/Burn.toml") with who asked and which AI. A
deck's change is a list of steps made on the deck as it is by then, not a
new text: what you changed meanwhile stays, and so do the columns and
places you dragged cards to and every field the app doesn't know. The
library writes only its own decks and `format.toml`s: `own_file` refuses
every other path (`..`, an absolute one, `sets.toml`, a game) and one that
leads through a link. Unsaved edits of an open deck are saved first, as a
step of your own, by the [preview's rules](play-mode.md#building-a-deck):
when another window saved the deck meanwhile your edits become "Burn (your
version)" and the answer changes that one, where your tab is; when they
can't be saved, or the TOML in the tab doesn't read, nothing of the answer
is written and the chat says why.

**Redo** works here as in a set's editor ([Applied
changes](#applied-changes)). An answer that only sorted a deck shares its
step with the deck's own ⌘Z and ⌘⇧Z: either way back or forth is that one
step.

**Undo** puts the files back as they were to the byte, renamed ones to
their names, an archived deck out of the archive; a deck the answer made
goes to the archive. A change whose deck was renamed or removed since
stays, and the status bar says so. A moved deck goes back with what you
changed in it since, a copy to the archive, a folder made for them only
while it is empty, and the sets added at the status bar's offer go too.
Your own click on Undo or Redo is not asked about again.

**The check** (`agent/play/check.rs`) is what the deck's preview says: a
card outside the format's sets or that no set has, more than four copies,
a main deck under 60, a sideboard over 15. A size counts only when the
answer brought it: a half-built deck you add two cards to isn't "too
small", and an empty new deck is fine. What `create_deck` or a list
couldn't do counts too. It never stops a deck from being saved.

Archived decks are in a request only when its message is about them
("restore", "deleted", "återställ", "arkivet"): the 40 newest, those it names first
(`agent/play/deleted.rs`).

**The request** (`play::sections`) has the collections with their sets and
decks, the other decks open in tabs, the open format's cards, a line each,
those most like the message whole ([the same ranking](#choosing-what-goes-in-full);
with no color named, the open deck's colors), and the open deck: each
card's text, how its sections are laid out, its notes, the facts the app counts (lands, curve, colors,
mana symbols, what Suggest Lands would give) and its checks. A card several
of the format's sets print (the same name, cost, type, stats and rules) is one
line and goes in whole once, the other sets at the end of its line. The [size
budget](#choosing-what-goes-in-full) is a set's, by the format's cards: a
collection of several big sets has its list shortened to names and costs, then
to keys; a format too big for even that (Legacy, Vintage) gets its cards
counted by color, card type and set instead, and the agent looks them up with
`search_cards` (without filters it lists every card, a page at a time).

The format's cards are read once and kept while their files are as they were
(`agent/play/pools.rs`): a request takes the cards the open deck or the
collection's card overview has read already, and the next message, the repair
round, a big job's rounds and the lookup tools the same ones; the card list and
the ranking's facts are made once for them (`agent/play/index.rs`).

**Reading any deck.** Of a deck that isn't open the request has only its name
and size; the agent reads it with a [lookup tool](#tools) when it matters, so
"compare Burn with Elves" or "which of my decks need work?" needs no tabs
open. With **Let the agent look things up** off it has no tools: the request then
carries the decks your message names (two at most), and the actions'
whole description. Its tools here (`mcp --play`, `agent/tools/play.rs`), all
read-only:

| Tool | What it answers |
| --- | --- |
| `search_cards`, `read_card` | As in a set, over the cards of the open format's sets: a reprint is one line, with the other sets that print it; `set` keeps one set's printings, `page` goes on past the first `limit` |
| `read_decks` | One deck of the library whole, as the request has the open one; up to eight side by side (cards, lands, curve, mean mana value, colors, the cards they share); or, asked for none, a line on every deck with the app's checks |
| `draw_odds` | How likely a deck is to have drawn what is wanted by a turn ([below](#decks)) |
| `read_comments` | A deck's whole review thread, or which decks are flagged or have comments |
| `suggest_swaps` | Cards of the deck's format that could take a card's place, best first ([below](#decks)) |
| `read_history` | What changed in a deck, or the last changes to a collection |
| `sample_hands` | Opening hands drawn at random, as **Draw Seven** does |
| `how_to` | How the actions of a topic work: the instructions sent with every message have a short list of them, the details are read when needed (`agent/play/guide.rs`) |

**Comparing decks** puts the differences first: cards, lands, average mana
value, curve, colors, creatures and other spells side by side, a column a deck,
then the cards they share and those only one has, long lists cut ("and 12 more").
Three decks or more are a line each, so nothing is wider than the chat. The app works the numbers out, for a model too.

**What came of it.** An answer whose changes couldn't be made, or were so already, says that
nothing was changed, whatever the AI wrote, and an error says in words what couldn't be done and why, by the card's
name (`agent/plain_words.rs`).

**What you read** never has a card's or deck's key, a file or a version's id:
each tool words its answer for the model, which needs them for its actions, or
for a person (`tools::For`), as the built-in helper shows it. A model is told to call
things by name too. Where two cards share a name, the set's tells them apart
("Bolt of Alpha").

**Odds** are counted by the app, never by the AI (`card::odds`): exactly,
from the main deck as it is, not by drawing many hands. A question may want
several things at once ("two lands and a two-drop by turn two"), each by
cards, type, color, mana value or words, at least or at most so many. The
answer has the opening hand and each turn up to the one asked for, on the
play (no card drawn on turn one) and on the draw. A mulligan isn't counted
in.

Reviewing answers before writing them, art, lore, `@` references to a
set's files and the memory of a set's history aren't part of it.

The stub knows a few phrasings ("create a deck named Burn with 4 Shock, 20
Mountain", "add 2 Shock to the sideboard", "compare Burn with Elves", "odds of
two lands by turn two", "help"). The evals have [deck
cases](agent-evals.md#deck-cases).

## Limited

In Play Mode's [Limited](play-mode.md#limited) the panel is about the event
in the active tab and its set (`agent/limited/`,
`workspace/limited/agent.rs`). It answers questions, advises, and changes your
own deck when you ask. It has short instructions of its own, no lookup tools
and no shell.

**What it is told** with each message:

- the open event: where you are in it, your main deck and sideboard with
  each card's text, the app's facts, suggested lands, cuts and deck, and
  your saved builds
- while it is your pick, the pack (or Arena offer) in front of you, with
  each card's place in the guide and the pick order; in a **Blind draft** it is
  told to quote no ranks unless you ask
- the set's pick order and analytics, from its saved drafts
- your other events of the set, the newest eight finished ones with their
  decks
- why an event can't start, as the Draft Lobby says it, when one can't

**What it is never told**, until you reveal the table: the other seats'
picks, packs and decks, the cards of packs you haven't had in hand, and the
seed. They are taken out of the event before the request is made
(`Draft::your_side`), and the figures of LLM bots' picks leave out drafts not
revealed. The lookup tools and Codex's shell are off here, as the set's
`drafts/` has it all; a Codex that can't turn its shell off isn't run.

**What it can do**, all to your deck in the open event:

| Action | Does |
| --- | --- |
| `move_cards` | Cards or added basic lands between the main deck and the sideboard |
| `sort_deck` | The main deck, the sideboard or both, by mana value or color |
| `set_basics` | Exactly so many added basic lands, the set's own |
| `suggest_lands` | What **Suggest Lands** does, to 40 cards |
| `suggest_deck` | What **Suggest Deck** does, once every card is picked |

It never picks a card, whatever it is asked: there is no action for it. Nor
does it start, close or reveal an event, save a build, or change another seat,
a pack, a card or a game; it says so, and what you can do.

An answer's changes are one step of the deck's own undo: **↶ Undo this
reply** and `⌘Z` in the deck both take it back. Cards picked since stay. If
you changed the deck yourself since, the answer's Undo leaves it and says so.

## Suggest text for missing fields

The card sidebar's "Card" section has one item, **Suggest text for
missing fields (n)** (also the palette's "Card: Suggest Text for Missing
Fields", and "✦ Suggest" on a lint about a blank field). It asks for all
of them in one message (`prompt::missing_fields_request`): a line per
face, `- face 2 (Insectile Aberration): flavor_text, art_prompt`, then
modern Oracle templating, the card's colors and rarity, the set's goals
and art style, and one `set_fields` action per face with only those
fields. The answer's changes are written at once and listed under it,
with "↶ Undo this reply" and a commit in the history. The stub fills the same fields with placeholder
text.

Which fields are missing is `card::missing::missing_fields`; a field is
missing when it is left out or blank, per face (0 the front):

| Field | Wanted on |
| --- | --- |
| `name` | every face |
| `mana_cost` | every face but lands, tokens, the back of a transform, meld or battle card and a flip card's second half |
| `type_line` | every face; a set one too when it is a creature, planeswalker or battle with no subtypes (the request says to keep it and add them) |
| `rules_text` | instants, sorceries, enchantments, sagas (chapters `I — …`), planeswalkers (`+1: …`), battles, Runes, non-creature artifacts and non-basic lands; creatures may be vanilla |
| `power`, `toughness` | creatures and vehicles |
| `loyalty` | planeswalkers |
| `defense` / configured counter | battles / [custom types](card-types.md#custom-card-types), e.g. `galder` on Runes |
| `flavor_text` | the front and a double-faced card's back, but not planeswalkers, Runes, sagas, classes, levelers, tokens or basic lands, nor the second half of a split, flip or adventure card |
| `art_prompt` | every face with art of its own, unless the card is a finished image (`card_image`) |

Set-level fields (`collector_number`, `rarity`, `artist`, `set_symbol`)
and the art files are never asked for.

## Suggest a fresh value for one field

Under it, the Card section has **Suggest name**, **Suggest type line**,
**Suggest rules text**, **Suggest flavor text**, **Suggest rarity**,
**Suggest mana cost** and **Suggest power/toughness** (**Suggest
loyalty** on a planeswalker, **Suggest defense** on a battle, **Suggest counter** for a custom type, named for its counter), also in
the palette ("Card: Suggest Name", …, "Card: Suggest Loyalty", "Card:
Suggest Defense"). Each asks for a new value of one field, made up from
the card's other fields and the set, whether or not the field is set: the
model never sees the value it replaces. It works on the face the
sidebar's Face switcher (and the preview's Flip) is on; "Back" shows on
the right then. Rarity is the card's, whatever the face. A row is grayed
out only where the face can't have the field and has none: power/toughness
("Not a creature"), mana cost on a land, a token or a costless back ("This
face has no mana cost"). `card::fresh` has the fields and those rules.

The request (`agent/fresh.rs`) is one message, `Suggest a new <field>
for the open card (open_card.toml, its back)…`, with what the value must
fit (a name: the type line, rules, flavor, colors and art prompt, and no
other card's name; a type line: name, rules, cost, stats; rules text:
modern Oracle templating, the color pie and New World Order at its
rarity; flavor text: under 25 words; a rarity: complexity, power for the
cost, legendary, the set's rarity goals; a mana cost: rules, stats and
rarity under modern norms, in the card's colors (the frame color is
named, not the cost); power/toughness, loyalty, defense, custom counters: cost, rarity
and text), and asks for exactly one `set_fields` action with only that
field (`power` and `toughness` together). Its prompt is the usual one
(`prompt::user_prompt`, which hands it to `fresh::user_prompt` when
`AgentContext::fresh` is set) with the field taken out everywhere:

- the open card's TOML is sent without the field on that face
  (`card::fresh::strip`); a name goes with `art` and `card_image`, which
  are named after it;
- the open card is called `open_card.toml` and is left out of the card
  list and the goals (its full TOML is below);
- no lints and no thread: they could quote the old value;
- for a name, wherever the old name still shows (another card's text,
  old-style rules text) it becomes `CARDNAME`, and the file's name (for
  the front) `open_card`.

The system prompt's examples are invented cards, so they never give a
sample card's values away either.

The answer must be exactly one `set_fields` of the open card (as
`open_card.toml` or its real file name), on that face, setting exactly
the field's keys to values that aren't blank (a rarity must be one);
anything else is refused with an error and nothing changes
(`fresh::check`, in `actions::parse_reply`). The change is written at
once and listed under the answer (`name: Serra Angel → …`), with "↶ Undo this reply" and a commit in the history. A new name doesn't rename the file or the art:
the card keeps showing its `art` path, but its other versions, found by
name (`card::art_versions`), no longer belong to it (the set's lints list
them as unmatched art). The stub answers with a made-up value
other than the current one.

## Adding a backend

A backend implements `AgentBackend` (`agent/mod.rs`):

```rust
pub trait AgentBackend: Send + Sync + 'static {
    fn name(&self) -> &str;                       // shown in the panel's header
    fn greeting(&self) -> &str { … }              // the thread's first message
    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>>;
}

pub struct AgentRequest {
    pub context: AgentContext,                    // the set, its cards, the open card
    pub message: String,
    pub history: Vec<(Role, String)>,             // the thread so far, oldest first
    pub stream: Option<UnboundedSender<String>>,  // send text as it arrives (optional)
    pub chat: Option<session::ChatState>,         // the chat's session, for a CLI that keeps one
}
```

A backend that keeps a conversation per chat implements
`session::SessionCli` (run one turn: one-shot, a new session, or
resumed) and answers with `session::reply`, which picks resume or seed,
builds the message ([Sessions and compaction](#sessions-and-compaction))
and returns the session in `AgentReply::session` for the chat to keep; the
Claude and Codex CLIs do. Others ignore `chat`.

`reply` runs on a background thread. Dropping the future means the user
pressed Stop: release whatever is running (kill the process, abort the
request) in a `Drop` impl, as `cli_process::KillOnDrop` does (the Claude
and Codex backends run their CLI through `cli_process::stream_lines`,
which guards it, and the art backends, Play Mode's bots and the model
list through `art::process`). `KillOnDrop::spawn` is the only way to
start one, and it guards the CLI from the instant it exists until it has
exited (its output closing isn't enough): a quit as it starts, or after
it closed its output, still kills it, and a time limit covers the whole
run. Killing a CLI kills what it started too (a process group of its own
on Unix, a job object on Windows), so a stopped request really stops
rather than finishing on the user's plan: npm's `codex` is `node` running
the real `codex`. That holds for Stop, a timeout, pausing or closing a
draft, leaving or closing a game, quitting (the app's quit hook calls
`cli_process::quit`) and a signal that ends the app, such as Ctrl-C
in the terminal running a subcommand. Once the app is quitting no CLI
starts: quitting doesn't drop the app's tasks, which go on until it
exits, so what would start one then (an art batch's next card, a card's
next image, a bot's next pick) gets "was stopped" instead, and
an art batch starts no next card at all (`cli_process::quitting`).

Run from a terminal, the app keeps each CLI out of the terminal's
foreground process group, so a tool a CLI runs that prompts there
(`sudo`, say) is stopped as it reads and waits until Stop, the request's
time limit (the agent's chat has none) or quitting kills it; the Codex
and Claude CLIs themselves never read the terminal, their input and
output being pipes. Ctrl-Z suspends the app but not its CLIs, which go on
with a request already sent until their output pipe fills, and end with
the app on Ctrl-C, `kill` or the terminal closing.

For example, an Anthropic API backend (`agent/anthropic_api.rs`) using
`ANTHROPIC_API_KEY`:

1. In `reply`, build the request from `prompt::SYSTEM_PROMPT` (as `system`)
   and `prompt::user_prompt(&context, &history, &message)` (as the user
   message), with a model such as `claude-sonnet-5-5` and `stream: true`.
2. POST it to `https://api.anthropic.com/v1/messages` (headers `x-api-key`,
   `anthropic-version: 2023-06-01`) with any HTTP client (`gpui`'s
   `http_client`, or `reqwest` with blocking I/O on a thread of its own),
   send each `content_block_delta` text to `request.stream`, and collect the
   whole answer.
3. Return `actions::parse_reply(&context, &answer)`.
4. In `choose_backend`, return it when `MTG_AGENT=api` (or when
   `ANTHROPIC_API_KEY` is set and there is no `codex` or `claude`).

To see whether a new backend (or a prompt change) answers well, run the
eval suite against it ([agent-evals.md](agent-evals.md)).

A backend may also answer without the text protocol (tool use, structured
output); it then builds the `AgentReply` itself, but should still validate
cards with `Card::from_toml` before returning `CreateCard` or `UpdateCard`.
