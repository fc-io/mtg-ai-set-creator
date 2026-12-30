# TODO

The project's rough roadmap. It isn't always up to date: the commit log
and the open issues are the record. Keep it as current as you can: when
you start something, move it to "Now"; when it lands, delete it here or
note what's left of it.

## Now

- [Play Mode](docs/play-mode.md): its own window, the limited set picked
  in it, the Play library for constructed. Booster, Sealed and Arena have
  offline coverage. Try a live provider draft and review latency, usage
  and strategy quality. Constructed is the editor's workspace on
  the Play library ([Constructed](docs/play-mode.md#constructed)), and its
  agent changes decks ([Decks](docs/agent.md#decks)); left of it: time a
  format's card overview of 1,000 cards in a release build, try its drags
  with a real mouse (tests drive real mouse events offscreen), and share the
  deck area's columns with the Limited deck builder's
  (`draft_view/play/builder.rs`) as one component. Next: the Windows and Linux
  menu bar's Play Mode menu on those
  platforms (tested offscreen on macOS only). Sealed and Arena: generate
  opponents after the deck is built. Later: per-seat model
  selection, named guide snapshots, and separate foil and art versions in
  the draft preview.
- Draft bots' [thinking level and speed](docs/play-mode.md#thinking-level-and-speed):
  built and tested with fake catalogs and argument builders, never yet
  against a provider. Check a live draft at Fast on Codex
  (`service_tier="priority"`) and on Claude (`--fast-mode on` under `-p`
  with `--setting-sources ""`: does print mode take it, and does it bill
  as extra usage?). Next: the same speed menu in the agent panel's header
  (the shared `agent::model_options` already has `Speed`, `offer` and
  `speed_args`; the panel's backends would pass them), and in the game
  table's LLM bot, which keeps only a model label today.
- The game table's LLM bot, judge, coach and review
  ([Games](docs/play-mode.md#games)): built and tested with a scripted
  transport, never yet against a provider. Play a live game against
  Codex and Claude and review latency, request counts per turn and game,
  play quality and the judge's rulings. Rough: a reply in flight is
  dropped (and paid for) when a person's move changes the table while the
  bot thinks.
- [Draftmancer export and Cockatrice play](docs/draftmancer-plan.md):
  [One-click GitHub Pages publishing](docs/draftmancer-github-pages-plan.md)
  proposed alongside manual HTTPS hosting. Confirm the hosting choice.
  First verify a small draft and deck import on two machines.
- Agent sessions and compaction: built
  (`docs/agent.md`, "Sessions and compaction"). Each chat goes on in a
  Claude (`--session-id`, `--resume`) or Codex (`codex exec resume`)
  session kept in its file; a resumed message sends only the request
  sections that changed (by hash), the open card every time, and what
  the session hasn't seen of the chat. A new session (another backend,
  a moved set, new instructions, a resume failing because the session
  is gone or full, retried once) is seeded from the chat, its older
  messages summarized by one call to the same CLI when over the budget
  (kept as `compaction`), else the mechanical summary. Smoke-tested by
  hand with haiku and gpt-6-luna, and the CLIs' own compaction in long
  sessions with haiku and gpt-6.2-astra. A message over 100,000
  characters isn't sent. Fredrik to review and try. Left: Codex's
  full-context error hasn't been seen for real (its session compacted
  instead); a
  CLI that compacted its session has no way to tell the app, so the
  chat's summary is only written when a new session is seeded; a
  summary written before a turn that then fails is not kept.

- The agent's context, chosen per request: built (`docs/agent.md`,
  "Choosing what goes in full"). The cards and lore pages a request is
  about go in full (named, open in tabs, linked to the open card, alike
  in color, type or mechanics), the request is ordered stable parts
  first for prompt caches, and a size budget trims by fixed priority
  (`agent/prompt_parts.rs`, a list of named parts with sizes). With Codex
  the eval suite went from 96.1 to 100 with repair on, for about 1.3k
  more input tokens per request (`docs/agent-evals.md`). Then a set map,
  the set's voice, real cards as examples, what you're working on
  (selection, recent cards), a setup per kind of request (parts and
  effort), focused rounds, the Context inspector and a system prompt
  line on reminder text: the suite at 100 for 7% fewer input tokens and
  10% less time (`docs/agent-evals.md`, "The context parts"). Left: the
  design parts showed no gain at the suite's ceiling (kept small); a
  harder design case would tell; `relevance::MIN_SCORE` unchanged.

- The agent's memory of a set: built (`docs/agent.md`, "Memory"). The
  recent changes from the history with the request each came from, who
  wrote each field (the user's marked on cards both wrote, also in the
  repair round), the changes the user undid or rewrote soon after
  (recorded in `.mtg/agent/memory.json`, the most relevant few sent;
  three of a kind suggest a rule), and the Agent Instructions (`notes.md`, in
  full near the top; `update_notes`, Save this chat's decisions as Agent Instructions).
  With Codex the eval suite went from 99.0 and 98.1 to 100 and 100
  (`docs/agent-evals.md`, "Memory"); "do the same for blue" from 476,000
  input tokens on average (and one failure in two) to 31,000. Fredrik to try. Left: a keep-my-wording case Codex fails
  without the marker; suggestions for a rewrite that isn't shorter,
  longer, emptied or undone only quote the user's latest text; a fresh
  value of one field gets no memory.

- The agent checks its changes and repairs them: built
  (`docs/agent.md`, "Checking the agent's changes"). After an answer (each
  round of a big job too) the files it wrote are checked: cards parse,
  new lint errors and warnings, text that doesn't fit at a readable size;
  problems the answer brought go back to the chat in one repair round.
  Fredrik to try it with Codex and Claude. Left: the readable size (60% of
  the normal size) is a guess to tune on real sets; lore pages and print
  files are only parsed, not checked further.

- A set open in two apps (the dev build and the installed beta): built
  (`docs/development.md`, "A set open in two apps"). A window holds
  `<set>/.mtg/open.lock` (the system's advisory lock) while its set is
  open; opening a set another app holds asks Switch to It (macOS), Open
  Anyway (marked in the status bar until the lock comes back) or Cancel;
  at launch the window waits with no set open; writing subcommands warn.
  Fredrik to try. Left: Switch to It brings the other app forward, not
  its window on that set; it isn't offered on Windows and Linux; an app
  opened anyway takes the lock back only when its window is next active;
  builds from before the lock take none, so the installed beta sees
  nothing until it updates.

- Creature-type lore pages: built (`docs/lore.md`, "Creature types").
  `lore/creature types/` (an older `creature_types/` moves there on
  opening), the `Creature type: Dragon` line, cards of the type on the
  page's Preview and the page *by type* in their sidebars, the agent
  given the page with a request about such a card, Set ▸ New Creature
  Type…, Lore: Add Creature Types to Pages…, and the default lore README
  explaining the pages the app picks up. fc-io/swe moved and updated.
  Fredrik to try. Left: a type in the set's language is matched by the
  dictionary's plurals only roughly (`-ar`, `-er`, `-or`, `-r`, `-n`).

- The agent's changes apply at once, no Accept / Reject: built
  (`docs/agent.md`, "Applied changes"). Each answer's list is written as
  it lands (Accept all's path, in batches, renames last), a row per card
  or file whose click opens its diff, warnings shown, one "↶ Undo this
  reply"; the Agent changes setting, the run's "Apply each round as it
  comes" switch and the queue's "waiting for review" note are gone. Big
  jobs have no round limit any more (Rounds per run is gone): a run
  stops only after 3 rounds that changed nothing and didn't lower the
  count, or on repeated errors. Fredrik to try. Left: Undo is answer-level only (no per-row revert: a
  new card's file and a card updated and renamed in one answer aren't
  tied to one row).

- Set News overview: built (`docs/features.md`, "Set News"): the cards, lore
  pages, keywords, art styles, print runs, boosters and card template added,
  changed, archived and restored per day, from `git log --name-status`.
  Fredrik to try. Left: an archived card opens the Archive without
  selecting its entry (the Archive has no API for that) and shows its
  English name (the archive keeps only that); field lists only in sets
  with their whole history local (not in partial clones).

- Queued prompts in the agent panel: built (`docs/agent.md`, "Queued
  prompts"). Send while a request runs queues the message in its chat;
  each goes when the one before is done, errors included; Stop pauses
  the queue, a reopened one waits for Resume queue. Fredrik to try.

- Duplicate Set… and new sets in `~/Documents/MTG Sets` without a folder
  picker: built (`docs/features.md`, "Workspace"; `docs/github.md`,
  "Duplicating a set"); New Card moved to the Set menu. Left: sharing a
  duplicate and its invitations are tested with a bare remote only, not
  against GitHub itself; Fredrik to try with a real shared set.

- The agent renames card files: built (`docs/agent.md`, "Renaming
  files"). `rename_card` (and `rename_lore`) as rows of the answer: the card's
  art versions and part overrides named after the old file move with it,
  print runs, boosters, `art` paths, lore links and open tabs follow, up
  to 500 an answer in one history commit, Undo moves them back. Fredrik
  to try ("rename all card files to the Swedish names"). Left: the file
  tree's Rename… of a card still moves only the file (it could use
  `card::rename`); Markdown links in lore pages to a renamed file aren't
  rewritten; a print action in a later answer than a rename still names
  the card by its old id. Every slug folds accented letters
  now (`card::fold`: `Bjära` → `bjara.toml`); existing files keep their
  names until renamed. Art's name keys (`art_match::normalize`, and
  `clean_name` for new versions of a card without `art`) still drop
  them (`Bjära` keys as `bjra`, so its art from the app is `Bjra.png`):
  folding the key too would stop art that matches only by the old key
  (`ther_vial.png` for Æther Vial) from matching, so it needs the old key
  as a fallback first.

- Languages, Swedish first: built (`docs/languages.md`): `language = "sv"`,
  cards' `[lang.sv]`, the dictionary (`crates/card/locales/sv.toml` and a
  set's `locales/sv.toml`), Swedish keyword reminders, the renderer, the
  EN/SV preview toggle, `translation-missing`, the agent's `set_fields
  lang.sv.*`, Cockatrice in the set's language, card names in the set's
  language in tabs, Issues, overviews and pickers (View ▸ Show Card Names
  in English switches back), and the agent shown how the set's translated
  cards are already worded (the most alike first, `agent/wording.rs`) to
  match it. Left, open questions:
  - Magic Set Editor export writes the English and drops `[lang.sv]` (MSE
    has no place for it; keep it in the card's `[mse]` extras?).
  - Names left English on purpose: the agent's review list and chat,
    history, print run and booster sheets, the art batch list, file
    names (`docs/languages.md`, "Names in the app"). Revisit if they're
    missed; the card tab's EN/SV preview doesn't follow View ▸ Show Card
    Names in English.
  - Swedish typography: quotes are drawn English-style (“…”, Swedish
    uses ”…”); long compounds shrink the text rather than hyphenate.
  - Reminder templates: `{N:s}` is an English plural and `{text:a}` has no
    article in Swedish (en/ett); `{N:singular|plural}` works. Rarity
    letters on the collector line stay C/U/R/M.
  - The Swedish terms are first choices (Magic was never printed in
    Swedish): have Swedish players review `locales/sv.toml`.
  - A Translate quick action in the card sidebar (today: ask the agent).

- Automatic updates (Velopack) and About's build info: on for Beta
  since v0.1.5-beta.9 and for Stable since v0.1.6
  (`MTG_UPDATES_ENABLED=1`; the macOS builds signed and notarized since
  beta 12, Windows unsigned; `docs/auto-updates.md`: status, proofs, what's left;
  `docs/production-builds.md`, "Automatic updates"; `docs/features.md`,
  "About and updates"). Proven: beta 9 to 10, 10 to 11 and 11 to 12 (on
  macOS an unsigned install to the signed one) installed with its
  installer on Windows, macOS and Linux (x86_64, aarch64) by the Update
  test workflow; v0.1.6 installed with its stable installer finds
  itself up to date on Stable on every platform (`update-test --check`).
  Left: Windows signing (Fredrik), the macOS
  all-users install's password prompt untested (beta 9 and 10 installed
  that way can't update; from beta 11 the `.pkg` installs for the user
  only, so only older installs are left there), no delta packages, and the `.dmg`, `.zip` and
  `.tar.gz` copies don't update themselves.
- Dev and beta builds name themselves: built
  (`docs/production-builds.md`, "The app's name"). "Card Set Creator
  (Dev)" and "(Beta)" (`build_info::current().display_name()`, and
  "(Dev, with AI integration)" in full) at the title bar's right (none
  for a release), in the window title, the menus, About, `--version`,
  the macOS menu bar, Finder and Dock (a dev build's `.app` is `Card Set
  Creator (Dev).app`, with a DEV band on its icon; a beta's stays `Card
  Set Creator.app` for Velopack, shown as "(Beta)" through a localized
  display name), the Windows `.exe`'s FileDescription and the Linux
  `.desktop` entry. Fredrik to try. Left: the Windows installer and Start
  menu entry keep "Card Set Creator" (`--packTitle`): whether a Velopack
  update with another title renames the shortcut (and unpins it) is
  untested, so betas don't change it; `script/run` and `cargo run` show
  the binary's name in the macOS menu bar, as before.
- Card frames as printed: done (the audit of 36 differences from Scryfall
  scans, then its nits, compared with the prints' real art under ours;
  `docs/templates.md`). Left, small: the nyx starfield is procedural, so
  its stars aren't where print's are and its grain is a little less
  colorful; the fuse bar's proportions are checked only against a
  digital print.

- Creature and Mana cost overviews: built (`docs/features.md`). The set's
  creatures (P/T, the P/T combination chart, the P/T grid, stats by mana
  value) and mana costs (curve, pip intensity, generic against colored,
  X, cost shapes; a summary of the picked type, or of the nonland cards)
  beside the goal preset's real cards and their real,
  unscaled counts, under the shared filter (its row's Including / Exactly
  color mode applies to both sides). Presets now carry per-card numbers
  (`crates/card/presets/*.cards.csv`, with face rows for split,
  adventure and modal DFC cards); with a type picked, each face of that
  type counts with its own cost (an adventure under Instant), and color
  and mana value judge that face too (one face must pass all three);
  the Costs setting (Each face / Card's mana cost only) counts each card
  once by its own cost instead. Fredrik to try. Every bar, mana value
  columns included, lists its cards in place and leaves the filter as it
  is (Fredrik didn't want a mana value click to change it). Left: the goal's cards can't be filtered
  by the search or by type words that aren't main types.
- The agent sees cards' earlier versions: built (`docs/agent.md`,
  "Earlier versions"). A chat message carries the open card's last 12
  versions from the set's history (and those of cards referenced with
  `@` or named in it), each as the fields it changed, before → after,
  so "bring back the previous flavor" proposes the old text instead of
  asking for a paste; a long chat's summary keeps what older answers
  changed, with values. Fredrik to try on Kilnwick Fanatic. Left: a
  renamed card file's versions before the rename aren't followed.
- Varied art framing: built (`docs/art.md`, "Framing"): an image of a
  card without an art prompt, in a style without composition notes, gets
  a random calm distance, viewpoint, gaze and placement for its card's
  type, not a side profile; written art prompts and styles with
  composition notes get none (they made swe's art worse), and the dutch
  angle, over-the-shoulder, from-behind and lunging options are gone.
  The agent is asked to vary framing. Art prompts are English again:
  the agent writes them in English in any set, the `art-prompt-language`
  lint flags one that isn't (swe's are all Swedish: Fix lints translates
  them, its requests carrying each card's art_prompt so a round does
  many) and the answer's changes warn. Fredrik to try. Left: the
  sample set's `classic-painterly` copy still has the old composition
  note ("readable as a silhouette"); update it with the sample's next
  publish.
- Codex art keeps a partly failed batch: built (`docs/art.md`, Codex).
  When a card gets several images, those of the runs that work are kept and
  the status bar says what didn't ("1 of 4 images failed: …"); a run stopped
  after 20 minutes (a dead process; a slow run waits for the ChatGPT
  image allowance) is tried once more; a run's
  `generated_images/<thread>` folder goes even when it fails or is
  stopped; an art batch starts no new run while one has gone 4 times the
  backend's time per image (2 min for Codex: the allowance is spent),
  and its status, the card's tile and the CLI say what it waits on;
  Codex draws at most 3 at once (`--parallel 6` says so and uses 3).
  Fredrik to try. Left: mflux still draws a batch in one go and loses it
  on a failure.
- Merged MSE reminders and `{this:creature}` by type: built
  (`docs/keywords.md`, `docs/mse.md`). Import splits a reminder MSE
  merged for several keywords (Altaroth, Vespoid) by its reminder atoms,
  dropping the parts the app draws; a keyword line with another
  keyword's reminder gets the set keyword's after it, never twice.
  `{this:creature}` names a non-creature permanent by its type ("this
  land"); MSE's `this_or_that("creature")` imports as
  `{this:creature|that}`. Fredrik to try.
- The set symbol in the template: built (`docs/templates.md`, "Set
  symbol"). A set's symbol is `template/set-symbol/symbol.svg`; older
  sets' root `symbol.svg` (named by `set.toml`'s `symbol`) moves there
  on open in one history commit; MSE import writes it there (or
  `symbol (imported).svg` beside a set's own), export reads the symbol
  cards show. Set symbol overview fetches Magic icons, imports and
  generates alternatives and shows the five rarities as cards draw them.
  Left: a card whose own `set_symbol` names the moved root file isn't
  rewritten. Fredrik to try.
- The set page split in three, and goals.toml: built (`docs/features.md`,
  "Set page", "Goals", "Cards", "Issues"; `docs/set-format.md`, "Goals").
  `set.toml` keeps the numbers against the goals, the skeleton (a cell
  opens Cards filtered), curves, archetypes and keywords with a summary
  line; Cards and Issues are virtual rows under `set.toml` in the tree;
  the goals are `goals.toml` (older sets' `[targets]` move there on open),
  its Preview the goal settings. `set.toml` has its own row again, with
  a Preview of its settings edited in place (`docs/features.md`,
  "set.toml"); Set overview is a virtual row under it. Issues' Fix all (n) and a
  row's Fix apply one-click fixes directly (one history commit); only
  kinds without one go to the agent. Fredrik to try.
- Keyword files: built (`docs/keywords.md`). One TOML file per keyword
  in `keywords/` (older sets' `[[keywords]]` move there on open), the
  Keywords page and each file's Preview (fields edited in place, example
  cards, the cards using it), reminder templates with plurals, numbers in
  words, a/an, costs and `{this:creature}`, MSE's reminder scripts
  translated both ways, agent actions. Renaming a keyword (its file in
  the tree, its name on the Preview, the agent's `new_name`) renames it
  on the set's cards in one history step; the Preview explains
  `{this:…}` and CARDNAME with examples (a land and an Aura beside the
  creatures) and ends with the cards using it; its "How it works" and
  "Example card from the set" fields are gone. Left: `has_pt()` and
  other MSE tests of the card aren't translated. Fredrik to try.
  Keyword actions (a pattern ending with ".": `Stonecast {N}.`) get
  their reminder after their sentence, also after a cost or inside one,
  in Swedish too; the `keyword-translation` lint and the agent's review
  warning catch a keyword with no Swedish name. Fredrik to check the
  Stonecast cards in swe.
- Subfolders in every content folder, with drag and drop in the tree:
  built (`docs/card-format.md`, "Subfolders"; `docs/features.md`,
  Workspace). Left: card ids can't hold spaces (a folder name with spaces
  only matters when two cards share a file name); restoring an archived card can make another card's plain name
  ambiguous (the print check says so); multi-select drag isn't done.
  Fredrik to try.

- Magic Set Editor import and export: built (`docs/mse.md`). File ▸
  Import ▸ / Export ▸ Magic Set Editor Set (.mse-set)…, `import-mse` and
  `export-mse`; the `mse` crate, tested with real MSE files (MSE 0.3.8 and
  2.0.2: modal DFCs, sagas, planeswalkers, images) and a golden export of
  the sample set. Fredrik to try with MSE itself (not run here: no macOS
  build). The set symbol, custom keywords (keyword files, reminder
  text drawn on cards, MSE's common reminder scripts translated), frame colors (blends,
  three to five colors, colored artifacts) and `<i>` italics convert
  both ways. Left: meld and class cards have no MSE frame; export takes
  only the art shown, not other versions; keyword reminder scripts
  beyond those in `docs/mse.md`, "Keywords" (tests of the card such as
  `has_pt()`) aren't run.

- Agent art for cards it creates in the same answer: built
  (`docs/agent.md`, "The protocol"; `docs/art.md`). A `generate_art`
  naming a `create_card`'s file goes with the new card (on its review
  item) and starts on the file written. Fredrik to try with Codex.

- A flag's note is the thread's first comment: built
  (`docs/card-format.md`, "Flags" and "Flag notes from older versions").
  Flagging with a note writes a comment and `flag = true` (also the
  agent's `{"flag": "note"}`, as "Agent"); Edit Note is gone everywhere,
  and Flag for Review… on a flagged card opens its Review view to reply;
  the Review view has no flag-note notice; `flag:` searches the thread.
  Older string flags move into the thread when a set opens or syncs
  (`card::flag_notes`: the author from `git log -S`, one commit, a
  `<stamp>-flag-<hash8>.md` file both sides write alike). Fredrik to try.
  Left: a note an older app writes after the set opened waits for the
  next open or sync.

- Review threads and Issues' flagged rows (Fredrik's two TODOs): built
  (`docs/card-format.md`, "Review threads"; `docs/features.md`, "Flags
  for review"; `docs/github.md`, "Review comments"). Issues' flagged rows
  show the mana cost beside the name and the thread's last comments,
  with Clear flag; a card tab's Review view
  (Send, Resolve, Reopen) writes one file per comment in
  `reviews/<card id>/`, by the GitHub login, synced without conflicts,
  moved with renames and archived with the card; the sidebar shows the
  last comments and Open Thread; the agent sees them. Fredrik to try.
  Left: archiving a whole folder of cards leaves their threads.

- Flags and review threads for constructed decks: built
  (`docs/play-mode.md`, "Reviewing a deck"; `docs/deck-format.md`, "Flag
  and review thread"), by the cards' code. Fredrik to try. Left: a comment
  can't be about one card of the deck (nor about a card's field); a card
  restored from the archive beside another of its name puts its comments
  in that card's thread (a deck's go to its own).

- Flags for review, the History tab's count and lint freshness: built
  (`docs/features.md`, "Flags for review"; `docs/card-format.md`,
  "Flags"). A card's `flag = true`, set from Card ▸ Flag for
  Review… (`⌘⇧L`), the sidebar, the tree's menu and the palette, shown in
  the tree, on tabs, on the overview's cards and in the sidebar; Filters ▸
  Review, `flag:` in the search box, the overview's Flagged (n) and ✦
  Review flagged (the agent, into the review list); `card::flags::toggle`
  for other views. The History tab reads "History 12" (• for changes not
  yet a version); LINTS and the overview's lint list say when they were
  checked or that they are out of date while a card's TOML doesn't parse.
  Fredrik to try. Left: the flag doesn't say who set it or when (the
  file's History has that); the overview's context menu gets Flag for
  Review from the overview-list work.

- Art styles: built (`docs/art-styles.md`): `art styles/<id>.toml` files
  with 24 detailed built-ins copied into new sets (and Set ▸ Copy Default
  Art Styles into Set), `set.toml`'s `art_style` as an id (text still
  works), per-card and per-face `art_style` from the sidebar's Style ▾,
  Generate in style ▾, the Create New Art Style page (blank or Duplicate,
  new files only), Draw All Art in a Style… (new
  versions only; the current filter's cards or all, fixed at Generate),
  Apply to the N cards in the filter (sets `art_style`, one step), reference images for Codex and OpenAI, the agent's
  `create_art_style`, `update_art_style` (edits in place, built-ins
  copied in first, `new_id` renames), Duplicate in the file tree, and
  Write an Art Style from the Lore. Fredrik to
  try. Left: a style is edited as TOML (no form yet); fal.ai and
  mflux ignore reference images; the style batch's confirmation can't
  pick cards beyond the card filter (or all).

- Progress for the set page's actions and the skeleton's type filter:
  built (`docs/features.md`, "Set overview"). Fill skeleton gaps and Art
  for cards without art turn into a spinner and Stop / Cancel while they
  run, with a strip under the heading (Fill: asking with the elapsed time,
  then "N cards created → Open agent panel"; art: bar, a tick per
  card, Retry failed, Cancel all, Details); the skeleton's Type dropdown
  shows one card type against its goal shared out over the cells, kept in
  `.mtg/session.toml`, and Fill skeleton gaps asks for that type. Fredrik
  to try. Left: a type's cell goals are an estimate (the goals have no
  type per color × rarity); the offscreen screenshots can't open the
  dropdown or click the art confirmation (it takes Return now).

- The agent's print run and booster actions: built (`docs/agent.md`,
  "Print runs and boosters"): create_print_run, update_print_run,
  delete_print_run, create_boosters, update_boosters, size_runs, generate
  and check, listed under the answer with summaries and TOML diffs, Undo.
  Fredrik to try "create print runs for 24 draft boosters". Left: sizing
  a second event reuses the set's template runs (rare-sheet, …) when they
  exist, so the agent must make its own runs for separate physical cards.

- Getting started: built (`docs/features.md`, "Getting started"): the
  empty center's Connect an AI / Connect GitHub cards, their pages
  (Help ▸ Set Up AI… / Set Up GitHub…), and the agent panel's "No AI
  connected" banner while the stub answers. Fredrik to try. Left: the
  first launch is "no recent sets"; there is no way to dismiss the
  welcome while GitHub isn't connected.

- Cleaner set page, Goals page and Print page: built. The set page keeps
  its numbers and the heading's buttons (Edit Goals, Fill skeleton gaps,
  Art for cards without art); the Goals page (`docs/features.md`, "Set
  overview") edits every goal; File ▸ Print… (`⌥⇧⌘P`) opens the Print page
  (`docs/print-runs.md`, "Printing"). Fredrik to try. Left: printing the
  filtered cards (only booster files, runs and all cards for now); All
  cards' print setup isn't saved past the window.

- Automatic collector numbers: built (`docs/set-format.md`, "Collector
  numbers"); the "Renumber cards" button is gone. Fredrik to try. There
  is no way to lock a finished set's numbers (left out to keep it simple).

- AI Prompts page (Help ▸ AI Prompts): built, read-only (`docs/agent.md`).
  Left: editing the prompts, which Fredrik deferred.

- Lore: built (`docs/lore.md`): `lore/` in every set, Markdown tabs
  with Edit / Preview / History, New Lore Page… templates, cards' `lore`
  links both ways, the agent's lore digest, `create_lore` / `update_lore`
  and quick actions (lore writes are rows of the answer's changes too), pages
  marked `Agent: always` that every request carries in full (the set's
  own rules; fc-io/swe's `lore/sprakbruk.md` is marked). Fredrik to try. Left: renaming a page doesn't update
  the cards that link its old id; Preview has no tables.

- GitHub sharing and sync: built (`docs/github.md`). Fredrik to register
  the OAuth App under fc-io (Settings ▸ Developer settings ▸ OAuth Apps,
  Device Flow on) and give its client ID, to build in as the default;
  until then sign in with a pasted token. Conflicts now hold back only
  their own files (everything else keeps syncing; GitHub keeps theirs
  until settled), the status bar says how long they've waited, a set
  opening with one shows a Resolve Now banner, a set cloned without the
  app (`git clone`, GitHub Desktop) offers Turn On Syncing (Fredrik to
  try on Windows), and a git merge or rebase
  left half-done by hand has its own status and dialog (Abort, I've
  Finished It). The AI merge shows only with an AI connected, plus Let AI
  Merge All (two at a time, each left to review). Force Sync… settles
  every waiting file with the side that changed more (or Use Mine), after
  a confirmation; a normal commit and push. Fredrik to try with two
  people. Open from GitHub shows its progress (step, megabytes, speed,
  a bar, Cancel) and downloads only the newest version of each file (a
  partial clone; fc-io/swe 450 MB in 27 s instead of 2.0 GB in 101 s;
  `docs/github.md`). Fredrik to try a real download in the app, and the
  History tab offline.

- Print runs and collated boosters: built (`docs/print-runs.md`): print
  runs in `print runs/`, booster files in `boosters/` collated from them
  without replacement, Size runs for N, stale-run warnings, zoomable
  previews; Fredrik to test and give feedback.
- One zoom for every tab (`⌘+`, `⌘−`, `⌘0`, `[ui] zoom`;
  `docs/development.md`, "Zoom"): built; Fredrik to try it. Left: popup
  menus, tooltips and the docks don't zoom (a separate UI scale could),
  and a few fixed widths (the settings' label column, the overview's
  header buttons) crowd at 200% and up.

- The downloadable sample set: built (`docs/sample-set.md`). It is
  published in this private repository, so only collaborators (signed in)
  can download it; making it public for everyone needs a public repository
  created by fc-io (e.g. `fc-io/mtg-sample-set`; fclawbot can't create
  repositories under fc-io): then `MTG_SAMPLE_REPO=fc-io/mtg-sample-set
  script/publish-sample` and change `sync::sample::DEFAULT_REPO`.

- `@` references in the agent's composer: built (`docs/agent.md`,
  "Referencing files"): a fuzzy picker over the set's files, tokens as
  pills, the files' contents sent ahead of the open card. Fredrik to try.
  A file now goes whole up to 100,000 characters (150,000 for all), so
  "make the 200 creatures in @lore/world.md" sees all 200; a longer one is
  cut with a note telling the agent to work from what it has, and its
  `update_lore` is refused. Left: a lore page the request didn't carry at
  all can still be rewritten from its digest line (Draft Lore relies on
  it; the answer's changes show what went).

- Switching models: built (`docs/agent.md`, "Switching models"). The
  agent header's "Codex · gpt-6.2-sol ▾" lists each installed CLI's
  common models, with the rest (asked of the CLI, else curated) and
  Custom… under More models, per chat; Settings
  ▸ Agent has the same lists. Fredrik to try.

- Reasoning effort and art waiting for the agent: built (`docs/agent.md`,
  "Reasoning effort", "Art waits for the agent"; `docs/art.md`, Codex).
  The header's "xhigh ▾" beside the model (Codex's configured effort,
  else xhigh; Claude's `--effort` when picked), the setting
  `MTG_REASONING_EFFORT`; no new Codex art run starts while the agent
  answers; the pending status says "Thinking… 0:42 · art is generating
  (3 images)". Fredrik to try. Left: only the agent panel says art
  waits; the art job's own status (status bar, sidebar) doesn't.

- Big jobs until done: built (`docs/agent.md`, "Big requests"). One
  answer takes up to 200 changes (written a batch at a time, with
  "Applying 24 of 120…"), and an answer that says
  `"remaining"` starts a run of rounds that goes on by itself until
  nothing is left ("Round 7 · 68 done · about 312 left · 14:32", Stop),
  with a compact record of what is done in each round's message, each
  round written as it comes, no round limit, safeguards (3 rounds that
  change nothing and don't lower the count, cut-off answers
  retried smaller, answers whose actions aren't valid JSON retried with
  where they broke after making what came whole before the break, a
  failed round retried once) and Continue ▸, saved
  with the chat so a run the app quit during goes on; an answer whose
  actions didn't parse is kept in `.mtg/agent/failed/` (the last 10).
  Fredrik to try
  with a real model on a big set (the stub's "make 380 test cards" too).
  Left: a cut-off answer still makes none of its actions (the whole ones
  before the cut could be made as invalid JSON's are, `answer_json::salvage`);
  the kept answers are only files (no way to open them from the chat);
  the card designs earlier answers left
  on `lore/design/*.md` pages aren't turned into cards (ask the agent, a
  page at a time).

## Later

- **On hold — artwork extraction.** For cards with only a finished `card_image`,
  start with standard frame proportions, refine the illustration bounds and
  allow manual cropping. Save as a normal art version, never changing the
  original or replacing existing art. Include bulk extraction and reporting;
  handle unusual frames separately.

- Shared formats ([Sharing a format](docs/play-mode.md#sharing-a-format)):
  tested through local repositories; try creating, inviting and opening one
  on GitHub live. A format could say where its sets are shared, for whoever
  opens it to get them in one step: only when the owner asks for it, as it
  tells everyone in the format the addresses. A set of another code here
  than the format's (`SWE2` for its `SWE`) could be picked for it instead of
  being missing.

- Draft and game state that holds against cheating: draft and game logs
  are plain files (`drafts/` and `games/` in the set, the Play library
  for constructed), so every pack, hand and library order can be read
  by anyone who has them, players and their AI tools included. Fine
  while play is in good faith and for simulations. Before games between
  people over a network: a host that keeps the log and sends each seat
  only its own view (`card::game::View` already leaves out what a seat
  can't see, and a bot is given nothing else), with the whole log
  released when the game ends.
- The agent's lookup tools (`docs/agent.md`, "Tools";
  `docs/agent-evals.md`, "The lookup tools"): more eval cases that need a
  lookup (real-card precedent, a draft that only fits after `check_fit`),
  and a cheaper answer when the request leaves the agent searching
  (`working-on-tabs`: about 315,000 input tokens with the tools, mostly
  cached, for the same score).
- Main-thread work after changes on a big set (`docs/development.md`,
  "Watching files"): a watcher batch's search index, renumbering and an
  agent answer's placeholders are off the main thread now, and a burst that
  came during a batch is one batch. Left: each batch reloads every open
  card tab on the main thread (1–2 ms per changed tab; a renumbered
  card's reload reads the lore pages again); the one-off refreshes
  (`refresh_entries_from`: renames, new files from the menus) still build
  the search index on the main thread; archiving, restoring and Delete
  for Good run in the background now (`docs/development.md`, "The
  archive"), but moving or renaming a file or folder (`relocate`) still
  commits and reads every file for its fix-ups on the main thread, as do
  an agent reply's undo and its print files' archiving; the overview's
  and Print page's background loads drop stale results but don't
  coalesce (one load per batch). A full window draw is 10–25 ms with the
  overview tab, the file tree and a long list of an answer's changes showing (GPUI's
  layout and paint, not the views' `render`), and the agent input's
  cursor blink redraws the window every 500 ms.

- Public sample set: create a public repo under fc-io (e.g.
  fc-io/mtg-sample-set; the bot can't create repos there), publish the
  sample there with script/publish-sample and set `sample.repo` as the
  default, so anyone can download it without signing in.

- Releases (`docs/production-builds.md`, "TODO"): macOS Developer ID
  signing and notarization are on since v0.1.5-beta.12
  (`docs/production-builds.md`, "Signing": the release workflow's macOS
  job signs and notarizes the app, the `.dmg` and the `Setup.pkg` with
  the repository's secrets; `script/release-mac-local` is the fallback).
  Left: Windows code signing; Intel Macs; an apt/dnf repository and
  signed Linux packages.

- Windows gaps (`docs/production-builds.md`, "Windows"): code signing
  (SmartScreen warns until then) and an installer with a Start menu
  shortcut; an ARM64 build; nobody has used it on a real Windows PC yet,
  only CI's smoke test; the in-window menu bar (`docs/features.md`) is
  checked by CI's screenshots, not by hand on a real PC; `generate-art` with mflux is Apple
  silicon only.

- Tabs and panes follow-ups (`docs/development.md`, "Tabs and panes"):
  dropping a tab on a pane's content doesn't split it (only tab bars take
  drops); a split card tab's mirror resets the other editor's cursor and
  scroll; a `set.toml` text tab comes back as the overview;
  swapping panes (Zed's `⌘K ⇧`-arrow) and closing the inactive tabs and
  panes aren't there.

- Card type follow-ups (`docs/card-format.md`, "Layouts and faces"):
  case and prototype layouts aren't drawn (a `layout` we don't
  know draws as normal, with a lint); MSE's leveler frame holds only
  two levels; a meld card's back uses the
  transform back frame, not a meld frame of its own, and the melded card
  is a face of one of the two (not exported to Cockatrice for the
  other); a flip card's second half has no legendary crown of its own
  drawn whole (it is cut at the frame's edge); a class's level bars are
  dark, not in the frame's color; the sidebar's Face
  switcher has no key; the Print preview's back pages don't drag or show
  − / +; the agent's update_card and the stub rewrite a whole card with
  `Card::to_toml`, so a short `printed_art = [1, 2]` comes back as a
  multi-line array.
- "Suggest text for missing fields" follow-ups (`docs/agent.md`): the
  chat shows the whole request; a saga's or class's existing text isn't
  checked for missing chapters or levels; rarity is never asked for.
- "Suggest name" and the other one-field suggestions (`docs/agent.md`):
  an adventure's or split card's second half can't be picked (the Face
  switcher lists faces with art of their own); a new name doesn't rename
  the art files, so art versions matched by name stop matching (an
  explicit `art` path keeps showing).
- Agent follow-ups (`docs/agent.md`): Scryfall's results include
  Universes Beyond cards (Marvel, …) and reprints' latest set names; the
  stub's balance verdict suggests no changes; a long chat's summary is
  the user's earlier requests only, not what the agent answered; an
  answer's update is written over whatever the card holds then (no
  three-way check against typing since the request); chats aren't
  searchable; switching sets stops the answers chats wait for (they
  aren't kept per set); `⌘A` in the messages doesn't select them all; the
  stub's "wait 5" isn't stopped early by Stop (its thread sleeps on).
- Cards overview grid: built (`docs/features.md`, "Filters"):
  the shared filter bar (pinned when scrolled), a card's right-click menu
  (Open in New Tab, Duplicate, Rename…, Flag, Move to Archive… with its
  art and part overrides as one restorable entry), the scroll position
  kept across reloads, and card types counted once per type (artifact
  creatures in both; presets regenerated). Fredrik to try. Left: the
  archive confirmation is a native alert the offscreen screenshots can't
  show; the scroll position isn't kept across restarts; Battle has no
  goal of its own (it counts under Other).
- Settings follow-ups (`docs/settings.md`): the `settings.toml` tab has no History (it is
  outside the set); a rebuilt, ad-hoc-signed app may be asked once for
  Keychain access; no theme/appearance settings yet (One Dark only).
- Command palette follow-ups: commands
  with arguments (Open Recent's sets) aren't in it; Go to
  doesn't match art by the card it belongs to (the file tree's filter
  does); the recent commands are global, not per set.
- Card filter follow-ups (`docs/development.md`, "Card filters"): no
  keys for the Filters tab's choices; a filter restored at launch shows
  the overview's header first (a changed filter jumps to the cards); the
  lint list ignores the filter; print runs don't dim the cards
  the filter hides (printing must stay whole); the
  tree's index lints every card again on each change while a lints or art
  filter is on (fine for hundreds of cards, not thousands).
- Card image follow-ups: on a large set seen for the first time, a card
  not yet warmed (or past the memory budget, about 120 cards at 1×) still
  shows its outline for the 60–130 ms it takes to draw; `warm` goes in
  file order (views on screen jump ahead of it, `docs/development.md`,
  "Card images"), not the overview's order; a card being drawn by the
  warm when a view asks for it is drawn twice; the back faces
  of double-faced cards and the 2× renders (zoom past 110%) aren't
  warmed; the Go to palette doesn't prefetch its selection.
- Set design follow-ups: per-archetype common targets (not only a count),
  a lint for color-pie breaks, the keyword order beyond the common
  evergreen pairs, and "Fill skeleton gaps" in rounds past five cards.
- Goal follow-ups: the creature share and each color's common curve can't be changed from the
  overview yet (only in `set.toml`); a custom size leaves the other
  goals at the preset's (no way to resize them together); more presets (Dominaria, Innistrad,
  a Foundations-style core set) are one `SETS` line in
  `script/presets-from-scryfall.py`; the skeleton's land row splits lands
  by rarity like any color, though real sets put most at common or rare.
- Print run and booster follow-ups (`docs/print-runs.md`): the 2027
  "Booster Pack" shape (no foil commons or uncommons, foil not
  guaranteed) as a type; runs of other sets' cards (a cube across sets);
  pinning hand edits so Regenerate keeps them; renaming or deleting a run
  file doesn't rewrite the booster files that name it (they warn "Print
  run X is missing"); sizing a run shared by several booster files makes
  the others stale (it sizes for the one asking); collation's commons
  come out in the same order booster after booster when a set has few
  commons (the striped sheet repeats), and a booster's commons aren't
  balanced by color beyond what the sheets' striping gives; foil copies
  aren't a print run of their own (a foil wildcard takes any copy of its
  runs and marks it); wildcard odds are approximate and the same for both
  wildcards; the leftover and shortfall warnings count per run and slot,
  not per card; List and Preview drag one card at a time, and the
  Preview's back pages don't drag; a file's name
  can't be edited in the header; Add a card… from the strip adds to the
  first booster; the foil mark isn't printed on the card (only in the
  preview); a 2-up/4-up or poker-size option; CMYK or an ICC profile for
  print shops; split files repeat the images they share; an earlier
  split's files with other ranges stay in `export/print/`; Print… with
  progress isn't covered by the offscreen screenshots (its confirmation
  is a native dialog).
- Art matching follow-ups: names whose key is empty (all non-ASCII) or
  that share a key match nothing better than a lint; the Cockatrice database points at the main image only
  (other printed versions are exported beside it as `<card>-<n>.png`);
  new `printed_art`/`art` lines go after the last field, not beside each
  other.
- Art follow-ups: try the OpenAI and fal.ai backends with real keys (the
  Codex and placeholder backends have been run for real; `docs/art.md`);
  Codex sends about 50k input tokens per image, which a leaner tool set
  might cut; show a version's prompt
  and backend (a manifest in `.mtg/`).
- Art batch follow-ups (`docs/art.md`): its parallelism defaults to
  the "images at once" setting and can be changed in the confirmation; the
  agent's prompt step opens a tab for each card it updates (as any agent
  update does); the estimate is a fixed time per backend until the batch
  has measured its pace (3 images, 5 minutes), and the backends' times
  (Codex's 30 s; its images take 50 to 60 s) are guesses;
  the placeholder backend's images still count as no art; the batch isn't
  resumed after quitting (what it drew is kept).
- History follow-ups: generated PNGs make `.mtg/history.git` grow (a
  `git gc` now and then, or leave `card art/` out); undoing an agent reply
  leaves the placeholder art of the cards it created and the art versions
  it generated; "Restore just this field" for card TOMLs; the History
  view's diff isn't syntax-highlighted; the set history's file chips
  open text files only (not an image as it was).
- Archive follow-ups: one item at a time (no multi-select); the archive
  isn't size-capped or aged out; renaming a card file doesn't update
  archived entries' fix-ups; a restored card that was renamed `name-2`
  isn't put back into the print runs and booster files it was in.
- Card template follow-ups (`docs/templates.md`): the agent chat's mana
  symbols come from the default template, not the set's
  (`card_render::symbol_svg`); a set's copied template doesn't pick up a newer
  default (a "reset these files" command, or a template version check);
  white/silver-border frame art and a borderless frame of its own (today
  borderless cards show `frame.png` to the edge); the planeswalker row
  shading and the flavor rule are still drawn in code; the default
  template is 27 MB (an opaque, textured `frame.png` per color), which could
  shrink if the parts under the art and text box were left flat; a
  template picker (several templates per set, per-card `template =`).
- Printed M15 follow-ups (`docs/templates.md`, "Leveler bands and
  badges"): the leveler layout follows the printed cards, the regular
  one (`m15.toml`) doesn't yet: its text box reaches 8 px higher and
  6 px lower than print's (inside edge x 55–689, y 654–955), its
  parchment shades lighter to darker where print's is flat (which also
  leaves a leveler's middle band 0.01–0.02 darker than printed), and its
  rules lines are 1.08 of the size apart where print's are about 0.9. The
  P/T and badge digits (Spectral Bold) are as tall as printed but about
  20% narrower than the printed font's.
- Per-card part override follow-ups (`docs/templates.md`, "Per-card
  overrides"): layer overrides replace the whole composite, so they
  aren't split or tinted on gold, hybrid and land cards; renamed layers
  in a set's `template.toml` can't be overridden (the keywords are a
  fixed list); no override for the art placeholder, the flavor rule or
  text styles; "+ Override part…" copies a layer as a large PNG (about
  1 MB) even when the card shows the plain frame file.
- Agent thread persistence across launches (switching sets keeps each
  set's thread, but only in memory).
- Set switching follow-ups: File ▸ Open Recent always opens in the same
  window (menus can't see ⌘; the switcher's `⌘↵` opens a new one); a
  second window's file tree and docks start as the first's defaults, not
  remembered; no "Clear Recent" (× per row in the switcher).
- GitHub follow-ups (`docs/github.md`): Open from GitHub lists the
  first 100 repositories only; no organization picker when creating a
  repository (it goes under the account; Link takes an organization's);
  syncing on quit waits 5 s at most and doesn't merge conflicts; the AI
  merge is offered for TOML files only (other text keeps mine or
  theirs); the Resolve page's text view shows the first 14 lines of each
  side; renames on one side and edits on the other show as a delete and
  an add; a set shared with a branch other than `main` is refused; no
  "Unshare" (remove `.git` by hand); Keep Both doesn't add the new
  version to the card's `printed_art`. While a conflict waits: the
  Resolve page's "yours" follows edits to the file on the next sync, not
  at once; when their newer change to a held file comes in, the file
  shows theirs for a moment before yours is put back; a held file isn't
  marked in the file tree.
- An agent diff preview before changes are written.
- Replace the real sample cards with original ones before distributing.
- UX rough edges:
  - the card fills only half the pane at 100%;
  - small `{T}`/`{C}` symbols on Sol Ring.

## Not doing (for now)

- Games between people over a network: Play Mode plays at one computer
  (yourself, hot-seat, a bot); use Cockatrice for online games
  ([docs/draftmancer-plan.md](docs/draftmancer-plan.md)). A rules engine
  that enforces plays: the table records what the players do, and a
  judge comments.
- Real-time co-editing (live cursors, typing together): syncing through
  GitHub every few minutes, with field-level merges, covers working
  together.
- Linux support beyond CI: the AppImage, `.deb`, `.rpm` and `.tar.gz`
  (x86_64 and aarch64) are built, installed and smoke-tested on several
  distros in CI (`docs/install-linux.md`), but nobody runs it on a real
  desktop yet. Flatpak, Snap and AUR are out for now (Flatpak's sandbox is
  in the way of running the user's `codex`, `claude` and `git`).
- Using WotC frame assets or Scryfall images on custom cards: we draw our
  own frames so sets stay shareable without copyright trouble.
