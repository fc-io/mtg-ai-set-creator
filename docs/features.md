# Features

A tour of the app by area, with screenshots. Each section links to the
doc with the details; every key is in [shortcuts.md](shortcuts.md) and
every subcommand in [cli.md](cli.md).

![A card open in Preview, with the file tree, the card's commands and art versions, and the agent panel](screenshots/main.jpg)

## Getting started

- With no tab open, the center shows **Get started**: a card to
  **Connect an AI** (the agent designs and edits cards, writes lore and
  draws art, through the Codex or Claude CLI you already pay for, or API
  keys) and one to **Connect GitHub** (back up, share and open sets),
  above the shortcut hints. A card shows its status once done ("AI: Codex
  CLI · signed in ✓", "GitHub: signed in as …"); when both are done the
  welcome shrinks to one line with a **Set up…** link. It shows on the
  first launch and whenever no AI is connected.
- Each card opens a page in a tab, also Help ▸ **Set Up AI…** / **Set Up
  GitHub…** and the palette. **Connect an AI** explains what an AI
  harness is and lists the Codex CLI, the Claude Code CLI, API keys for
  art and mflux, each with what was found, its steps, **Copy install
  command** and **Use this** (writes the backend into the settings), plus
  **Check Again** and **Open Terminal**; nothing is installed for you.
  **Connect GitHub** has the steps: sign in, share this set, open a set
  from GitHub, each with its status and the button for it
  ([settings.md](settings.md#connecting-an-ai), [github.md](github.md#sign-in)).
- While the agent is the built-in stub, the agent panel says so in one
  line above the composer ("✦ AI off · simple commands only", **Set up AI
  →**), the stub's replies end with the same link, and the status bar
  shows **✦ AI off** ([agent.md](agent.md#backends)).

### Without AI

Everything that isn't the AI works with no AI connected: cards, lore,
keywords, art styles and art versions (copy, pick, print), lints with
their one-click **Fix all**, the overviews, Issues, Set News, `⌘P` and the
palette, History and the archive, print runs, PDFs and every export,
GitHub sync and conflict picking by hand, placeholder art for new cards,
and updates.

What needs an AI stays where it is, dimmed and marked **✦**; its tooltip
says "Needs an AI — Set Up AI…" and a click opens Set Up AI. Menus gray
it out, and the palette lists it with "(needs AI)" (`ai_gate.rs`):

- **Text AI** (the Codex or Claude CLI): the agent chat beyond the
  built-in helper's simple commands; Card ▸ Suggest; the sidebar's Agent
  and Lore actions (Fix lint issues, Write flavor text, Suggest art
  prompt, Balance check, Make a variant); Issues' **✦ Fix all of this
  kind** and **✦ Review flagged**; the set page's **✦ Fill skeleton
  gaps**; Draft Lore from the Cards, the lore page's agent actions, Write
  an Art Style from the Lore; **✦ Let AI Merge** on Resolve Changes.
- **Image generation**: without an image provider, the dimmed actions
  point to Settings ▸ AI. This includes Generate art, Generate with
  Reference Image, Generate symbol (unless it has its own connected provider),
  Draw All Art in a Style, batch retries, Art prompt + art, and Generate
  Art for Cards Without Art (cards with an `art_prompt`, or drawn from
  the card, need no text AI; "Ask the agent to write them first" does). `generate-art` on the command line
  exits 1 with one line saying so (`MTG_ART=placeholder` draws
  placeholders).

## Workspace

- A Zed-style window: the set's file tree on the left, one tab per card,
  the agent panel on the right, a status bar. The tabs open last time open
  again. The title bar shows the set's name (the set switcher) and code;
  drag it to move the window, double-click it to zoom as the macOS setting
  says (Desktop & Dock ▸ "Double-click a window's title bar to").
- The menu bar, Mac-style: the app menu (About, with the version;
  Settings…), File (new and open sets, cards, tabs), Edit,
  View, Card (the active card's commands), Set, Print (print runs,
  boosters, printing, exports), GitHub (sign in and out, share, sync),
  Play Mode (Limited, Constructed), Window and Help. Help ▸ Keyboard Shortcuts
  opens a window with every shortcut in five sections (Common, Set Creation,
  Constructed, Limited, Gameplay) and a search ([shortcuts.md](shortcuts.md)
  has the same). Every command is also
  in the command palette (`⌘⇧P`).
- On Windows and Linux, which have no menu bar of their own, the window
  draws the same menus in its title bar, left of the set switcher, as Zed
  does: File, Edit, View, Card, Set, Print, GitHub, Play Mode, Window and
  Help, with
  About last in Help and Settings… and Exit last in File (no app menu),
  each item's keys as Ctrl+…, and grayed-out items as on macOS. Click a
  title (then hover the others) or press Alt, or Alt and a title's
  underlined letter (Alt+G is GitHub, Alt+M Play Mode); Escape or a click elsewhere closes it. In a
  narrow window the titles fold into one ☰ button. Empty title bar still
  moves the window.
- The menus follow what's open: the Card menu shows only while a card
  tab is active, and its items that don't fit the card are grayed out
  (Show Back Side on a single-faced card, Suggest ▸ Power/Toughness on a
  non-creature), as in the card's sidebar. GitHub shows Sign In… or
  Sign Out (*you*), Share on GitHub… (Turn On Syncing… in a GitHub copy) or Open on GitHub, and Sync Now,
  Force Sync… (enabled while a conflict waits), Update README, Invite People… and Resolve Changes… only when they apply
  (Show Set Folder in Finder and Copy Set Folder Path always), and Reset
  Sample Set… only for a sample copy. Printing is File ▸ Print… (`⌥⇧⌘P`), as
  on macOS. The palette
  leaves out the same commands ([development.md](development.md#the-command-palette)).
- The file tree's Search box (🔍) searches every file (art, cards, template, by
  file name; cards also by name, type line and rules text, every face's
  and every translation's; art also by its card's names, in either
  language; a keyword, card type, art style, print run or `set.toml` also
  by its `name` and its translated one, a Markdown file by its title;
  `art:`, `card:` and `template:` narrow it, `flag:` to the cards
  flagged for review, matched by the comments of their review thread too); its words narrow
  Cards' cards too. **Card filters** next to **Set Creator** opens the compact
  bar above the files. The funnel in Search opens the Filters tab
  (below). The tree has new, duplicate,
  rename and delete for cards; delete (to the archive) for every other file
  but `set.toml`, rename for art, part and art style files (a style's
  cards follow its new id), and duplicate for art style files and lore
  pages (a lore page's right-click menu matches a card's:
  [lore.md](lore.md#new-lore-page)); every real file and folder's right-click
  menu ends with Copy Path and Copy Relative Path (`card/serra_angel.toml`)
  ([development.md](development.md#the-file-tree)). `set.toml`'s row
  opens the file, on its Preview ([below](#settoml)). Under it are rows
  that are no files, by name: **Cards overview**, **Creature overview**,
  **Issues** (with its count of errors, else warnings), **Mana cost
  overview**, **Set News** ([below](#set-news-n)) and **Set overview**
  (the set page), each opening its tab; searching finds
  them by name ("set" finds `set.toml` and Set overview, "overview" the
  overviews); their menus only open them, and nothing of them is written, synced
  or archived ([development.md](development.md#the-set-page-cards-and-issues)). Every folder can have
  subfolders (`card/red/`, `card art/red/`, `print runs/events/`), read as
  if their files were in the folder; New Folder… (right-click a folder,
  or the "+" menu on `card/`, `lore/` and every folder in it, `keywords/` and `art styles/`,
  whose New Art Style… opens Create New Art Style as the Set menu does), Rename… and Move to Archive on
  folders, and drag and drop of files and folders between the folders of
  the same content folder (the target highlights, a closed folder opens
  after a moment, `Esc` cancels; a card can't go into `card art/`). Print
  runs, booster files, art paths, lore links and art styles follow what
  moved; each move is a history commit
  ([card-format.md](card-format.md#subfolders)). It works from the
  keyboard too, as Zed's project panel: `⌃0` or a click, then `↑`/`↓`
  (each file opening in a preview tab, the keys staying in the tree),
  `→`/`←`, `Space` to open, `↵` or `F2` to rename, `⌘⌫` to archive and `Esc`
  ([shortcuts.md](shortcuts.md#file-tree)). Renaming (`↵`, `F2` or
  Rename…) turns the row into a field in place with the name selected
  (not its extension): `↵` or a click elsewhere renames, `Esc` cancels,
  and a name that's taken or empty says why under the field. All folders
  start collapsed. Each set remembers which you open. The tree follows the tab
  shown, as VS Code's Auto Reveal: the card, `set.toml` (the set page),
  Cards overview or Issues is highlighted and selected, the folders it's
  in open and the tree scrolls to it
  ([development.md](development.md#the-file-tree)).
- Cards live in `card/`, their art in `card art/`. Sets made with the older
  `cards/` and `art/` keep working as they are; **Set: Rename Folders to
  card/ and card art/** (command palette) moves one over
  ([card-format.md](card-format.md#older-folder-names)).
- The command palette (`⌘⇧P`, as Zed's): every command of the app,
  fuzzy-searched, with its shortcut, only those that apply to the active
  tab (card commands and the agent's card prompts on a card); the ones
  run lately come first. Go to File… (`⌘P`, as Zed's and VS Code's; `⌘T`
  too) finds any file of the set, whatever the tree's filter or the card
  filter hides: by its name or path (`lore/creature types/dragons.md`), a
  card by any face's name in English or a translation (Jätten i
  Hesterslid and Giant of Hesterslid both find it), type or rules text, a
  Markdown file by its `# ` title (a lore page by its `Also known as:`
  names too), a keyword, art style, print run or `set.toml` by its
  `name`. Case and accents don't count (`jatten` finds Jätten). The query
  must be in a name, the path or a card's text as typed, or pick out word
  starts (`gohe` or `giant hest` finds Giant of Hesterslid, `lcd`
  `lore/creature types/dragons.md`); letters scattered through a name
  count only when nothing else matches. A name that is the query beats
  one that starts with it, then one with a word that starts with it
  (`storm`: Eye of the Storm), then one with it anywhere (Brainstorm),
  then initials across words, then the path, then rules text; a card's
  art comes right below it. Each row
  has the name in the set's language with the other one beside it, the
  path, a card's mana cost and a tag (Card, Lore, Creature type, Keyword,
  Art style, Print run…); the files opened lately come first. `↵` opens the file as
  a click in the tree does (the filter stays), `⌘↵` in a split. Printing
  moved to `⌥⇧⌘P` (File ▸ Print…)
  ([development.md](development.md#the-command-palette)).
- Tabs save themselves (500 ms after the last edit, and on tab switch,
  close and quit). There is no save command
  ([development.md](development.md#saving)).
- One zoom for every tab (`⌘+`, `⌘−`, `⌘0`; the status bar's − 100% +;
  50–300%): text, spacing, thumbnails, card images, the TOML editors and
  History's diffs all scale, in every tab and window, while the docks
  stay as they are; it is kept in `settings.toml`
  ([shortcuts.md](shortcuts.md#zoom), [development.md](development.md#zoom)).
- Tabs as Chrome's: a fixed width (narrower to fit, then the bar
  scrolls), and after closing one with the mouse the next one's × comes
  under it; a middle click closes a tab. A tab's right-click menu has
  Zed's Close, Close Others, Left, Right and All, Make Tab
  Read-Only (a lock; its TOML takes no edits) and Pin Tab (pinned tabs go
  first, compact, and stay open through the closes). ⌘⇧T (Ctrl+Shift+T
  on Windows and Linux; File ▸ Reopen Closed Tab) opens the tab closed
  last again, as Zed's does: in its pane at its place, with its view, and
  each press the one before, back through the last 20 closed in the
  window (a Close Others or Close All comes back tab by tab). A file
  archived or deleted since is skipped, and one open again is just
  shown; the tree's preview tab, replaced as the arrows move, isn't
  remembered. Split panes, as
  Zed's: ⌘K and an arrow (or the tab bar's split button, View ▸ Editor
  Layout) opens the tab again beside it; each pane has its tab bar, the
  dividers drag, ⌘K ⌘-arrow moves between panes, and tabs drag from pane
  to pane. The docks' and the card sidebar's borders drag too. Each set
  keeps its panes, pins and widths
  ([development.md](development.md#tabs-and-panes)).
- Sets: click the set's name in the title bar or press `⌃R` (`⌥⌘O`) for a
  picker of recent sets (fuzzy search; name, code, card count, path) plus
  Open Folder… and New Set…; `↵` switches in this window, `⌘↵` opens the
  set in a new window. File ▸ Open Recent lists them too. Each set comes
  back with the tabs and agent chat it had
  ([development.md](development.md#switching-sets)). A set open in another
  app asks first: Switch to It, Open Anyway or Cancel ([development.md](development.md#a-set-open-in-two-apps)).
- New sets go in the sets folder, `~/Documents/MTG Sets`, with no folder to
  pick: **File ▸ New Set…** (`⌘⇧N`) and **New Set from Sample…** ask for
  the name and make `MTG Sets/<name>` (`<name> 2`, `3`… if it's taken),
  shown in the dialog as "Saved in …". **File ▸ Duplicate Set…** copies
  the open set there under a new name ("<name> copy") and code: cards,
  art, template, lore, keywords, print runs, boosters, goals and art
  styles, but not its `.git`, `.mtg/` (history, session, caches,
  archive), `export/` or `reviews/` (the threads are the original's
  conversation; cards keep their flags). The copy starts a history of its
  own and opens in this window; the original is left as it is. It can
  also be shared as a new private GitHub repository, inviting people
  (prefilled with who has the original's)
  ([github.md](github.md#duplicating-a-set)). New Card (`⌘N`) is in the
  Set menu.
- Without Git, or with one too old to share, a notice below the panes says
  what waits for it and how to get it on your computer; the history starts
  by itself once it is there ([github.md](github.md#install-git)).
- Every set keeps its own history (a git repository in `<set>/.mtg/`):
  a commit a few seconds after each burst of edits, undo of an agent
  reply, and a History view on every text tab (cards, `set.toml`, the
  print run, template TOML, Markdown): its versions, who made them ("You",
  "@anna-b", "You via Agent (Codex gpt-5.2-codex · high)"; an agent change's
  tooltip says who asked, the AI and the request:
  [agent.md](agent.md#who-asked-and-which-ai)), a
  colored line diff against the text now and "Restore this version".
  The tab says how many versions the file has ("History 12"), with "•"
  while it has changes not yet recorded and, in its tooltip, how many
  versions came since the tab opened.
  The agent reads these versions too: ask it to "bring back the previous
  flavor" and it proposes the old text
  ([agent.md](agent.md#earlier-versions)).
  The diff is selectable text: drag across lines, double-click a word,
  triple-click a line, `⌘A` in the diff for all of it, `⌘C` or
  right-click Copy. It copies the text without the line numbers and
  `+`/`−` signs; the right-click menu also has Copy All and Copy as
  Diff (the selected lines with their signs). The set History's commit
  messages, the Archive's entries, the Resolve changes page's values and
  a card's lints are selectable the same way.
  Set ▸ History… (`⌘Y`) lists the whole set's commits and their files
  ([development.md](development.md#history)).
- Deleting never loses anything: every delete in the app (cards, art,
  part overrides, template files, exports) moves the file to the set's
  archive (`<set>/.mtg/archive/`), with the card changes it caused.
  A card goes with its art versions and part overrides, as one entry.
  Set ▸ Archive… or the tree's "🗄 Archive" lists it with thumbnails;
  Restore puts a file back (as `name-2` if its name was taken since) and
  undoes the card changes; Delete for Good and Empty Archive… go to the
  macOS Trash ([development.md](development.md#the-archive)).

## Cards, preview and rendering

- Every card is drawn as one finished image of a printed M15-style card by
  `crates/card_render`: our own marble frames per color, gold and
  hybrid frames of up to five colors blended left to right, top to
  bottom, round the card or overlaid, colored artifact frames (picked by
  `color`: `blue, red`, `blue, red, multicolor`, `green, white, blue,
  vertical`, `artifact, blue`; [templates.md](templates.md#colors-lands-and-artifacts)),
  lands in the land frame with plates and text box in their color, nyx,
  snow and devoid frames ([templates.md](templates.md#frame-effects)), mana symbols, the set
  symbol in the rarity's colors ([Set symbol overview](templates.md#set-symbol)
  fetches Magic icons, imports MSE designs, lets you pick a model for generating alternatives,
  previews all five rarities and lets you resize, position and compare
  the symbol with the original on a live type line),
  italics in rules text (`<i>Landfall</i>`), the set's
  keywords' reminder text, the legendary crown, P/T box, the holo stamp
  on rares, the collector line as printed (with the set's `copyright`),
  the short and tall planeswalker frames, picked by how much text fits
  ([templates.md](templates.md#short-and-tall-planeswalker-frames)),
  [planeswalker frames on custom cards](card-types.md#rune), [custom types and counters you can edit by hand or in chat](card-types.md#custom-card-types), black/white/silver/borderless
  borders. [Title mana costs](templates.md#mana-symbols) use larger
  numbers and color emblems than symbols in rules text. Colors, shapes,
  fonts and line breaks are measured against
  printed cards ([templates.md](templates.md#the-defaults-colors)). Fonts are bundled, so a card renders the same on every
  machine ([card-rendering.md](card-rendering.md)).
- More card types, each on a layout of its own: tokens, sagas (chapter
  badges, art on the right), adventures (the adventure on a book page),
  transform and modal double-faced cards (two sides; an MDFC names its
  other side's card type in a banner; backs have plates in the frame's darker color, as printed), split cards (two halves
  one above the other, as printed; aftermath halves turned, fuse cards' fuse bar),
  flip cards (the second half upside down; Flip turns the card), meld
  cards (each back half of the melded card), classes (level bars),
  level up cards (bands with LEVEL badges and a P/T box each, as printed
  M15 levelers, from Oracle text) and battles (horizontal and full-art, with a spiked defense shield, as printed). A card's other faces are
  `[[faces]]` tables, each with its own art by name; the sidebar's
  **Face** switcher (following Flip) puts its art versions, Generate art,
  print toggles and card parts on a back face; lints, counts,
  printing, print runs, the agent and Cockatrice handle every face
  ([card-format.md](card-format.md#layouts-and-faces)).
- A double-faced card (transform, modal double-faced, battle, meld) shows
  its front and back side by side when both fit at a readable size (each
  at least three quarters of one side alone), or one above the other in
  a tall, narrow pane, each under a label ("Front · Delver of Secrets",
  "Back · Insectile Aberration"; a meld back is "Back · top half of
  Brisela…"); a battle's front lies on its side to read. Clicking a side
  makes it the sidebar's face (highlighted). **⇋ Both** in the toolbar
  or `⌘⇧F` goes round both sides, the front alone and the back alone;
  where both don't fit, one side shows and **⇋ Flip** turns to the other.
  Rotation and zoom apply to both. Split, adventure and flip cards are
  one image. Cards marks double-faced cards with "⇋".
- Cards with a finished [`card_image`](card-rendering.md)
  open on **Original**. Choose **Preview** beside it to see the editable
  card drawn with the set's template and illustration. Both views zoom.
  The editor remembers the choice between imported cards in this project.
  Edits show Preview; typing in TOML keeps the cursor there.
- A card tab shows that image (Preview: 360 pt wide at 100%, smaller in a
  narrow pane, where the sidebar hides itself) or the card's TOML
  (`⌘E`), with [autocomplete](writing-toml.md#editing-in-the-app) for
  [fields and values](card-format.md). The preview updates as you type;
  invalid TOML shows an error and keeps the last good card on screen.
- A Commands sidebar (`⌘⇧K`): the card's lints (modern templating, type
  line, P/T, costs, keywords; [set-format.md](set-format.md#lints)) with
  one-click fixes that change only the field they fix. For a text issue
  without a local fix, **✦ Fix with AI** asks the agent about that finding on
  this card only. Missing fields have **✦ Suggest** instead. AI buttons
  are dimmed when text AI is unavailable; local fixes still work.
  [Keyword reminders](set-format.md#built-in-keyword-reminders) use an
  offline English and Swedish catalog, configurable by rarity and keyword.
  Rotate the preview
  clockwise or counterclockwise (`⌥⌘→` / `⌥⌘←`) and show the back or
  front side (`⌘⇧F`); **Suggest
  text for missing fields**, which asks the agent in one request for every
  blank field the card's layout and types call for, face by face
  ([agent.md](agent.md#suggest-text-for-missing-fields)); **Suggest
  name**, type line, rules text, flavor text, rarity, mana cost and
  power/toughness (loyalty, defense or a custom counter), each a fresh value for one field
  made from the card's other fields, never from the field's current value
  ([agent.md](agent.md#suggest-a-fresh-value-for-one-field)); and agent quick
  actions (fix lint issues, write flavor text, suggest an art prompt,
  balance check, make a variant)
  ([development.md](development.md#the-card-sidebar)). The LINTS header
  says when they were checked ("checked just now"; they run on every
  change) or that they are out of date while the TOML doesn't parse
  (they are then the last good text's: "out of date — fix the TOML error
  to re-check"); Issues does too, naming the cards
  whose TOML doesn't parse (their last cards and lints stay, marked).
- **Move to Archive** at the bottom of the Commands sidebar archives the
  open card. Restore it from **Set ▸ Archive…**.
- Rendered images are cached in memory and on disk, so a set opens with
  its cards at once ([development.md](development.md#card-images)).

![The same card as TOML](screenshots/toml.jpg)

![Jace at 150%](screenshots/planeswalker.jpg)

## Card templates

- Every part of a card is a file in the set's `template/` folder: frame
  PNGs per color, borders, masks, mana symbol SVGs, rarity gems, loyalty
  badges, fonts, text styles and layouts. Replace one, for example
  `template/frames/r/frame.png` or `template/symbols/r.svg`, and every
  card that uses it redraws live. Missing files come from the built-in
  default. New sets (`⌘⇧N`, `mtg-ai-set-creator init <dir>`) get the full
  default to edit ([templates.md](templates.md)).
- One card can have its own version of a part: an image in
  `template/cards/` named after the part and the card, matched by name as
  art is (`landsymbol-Island.png`, `textbox – Island.png`,
  `frame_Serra Angel-2.png`, `mana-u-Island.svg`), with versions. The
  sidebar's "Card parts" lists them, picks the version shown, and
  "+ Override part…" copies a part to edit; a version's × deletes it
  ([templates.md](templates.md#per-card-overrides)).
- A layout overlay (`⌥⌘⇧L`) outlines every box of the layout and
  onion-skins a reference scan over the card, for tuning the layout
  ([development.md](development.md#the-layout-overlay)).

![The layout overlay](screenshots/overlay.jpg)

## Art versions

- Art matches cards by name: `card art/serra_angel.png`, `card art/Serra Angel –
  2.png`, `card art/SERRA ANGEL—3.jpg`, … are versions 1, 2 and 3 of Serra
  Angel's art (any dash before the number; only ASCII letters and spaces
  of the names count). The sidebar shows them as thumbnails; a click
  picks the one shown, a "print" box per version picks the ones printed
  (a card's copies cycle through them). Under **Generate New Art**, choose the
  [style, provider and model](art.md#in-the-app) for new art.
  **Card ▸ Add Art Version** copies the current image
  ([card-format.md](card-format.md#art-versions)).
- Right-click a version to open its image in a tab, show the file in
  Finder (Explorer, File Manager) or move it to the archive
  ([art.md](art.md#a-versions-right-click-menu)).
- Delete a version with its tile's × (after "Delete v3? Move to
  Archive") or from the file tree: the file goes to the archive, and
  cards that showed or printed it move to the next version and drop its
  number (restoring it from the archive undoes that), committed to the
  set's history
  ([card-format.md](card-format.md#deleting-a-version)).
- **Generate art** draws a new version with an image
  model: OpenAI or fal.ai with an API key, the signed-in Codex CLI (no API
  key: ChatGPT's image generation, about 25 s an image), local mflux, or
  placeholder gradients ([art.md](art.md)). A card without an art
  prompt, in a style without composition notes, gets a framing at random
  for each image (distance, viewpoint, gaze, placement; not a side
  profile); a written art prompt is drawn as written ([art.md](art.md#framing)).
- **Generate with Reference Image** takes one thing from an image you pick: a
  person or pet, an object, the composition, the place, the colors, or a
  sketch to finish, with Codex or OpenAI; the app doesn't save the image,
  and asks for the person's permission before a real person's photo is sent
  ([art.md](art.md#generate-with-reference-image)).
  The newest image becomes the card's art as it arrives ([art.md](art.md)).
- **Keywords** ([keywords.md](keywords.md)): the set's own keywords, one
  TOML file each in `keywords/` (subfolders too): how it's written
  (`Pack {N}`), its reminder text, drawn after the keyword on every card
  that has it, with plurals, numbers in words, costs and "this creature"
  filled in (`{N:a} card{N:s}`). Set ▸ Keywords… lists them with how
  many cards use each and shows one: example cards drawn with sample
  values (`Pack 1`, `Pack 2`; a land and an Aura for "this creature"),
  its fields edited in place (saved by themselves), its parameters and
  placeholders explained with examples, and at the end the set's cards
  that use it; a keyword file opens on the same Preview. Renaming a
  keyword (its name, or its file in the tree) renames it on the cards
  too, in one history step.
  Older sets' `[[keywords]]` in `set.toml` move into files when the set
  opens. The agent reads them and writes them (`create_keyword`,
  `update_keyword`); MSE's keywords import and export as them.
- **Art styles** ([art-styles.md](art-styles.md)): one TOML file per
  style in `art styles/` (24 built in: classic painterly, watercolor,
  ukiyo-e, retro 90s, comic, anime, pixel art, stained glass, noir,
  storybook and 14 after Magic's planes, from Alpha-era to Bloomburrow),
  copied into new sets and overridable per set. `set.toml`'s
  `art_style` picks the default; the sidebar's **Style ▾** sets a card's
  or face's (to draw in another style, set it there first). Set ▸
  Create New Art Style… makes new styles only: a blank one with every
  field commented, or a copy of any style ("<Name> copy", "<Name> copy
  2"), opened on its TOML ([art-styles.md](art-styles.md#creating-a-new-style));
  a style's file opens on a Preview of the style that follows its TOML,
  listing the cards drawn in it by default (**Cards in this style (n)**,
  "set default" on those that get it from `set.toml`; reference images
  are added in the file), where it's made the set's default, duplicated
  or reset, and set as the
  art style of the filter's cards in one step (**Apply to the N cards in
  the filter**, nothing drawn); Set ▸ Art ▸ Draw All Art in
  a Style… draws a new version of every card's art in one (the current
  filter's cards by default, "All N faces instead" offered; the list is
  fixed when it starts),
  leaving the art shown unless **Use the new art right away** is on
  ([art-styles.md](art-styles.md#draw-all-art-in-a-style)), with the set page's progress on the style's
  page and Preview too (its button a spinner and Cancel, a strip under the
  style's name); the agent can write one from the lore, and edits a style
  in place when asked to change it (`update_art_style`, a built-in copied
  into the set first).
- **Art prompts**: a new prompt replaces the previous one, which stays in
  History. Ask for [alternatives](art.md#several-art-prompts) to keep a list.
  Generate art uses the first by default; pick another in the **Prompt**
  menu or use `generate-art --prompt 2`.
- **Generate Art for Cards Without Art…** (Set menu, set page,
  command palette) draws one image per matching card or face without real
  art. Adjust the filter or choose all eligible cards in the confirmation,
  which shows the count, backend, estimate and
  parallelism; cards without an `art_prompt` can get one from the agent
  first (Return generates, Escape cancels). Progress in the status bar
  and on the set page, a panel with Cancel all and Retry;
  each image becomes its card's art and one history step
  ([art.md](art.md#art-for-every-card-without-art)).

## Live file watching

- Changes from anywhere (another editor, `git checkout`, the agent,
  Finder) show up at once: the file tree, open tabs, the set page, Cards, Issues,
  art and thumbnails. A card whose file is deleted keeps its tab, marked,
  with "Restore file" ([development.md](development.md#watching-files)).

## Set page (`⌘⇧O`)

**Set overview** in the file tree (right under `set.toml`) opens the set page (Set ▸ Set Overview);
every card is on Cards, every lint and flag on Issues, and the goals'
settings on `goals.toml` (below).

- The heading's buttons: **◎ Edit Goals** (opens `goals.toml`), **✦ Fill
  skeleton gaps**, **✦ Art for cards without art** (and Edit set.toml at
  the right, which opens [`set.toml`'s tab](#settoml) on its Preview). Booster files and print runs are in the file tree, the
  Print menu and the palette; printing is File ▸ Print….
- **Progress** for the two long actions: while one runs, its button turns
  into a pulsing dot, its state and Stop (Cancel for the art), and a strip
  under the heading says how far it is. Fill skeleton gaps: "Asking the
  agent for 5 cards… (0:12)" with a sliding bar (and the characters the
  answer has streamed so far), then "5 cards created" with **Open
  agent panel →** (its chat and the answer's changes), or the error. The art:
  "Art for cards without art" (or "Drawing art in Watercolor" for a
  style batch), a filling bar, "3/12 · Counterspell…" and a tick per
  card (waiting, drawing, done, failed, canceled), the failed count with
  **Retry failed**, **Cancel all** and **Details** (the batch's panel).
  The strip reads the same state as the status bar and the agent panel,
  so it shows however the action started (menu, palette) and survives
  switching tabs; ✕ hides a finished one.
- A **summary** line each, linking on: CARDS OVERVIEW (how many; opens Cards overview),
  ISSUES ("0 errors · 137 warnings · 12 suggestions · 4 flagged"; opens
  Issues) and GOALS (what they're based on and "2 rarities, 3 colors
  under goal"; opens `goals.toml`).
- Card count, rarities, colors (multicolor, colorless and lands too),
  card types, the nonland mana curve and creatures at common against the
  goals, each marked under, on or over; the goals are read-only here, your
  own in blue. Card types count a card once per type it has (an artifact
  creature is an artifact and a creature), as the note under them and its
  ⓘ tooltip say; colors are counted apart
  ([set-format.md](set-format.md#goals)).
- A color × rarity skeleton with empty slots highlighted (a cell opens
  Cards filtered to its color, rarity and type), each color's common
  curve, the draft archetypes (signpost uncommon, commons tagged) and a
  **Keywords** panel summing up the set's own keywords: click one for the
  Keywords page on it, + New keyword. The skeleton's **Type** dropdown
  (All types, Creatures, Instants, Sorceries, Enchantments, Artifacts,
  Planeswalkers, Lands, Other types) shows only that type's cards per
  color × rarity, against the type's goal shared out over the cells
  ([set-format.md](set-format.md#goals)); the choice is kept per set in
  `.mtg/session.toml`. "✦ Fill skeleton gaps" asks the agent for cards
  for the biggest gaps, of the skeleton's type when one is picked ("✦
  Fill skeleton gaps: Creatures").
- The panels flow in columns that fill the pane: one to four of the
  number panels by the pane's width at the zoom, shared out so the
  columns end level; the skeleton, common curve and archetypes side by
  side when there's room. A table too wide for its panel scrolls inside
  it ([development.md](development.md#the-set-page-cards-and-issues)).

## Goals (`goals.toml`)

- The set's goals are a file of their own in the set's folder,
  `goals.toml` ([set-format.md](set-format.md#goals)): Set ▸ Edit Goals
  or the set page's Edit Goals opens it (made from a template when the
  set has none; new sets get one), on its **Preview**, the goal settings,
  or its TOML (`⌘E`) and History as any file. Older sets' `[targets]` in
  `set.toml` move there when the set opens, as one history step.
- The Preview is Settings-like, a section per goal group with a line of
  instructions. "Goals based on" uses another set's card counts as
  targets for yours (your cards, name and frames are unaffected): Default,
  or the real numbers of Invasion, Mirrodin, Ravnica, Time Spiral,
  Zendikar, Rise of the Eldrazi or Bloomburrow, always at full size. Then
  the size ("Default · 261 cards"), rarities, colors, card types, the
  mana curve, creatures at common (%) and each color's common curve,
  every goal a number field (type it, or − / +, ⇧ by 10; Enter or leaving
  the field writes it, Esc puts it back). Your own goals show in blue
  with a ↺ that puts the base back; Reset All to Base takes them all out.
  Each change goes into the file's text, keeping the rest of it
  (comments too), and saves itself; while the TOML doesn't parse, the
  Preview says so and keeps the last goals that did
  ([set-format.md](set-format.md#goals-based-on-another-set)).

## `set.toml`

`set.toml`'s row in the file tree (or Edit set.toml on the set page)
opens the file in a tab with Preview, TOML and History, on its Preview
(`⌘E` switches to the TOML and back). The Preview shows only what the
file holds and a person edits, each edited in place: the set's
**name**, **code** and **description**; the **default art style** (a
picker over the set's styles, or the built-in default); the **set
symbol** (drawn in each rarity, with a link that opens its SVG to
change it, and a field for `set.toml`'s own `symbol` if it has one);
the set's **language** (English, Svenska: what the cards are drawn and
shown in, [languages.md](languages.md)), the collector line's
**copyright**; and the draft
**archetypes** (pair, name and description; add and remove). Nothing
computed: the goals are on `goals.toml`'s Preview, the numbers and
skeleton on the set page. Edits save themselves half a second after
the last keystroke, into the file with only their lines changed
(comments and order stay); the Preview follows the file as it changes
outside. Settings it doesn't show (an older set's `[targets]`, anything
unknown) stay as they are, counted in a note ("2 more settings in the
TOML") that links to the TOML view. While the TOML doesn't parse, the
error shows above the last values that did.
([set-format.md](set-format.md))

## Languages

A set can be in Swedish: `language = "sv"` (set.toml's Preview,
Language). Cards keep their English fields, which decide everything about
them, and a `[lang.sv]` table each with their Swedish name, type line,
rules and flavor text; every card image is drawn in Swedish, type lines
translated word by word and keyword reminders in Swedish where the card
leaves them out. Card tabs, Issues, the overviews and the pickers name
the cards in Swedish too (file names stay; View ▸ Show Card Names in
English switches back), and a card tab's **SV**/**EN** button shows the
preview in English. `translation-missing` lints untranslated cards,
search finds Swedish names, and the agent translates with `set_fields`
(`lang.sv.name`), matching how the set's translated cards already word
things. The words are in a dictionary a set can change
(`locales/sv.toml`), which the agent fills in from the set's wording
rules with `update_dictionary`. ([languages.md](languages.md))
Issues flags obsolete translations at their source, including a shared
keyword reminder, and offers an optional read-only agent review.
See [Terminology in Issues](languages.md#terminology-in-issues).

## Cards overview (`⌘⇧C`)

- **Cards overview** in the file tree (first under `set.toml`), View ▸ Cards Overview or the set
  page's summary: every card in collector-number order, badged with its
  lints, its flag and "⇋" for a back face. The app keeps the numbers in
  order by itself as cards come, go and change: by color, then name,
  basic lands last, tokens `T1`, `T2`, …
  ([set-format.md](set-format.md#collector-numbers)). The heading has
  **Flagged (n)** and **✦ Review flagged** ([below](#flags-for-review)).
- The heading and the [compact filter bar](#filters) scroll away with
  the cards, as one page (so do the other overviews'). The bar's count
  includes the file tree's search terms.
- **Right-click a card**: Open, Open in New Tab (a new tab in the
  background, as a browser's: Cards stays in front, with the keys
  and its scroll, and several open in the order you picked them; in the
  active pane even when another pane shows the card, in a split beside it
  when the active pane already does;
  [development.md](development.md#tabs-and-panes)), Duplicate, Rename… (in the file tree),
  Export as PNG, Flag for Review… (or Clear Flag) and
  Move to Archive…, which asks first, listing what goes: the card with its
  art versions and part overrides, as one archive entry that Restore
  brings back together (art another card uses stays).
- The card filter and the search narrow the cards shown; the set page's
  numbers always count the whole set. The grid draws only the rows in
  view, so sets of hundreds of cards stay quick
  ([development.md](development.md#card-filters)). It keeps its scroll
  position while cards change (edits in other tabs, art, renumbering)
  until the tab is closed.

## Creature and Mana cost overviews (`⌥⌘C`, `⌥⌘M`)

- **Creature overview** and **Mana cost overview** in the file tree
  (after Cards overview) or View ▸ Creature Overview and
  View ▸ Mana Cost Overview. Each puts the set's cards beside the real
  cards of the set its goals are based on, for example "Compared with
  Zendikar (ZEN), 229 cards". The goal's counts are its real ones, not
  scaled to the goals' size: the aim is a set that looks like Zendikar,
  and real counts are easier to reason about. Shares (percentages) are
  each side's own, the size-free view. With the default goals you're
  compared with a typical set: the seven real sets' cards, averaged
  ([set-format.md](set-format.md#goals-based-on-another-set)). A set
  without goals says so and offers Edit Goals.
- **The filter row** is Cards overview's, on the same shared filter, so
  W, U, B, R, G or a rarity there filters every page. Color, rarity, main
  type and mana value filter both sides, color by the row's Including /
  Exactly mode on both (Exactly W U: only white-blue cards, yours and the
  goal's, by the face's or the card's cost as the Costs setting says). Lints, art, flags, the search and
  other type words ("token") filter only your cards, and the page says
  so. Basic lands are left out, as the goals leave them out.
- **Creature overview**: how many creatures, their share of the cards
  shown, average power/toughness and P+T. Below that: bars of power and
  of toughness (0 to 6, 7+, and `*` for a variable stat), the P/T grid
  (power down, toughness across, your count over the goal's), a P/T bar
  chart, and a table
  by mana value with each one's creatures, average power, toughness and
  P+T, plus bars of P+T at each mana value (the "vanilla test").
- **The P/T chart** has a bar pair per P/T combination ("2/2", "3/1"),
  with any power or toughness of 6 or more folded into 6+ (7/7 and 6/8
  are both 6+/6+). It has bars only for the combinations among the goal
  set's creatures (after the filter), none filled in between, sorted by
  power, then toughness, with `*` ones last. The exception: a combination
  only your cards have still gets a bar, with a goal of 0, so your
  creatures don't vanish; it shows as over. The bars wrap onto more lines
  when there are many.
- **Mana cost overview**: at the top, a summary of the type the filter
  picks, as the Creature overview's CREATURES panel: with Type: Instant
  it's **INSTANTS**, with your instants against the goal's under the same
  filter (real counts), their share of the cards shown with the type left
  out (each side's own), average mana value and colored pips per card. A
  card of two types (an artifact creature) counts for each. With Type: All
  it's **NONLAND CARDS** (count, nonland share of everything shown,
  average mana value, pips per card). With Type: Land it shows the lands'
  count and share and says lands have no mana cost, over the page's empty
  state; a type the goal's cards can't be filtered by (Battle) shows
  "goal –". Below, for nonland cards: the mana value curve and
  average; colored pip intensity (the most pips of one color: none,
  one pip `W`, two of one color `WW`, three or more `WWW`, whatever the generic part); generic against colored
  mana (a hybrid or `{2/W}` is one pip) and X costs; and each color
  group's cost shapes (`2W`, `1WW`, …), its eight most common.
- Your bars and numbers are colored as the set page colors goals: green
  within half a card (or 15%) of the goal, red under, orange over. A click
  on any bar, cell or shape lists your cards under its chart and outlines
  it; click a listed card to open it, and the bar again (or the list's ✕)
  to close the list. That includes a mana value column: on the Mana cost
  overview's curve it lists your nonland cards of that mana value (the
  last column, 7+, that and up); on the Creature overview a row of the
  table, or a column of the P+T bars, lists your creatures of that mana
  value. A click never changes the filter or leaves the page. The set
  page's MANA CURVE columns aren't clickable.
- **Faces** follow the Type filter and the Costs setting
  ([Filters](#filters)). With Card's mana cost only (the default), each card
  counts once, by its front's type and its own cost. With Each face and a type picked, each face
  of that type that passes the color and mana value filters counts, with its own cost, mana value, pips, cost shape,
  color group and power/toughness: under Type: Instant, Bonecrusher
  Giant counts as its adventure Stomp (`{1}{R}`, mana value 2), not the
  creature; under Type: Creature as the creature. Each half of a split
  card counts for its own type, as does each face of a modal
  double-faced card (a land back counts as a land). A transform or flip
  card's back, which has no cost, isn't counted. A card the filter
  matches only by a layout word ("split") counts as the whole card.
  With Type: All, each card counts once as the set page counts it: its
  front's cost, types and power/toughness, its color group from both
  halves of a split or adventure card, and its mana value as the rules
  count it (an adventure card's is the creature's, a split card's both
  halves added together); so does every card with Card's mana cost only.
  The type summary and the goal's cards follow the same rule ([set-format.md](set-format.md#goals-based-on-another-set)).

## Issues (`⌘⇧I`)

- **Issues** in the file tree (with its count of errors, else warnings),
  View ▸ Issues or the set page's summary: every card's lints, and the
  set-wide ones (art names sharing a key, images matching no card),
  grouped by kind, worst first, each with its count and the cards it is
  on (the first six, then Show all); a row opens its card. The errors,
  warnings and suggestions toggles narrow them, and the heading says when
  they were checked ("checked just now") or which cards' are out of date
  while their TOML doesn't parse.
- **The set's own checks**: rules in `checks.toml` ("no hexproof at
  common", "creatures use the lore's creature types", a longest rules
  text per rarity, …) run as lints beside the built-in ones, in Issues,
  the card tab and the agent's check of its changes; the agent writes
  them when asked ("add a check that …"). A `checks.toml` with a mistake
  is one error here ([checks.md](checks.md)).
- **Fix all (n)**, for a kind whose lints have a one-click fix (the
  card sidebar's, such as `Use "enters"` or `Use "this spell"`): applies
  each of the n cards' fixes at once, without the agent, as one history
  commit ("Fix etb-wording on 11 cards") that History undoes; the
  heading and status bar say "Fixed 11 cards (etb-wording)" and the
  lints are checked again. A fix is per card, so a card whose lint has
  none this time stays listed. A row with a fix has its own **Fix**
  (its label in the tooltip).
- **✦ Fix all of this kind**, for a kind without a one-click fix, asks
  the agent to fix that lint on every card with it; its changes apply at
  once, with Undo ([agent.md](agent.md#fix-all-lints-of-a-kind)).
- **Flagged for review**, above the lints: each flagged card with its
  mana cost (as symbols) beside its name, the last two comments of its
  review thread (140 characters in all, cut with "…"; "(no comments)"
  without any) and how many it has, in collector-number order (the first
  six, then Show all); a row opens its card on its Review view, to reply
  there, with Clear flag beside it, and
  the group has ✦ Review flagged ([below](#flags-for-review)). The
  filter's **n flagged** shows or hides them; flags aren't lints, so the
  tree's count and the lint counts leave them out (the set page's
  summary adds "· 4 flagged"). It follows flags set or cleared anywhere
  at once.

## Set News (`⌥⌘N`)

Set News (View ▸ Set News, or Set News under Issues in the tree) lists, per day and
newest first ("Today", "Yesterday", "Mon 8 Dec", local time), what
changed, read from the set's history, kind by kind: **Cards**, **Lore**
(`lore/`, with the creature types in `lore/creature types/`, tagged
Creature type), **Keywords** (`keywords/`), **Art styles** (the style
files in `art styles/`; a reference image in `art styles/references/`
isn't a line of its own, as adding or removing one through the app
changes the style's `references` field), **Print runs** (`print runs/`),
**Boosters** (`boosters/`) and the **Template** (`template/`). Each kind
with news that day has a heading with its count ("Art styles · 2") and
its own **Added**, **Changed**, **Archived** and **Restored** (from the
archive) lists, so a day of 40 card changes doesn't hide an art style's.
A line shows once a day and in one group (its last coming or going that
day; edits alone are Changed), newest change first. A card is named as
the app lists it (the Swedish name in a Swedish set); the others by
their page title (the `# ` line) or `name` (an art style named from its
file in the history when it is gone). Each line says what changed, when the set's whole
history is on this computer: a card's, keyword's, style's or run's
fields (`rules_text, power`; `reminder, lang`; `prompt, mood, avoid`), a lore page's lines ("+12 −3
lines"); else "edited" or "3 edits"; or "renamed from old_name.toml".
The template is one **Card template** line a day, whatever files in
`template/` changed, listing them ("frame.png, m15.toml changed;
back.png added"; Added or Archived only when every file was). Then who:
You, `@login` (or a git name) in a shared set, and agent changes as who
asked them and which AI made them, "You via Agent (Codex gpt-5.2-codex
· high)" or "@anna-b via Agent (Claude Opus 4.5 · thinking high)". Each appears
once. Older agent commits read "Agent". Then the time of the day's last
change. A line's tooltip adds each agent change's requester, full model
id, thinking level, CLI version and request ([agent.md](agent.md#who-asked-and-which-ai)). A line under the day counts the card art files
it touched too (not style references). Applying a style to the filter's
cards changes those cards, so it shows as card changes. A line opens its file on its History view at that day's
last version (the template opens `template/template.toml`); an archived
one opens the Archive. The day's heading counts them ("2 cards, 1 lore
page, 1 keyword, 2 art styles, template"). A kind's group of more than
10 lines shows the first 5 and "Show all 23", which expands it in place
("Show fewer" collapses it); each kind's groups collapse on their own
and stay as you left them while the tab is open. A day whose commits changed none of these reads "Wed 9
Dec, no updates". It lists the last 10 days, "Show 10 more days" at the bottom
adds 10 more, and it follows every new commit
([development.md](development.md#history)).

## Flags for review

- Flag a card for later review with an optional note: Card ▸ Flag for
  Review… (`⌘⇧L`), the card sidebar's "Flag for review…", the file tree's
  menu, Cards' right-click menu or the palette. The note, asked for in
  the palette's prompt, is the first comment of the card's review thread,
  by you, like any other; without one the card is just flagged. On a card
  that is flagged already, Flag for Review… opens its Review view with
  the cursor in the reply box: say more by replying. Card ▸ Clear Flag,
  the sidebar's Clear Flag or the tree's menu clears it. It is the card's
  `flag = true` ([card-format.md](card-format.md#flags)); notes older
  versions wrote in the field move into the thread when the set opens or
  syncs ([card-format.md](card-format.md#flag-notes-from-older-versions)).
- A flagged card shows a yellow flag in the file tree (its thread's
  latest comment as the tooltip), on its tab, on its card in Cards, in
  Issues, and at the top of the card sidebar with the last comments of
  its thread (cut as in Issues), Open Thread and Clear Flag; a resolved
  thread leaves "✓ Review resolved · 3 comments · Open thread" there.
- **Review threads**: a card tab's **Review** view (beside History;
  "Review 3" counts the comments) is the card's conversation, oldest
  first, each comment with its author (`@login` of the GitHub account,
  else git's user.name, else "You") and when ("2 h ago"). As in a
  messenger, your own comments (the same GitHub login, or when not
  signed in the same name the app writes) sit on the right, tinted like
  your messages to the agent, under "You"; others' sit on the left under
  their `@login`; a run of one person's comments shows the name once.
  Resolve and Reopen comments are centered notices; the first comment, what
  to look at, is a bubble like the rest.
  The thread opens at the newest comment and follows each new one. Write in the
  box below: Enter or ⌘Enter sends, Shift+Enter starts a new line.
  **Resolve** clears the flag and **Reopen** sets it again, each leaving
  a comment that says so; the first comment on a card that isn't
  flagged flags it. Comments sync with the set without conflicts and
  show as they arrive; the history and GitHub record them as "Comment
  on card/x.toml". The agent sees a flagged card's last three comments. The format: [card-format.md](card-format.md#review-threads).
- Cards' heading has **Flagged (n)**, which shows only the
  flagged cards (the card filter's Flagged; click again for every card),
  and **✦ Review flagged**, which asks the agent to look at every flagged
  card's thread and make fixes, clearing a flag when its fix settles it;
  its changes apply at once, with Undo (also Agent ▸ Review Flagged
  Cards in the palette; [agent.md](agent.md#flags)); Issues lists the
  flagged cards with their latest comments and Clear Flag. View ▸ Show
  Flagged Cards opens Cards filtered to them.
- A constructed deck has all of this in Play Mode
  ([Reviewing a deck](play-mode.md#reviewing-a-deck)).

## Filters

- **AI filters**: ask the agent to “Show all burn spells” in a set or a
  Constructed collection. **Recent AI filters** remembers successful searches
  here on your computer. Reuse an answer or review the
  reasons in **Filters**. See [AI card filters](agent.md#ai-card-filters).

- **Compact filter bar**: choose a type, colors (W U B R G), M for
  multicolor, C for colorless, L for lands, or rarities (C U R M S).
  **Exactly** (the default) shows cards of all the chosen colors and no
  others: W and U together show only white-blue cards. Click it for
  **Including**, any of the chosen colors. **Card cost** (the default)
  judges each card once by its own mana cost; click it for **Each face**
  ([Costs](#filters), below). Neither hides anything by itself. **More filters** opens the mana value range (two
  dropdowns, from 0–6 to 0–6 or Any; picking one end past the other moves
  that one along, and a value above 6 in a saved filter shows as
  itself; the Filters tab has the same two), multiple types, rules text, lints, art and review flags. When closed it counts
  active filters hidden inside; hover to see which ones. **Clear all** resets
  the card filter without clearing Search.
- **Set** (only for a [deck collection's cards](play-mode.md#deck-collections),
  when its format has two sets or more): beside Type, tick one set or several,
  and cards of any of them show; **All sets** unticks them. Your own sets come
  first, as the format lists them, then Magic's, the newest first (one
  downloaded by an earlier version of the app goes by its year until **Update
  Set** has something new for it). With more than eight sets there is a box to
  type a code or a name in; the arrow keys, Enter and Escape work too. The
  collection's Filters tab has the same sets.
- Use the bar in Cards, Creature, Mana cost and Set overviews, above the
  file list (**Card filters**), in an art style's Preview or in either
  art batch dialog. On Set overview, open **Cards overview** to see
  matches. Statistics and goals still describe the whole set.
- One card filter per set, for every card view: the file tree hides the
  cards it doesn't let through (other files stay; the `cards` folder shows
  "n of N") and Cards shows only its cards; Go to File (`⌘P`) still
  finds every file. Print runs and printing always use every card.
- The Filters tab (the funnel in the Search box, or View ▸ Filters…) has a
  section for each part: color (WUBRG with "exactly", the default, or "including",
  multicolor, colorless, land), rarity, card type (tokens, sagas,
  double-faced cards and [custom types](card-types.md#custom-card-types) used in the set), a mana value range, costs
  (**Each face** or **Card's mana cost only**: what type, color and
  mana value judge, below), rules text (below), lints
  (errors, warnings, none), art (has, missing) and review (flagged), each with a Reset, and
  Clear All Filters. While any part filters, the funnel is tinted with the
  number of parts on it, and its tooltip lists them. View ▸ Clear Filters
  clears the filter and the search. Each set keeps its filter
  ([development.md](development.md#card-filters)).
- **Costs**: with **Each face** and a card type picked,
  type, color and mana value judge each face by its own type line and
  cost, and one face must meet all three: Type: Instant and MV 2 finds
  Bonecrusher Giant by Stomp (`{1}{R}`), but Instant, MV 2 and red
  wouldn't find a card whose only red face is its creature. Each half of
  a split card and each face of a modal double-faced card counts the
  same way. With **Card's mana cost only** (the default), every card is judged once,
  by its front's type line and its own mana cost and mana value
  (Bonecrusher Giant is a creature at MV 3, a split card its halves added
  up, a modal card its front); no alternative costs. With Type: All, both
  judge the card whole (its colors a split card's halves together). The
  file tree, Cards overview and the overviews (both sides) follow
  it, and with a type picked the Creature and Mana cost overviews say
  under their legend how they count.
- **Card types** are read from the type line: a
  [custom type](card-types.md#custom-card-types)'s card drawn on the
  planeswalker frame (`layout = "planeswalker"`) is found by its own
  type, not under Planeswalker. Adventure, split, transform, modal
  double-faced and token also find cards by that layout.
- A set whose filter was saved before **Exactly** and **Card's mana cost
  only** were the defaults opens with them.
- **Rules text**, in Magic's own terms: **Any**; **Has rules text**;
  **Vanilla** (none: no rules text, only flavor text if any); **French
  vanilla** (keyword abilities only, as "Flying", "Vigilance, lifelink",
  "Ward {2}", "Protection from red", "Toxic 2", or the set's own
  keywords, "Pack 1"). Only the card's English `rules_text` counts, never
  flavor text, the type line or P/T. A line is keywords only when every
  item on it (split at commas and semicolons) is a keyword with any
  parameters it takes, reminder text in parentheses being part of its
  keyword; Magic's keyword abilities and the set's `keywords/` count,
  keyword actions ("Scry 1.") don't. A leveler's levels, a saga's
  chapters, a class's levels and reminder text alone (a basic land's) are
  rules text. Faces count together: a double-faced, split or adventure
  card is vanilla only when every face is, has rules text when any face
  has, and is French vanilla when every face is vanilla or keywords only
  and some face has a keyword. Shown as "Rules text: Vanilla" in the
  funnel's list; it filters the file tree, Cards, the Creature and Mana
  cost overviews (your cards only), Draw All Art and applying an art
  style, as the other parts do.

![The set page](screenshots/overview.jpg)

## Agent

- If Codex can no longer refresh its sign-in, choose **Reconnect Codex**
  under the error to [sign in again](agent.md#reconnecting-codex) without
  leaving the chat.
- The agent looks things up while it answers, with read-only tools the
  app provides (cards, lore, lint and fit checks of its drafts, set
  facts, real cards on Scryfall), "Looking up 3 cards…" in its status
  line; Settings ▸ Agent ▸ Let the agent look things up turns them off
  ([agent.md](agent.md#tools)).
- Beside writing cards it lists every lint and [applies the app's own
  fixes](agent.md#fixing-lints-exactly), [compares the set with real Magic
  sets](agent.md#comparing-with-real-sets), changes [goals and set
  settings](agent.md#goals-and-set-settings), [archives](agent.md#archived-files)
  what you name, [replies to review comments](agent.md#flags) when asked, and
  [explains a change and brings a version
  back](agent.md#explaining-a-change-and-bringing-a-version-back).
- Each request carries what its kind needs: a design gets a map of what
  each color is made of, a few of the set's own flavor texts and names,
  and 3 real Magic cards like the one asked for from Scryfall; a
  translation the dictionary and wording but not the goals; fixing lints
  the checks; and every request the text selected in the open card and
  the cards you opened and edited lately. A big job's rounds get only
  what is left. **Context ▸** under an answer shows what its request
  carried, part by part with sizes
  ([agent.md](agent.md#a-setup-per-kind-of-request), [the inspector](agent.md#the-context-inspector)).
- A chat that designs new cards and reworks existing ones, through the
  local **Codex CLI** (the default), the **Claude Code CLI**, or a
  **stub** that works without either. The panel's header switches the
  backend and model per chat ("Codex · gpt-6.2-sol ▾", each CLI's common
  models, the rest under More models, or any id), and beside it the
  reasoning effort ("xhigh ▾": Codex's configured one, else xhigh, or
  low to max); Settings ▸ Agent picks the default, from the same lists
  ([agent.md](agent.md#switching-models), [reasoning effort](agent.md#reasoning-effort)).
  While it answers, the status says for how long and what art does
  ("Thinking… 0:42 · art is generating (3 images)"); Codex art starts
  no new run until the answer is in, so it doesn't slow the agent down
  ([agent.md](agent.md#art-waits-for-the-agent)). `@` in the composer references
  a file (a card by part of its name, a lore page, an art style, a print
  run, `set.toml`, an image), sent with the message
  ([agent.md](agent.md#referencing-files)). It reaches your other sets
  too (the Recent list's and the Sample Set, read-only): `@SWE:` picks
  another set's card, and "copy the Giant from SWE and make it blue"
  copies the card with its art, translations and, when asked, its
  keywords, then changes the copy ([agent.md](agent.md#other-sets)).
  The agent answers with actions (create, update, open a card, generate
  art, rename card files with their art: "rename the card files to the
  Swedish names", [agent.md](agent.md#renaming-files); restore an
  archived file, [agent.md](agent.md#archived-files)) that the app
  applies and lists as chips under the reply (new
  cards in `card/`, or the subfolder the open card or an `@card/red/`
  points to; [agent.md](agent.md)); a reply
  that changed cards can be undone ([agent.md](agent.md)). Its changes
  apply at once, no Accept step: under the answer a row per card or file
  (name and path; the name opens the card, the rest of the row its field
  diff, before → after), warnings shown, and **↶ Undo this reply**,
  then **↷ Redo**
  ([agent.md](agent.md#applied-changes)). Card names in the answer's
  text (any face's, translated ones, file names like `card/x.toml`;
  lore page titles and keywords too) are links that open the card
  ([agent.md](agent.md#card-links)).
  The app checks each answer's changes once written (the card parses,
  new lint errors and warnings, art prompts, text that doesn't fit the
  card at a readable size) and sends the agent one repair round for
  what it got wrong: "Checked the changes: 2 problems, asking the agent
  to fix them", then "Fixed 2 problems"; Settings ▸ Agent turns it off
  ([agent.md](agent.md#checking-the-agents-changes)). The checks
  include the set's own, from `checks.toml` ([checks.md](checks.md)).
  Settings ▸ Agent ▸ **Review answers before writing them** (off by
  default; it costs time) has the agent check each answer against the
  request, the set and its checks once more, and correct it, before
  anything is written ("Reviewing the answer…";
  [agent.md](agent.md#reviewing-answers-before-writing-them)).
  The agent remembers the set between chats ([agent.md](agent.md#memory)):
  the recent changes and the request each came from ("Do the same for
  blue" works in a new chat), which fields you wrote yourself (it keeps
  your wording unless you ask about it), and its changes you undid or
  rewrote, as examples of what not to do. The set's **Agent
  Instructions** (standing instructions in `notes.md`,
  [set-format.md](set-format.md#agent-instructions)) go with every
  request; the agent proposes additions as a change with Undo, a chat
  offers **✎ Save this chat's decisions as Agent Instructions**, and
  after you shorten, lengthen, empty or undo its text the same way
  three times the panel suggests an instruction to add with one click,
  saying why and what Agent Instructions are.
  The agent finishes a whole request in one answer (up to 200 changes,
  written a batch at a time); a big job ("translate all 380 cards to
  Swedish") goes on in rounds by itself until it is done ("Round 7 · 68
  done · about 312 left · 14:32"), each round an answer of its own,
  written as it comes, with its own Undo.
  There is no round limit: a run that changes nothing for 3 rounds,
  keeps getting cut off or fails twice stops with a note and
  **Continue ▸**, as does one stopped or interrupted by quitting
  ([agent.md](agent.md#big-requests)).
  Each set keeps its chats on disk (in `.mtg/`, not synced): **+ New
  chat** and a list of past chats in the panel's header; a chat keeps
  waiting for its answer while another is shown, and the list marks the
  ones thinking and the unread answers ([agent.md](agent.md#chats)).
  Each chat goes on in a Claude or Codex CLI session, so a long chat
  sends only what changed with each message; when it must start over in
  a new session (another backend, a session gone or full) it is seeded
  from the chat, its older messages summarized by the model when they
  don't fit ([agent.md](agent.md#sessions-and-compaction)).
  A message sent while the agent answers is queued (✎ edit, × remove)
  and goes when the answer is done; Stop pauses the queue
  ([agent.md](agent.md#queued-prompts)).
  Messages, diffs and a balance check's cards are selectable text (drag,
  double- and triple-click, `⌘C`, right-click Copy), symbols copy as
  `{W}`, and each message has **Copy** ([agent.md](agent.md#copying-text)).
- **Balance check** finds similar real cards on Scryfall (same colors,
  type, mana value ±1, nearby rarity, shared keywords and stats; text
  only, cached for a day) and asks the agent for a short verdict against
  them, with optional changes (applied, with Undo)
  ([agent.md](agent.md#balance-check)).
- **Print runs and boosters from the chat**: "create print runs for 24
  draft boosters", "make a sealed event for 8 players", "regenerate draft
  night", "add a 4x proxies run" make and change booster files and runs
  (create, size, generate, check) with the same code as the Print menu,
  each action a review item with a summary and its TOML diff
  ([agent.md](agent.md#print-runs-and-boosters)).
- The agent ignores **archived files** (`.mtg/archive/`): they aren't in
  what it is sent, and the prompt tells it not to read them. Ask about
  the archive, deleted cards or restoring ("bring back the deleted
  Shock", "återställ Bolt") and it gets a list of the archive and can
  restore an entry, with Undo ([agent.md](agent.md#archived-files)).
- **AI Prompts** (Help ▸ AI Prompts, the palette, or the links in
  Settings ▸ Agent and Art): a read-only page with every prompt the app
  sends to an AI, each with what it's for, which backend gets it, its
  fixed text (selectable, with Copy), what is added at request time, and
  "Show example for the open card/set", which assembles the whole prompt
  without sending it ([agent.md](agent.md#the-ai-prompts-page)).

![The agent after designing a card](screenshots/agent.jpg)

## Lore

- Each set has a `lore/` folder of free-form Markdown about its world
  (world, factions, characters, places, timeline, story; any layout), with
  a README in new sets. Pages open in a tab with **Edit**, **Preview**
  (rendered Markdown, links, the set's images) and **History**, and save
  themselves. **Set ▸ New Lore Page…** (or **+** on `lore/` in the tree)
  starts a page from a Character, Faction, Place, Event or Blank template;
  the **+** on any folder in `lore/` (or its right-click menu) makes a
  page there, named as you type, and a page's right-click menu has New
  Lore Page…, Duplicate, Rename… and Move to Archive
  ([lore.md](lore.md#new-lore-page)).
- Cards link pages with `lore = ["characters/keiga"]`; a page's sidebar
  lists the cards that link it or name it, a card's sidebar its linked
  pages, and a lint notes flavor text quoting someone without a page.
- Creature types: each page in `lore/creature types/` (or any page with a
  line `Creature type: Dragon`) describes a creature type; its Preview
  lists the set's cards of the type, their sidebars list the page *by
  type*, and the agent follows it when it writes such a card and its art
  prompt. **Set ▸ New Creature Type…** starts one from a template;
  **Lore: Add Creature Types to Pages…** has the agent add the line
  ([lore.md](lore.md#creature-types)).
- A page with the line `Agent: always` (a badge on its Preview; toggle it
  from the palette or the page's sidebar) goes to the agent in full with
  every request, as the set's own rules: word choices, naming, style.
- The agent reads a digest of the lore with every message, writes pages
  (`create_lore`, `update_lore`; chips with Undo) and has lore quick
  actions: expand a page, suggest related characters and places, check a
  page against the cards, draft the set's lore from its cards, write
  flavor text from the lore, link a card to lore. The tree's search covers
  lore pages' text (`lore:`). Details: [lore.md](lore.md).

## Settings (`⌘,`)

- A Settings tab, Zed-style: agent backend and models, art backend,
  models and API keys (kept in the Keychain), render and debug options,
  recent sets. Changes apply live (the agent panel's header and the
  sidebar's "with …" follow), what's installed is checked inline, and
  `settings.toml` can be edited as text; `MTG_*` variables still override
  ([settings.md](settings.md)).

![The Settings tab](screenshots/settings.jpg)

## About and updates

- App ▸ About (Help ▸ About on Windows and Linux, or "App: About" in
  the command palette) opens a dialog over the window, in the app's
  theme: the icon, name and version, then what the build is: the release
  tag it was built from (`dev` for a local build), the commit, the build
  date, the channel (stable or beta), the OS and architecture, and
  whether the app updates itself, with links to the GitHub repository,
  the docs and the licenses. **Copy details** puts all of it on one line for a bug report
  (the same line as `--version`, [cli.md](cli.md)). Esc, a click outside
  or Close closes it.
- A dev build (no release tag) and a beta name themselves: "Card Set
  Creator (Dev)" or "(Beta)" at the title bar's right (orange for dev,
  blue for beta; a release shows nothing there), and in the window
  title, the menus, About, `--version`, the macOS menu bar and the Dock
  ([production-builds.md](production-builds.md#the-apps-name)).
- Help ▸ Open Source Licenses… (and About's Licenses link) opens a
  read-only tab with the app's own license (Apache-2.0) and every crate,
  font and icon the app is built from, each license's full text included
  ([licenses.md](licenses.md#open-source-libraries)).
- Automatic updates (Velopack; on in the betas since v0.1.5-beta.9, not
  yet in Stable; [auto-updates.md](auto-updates.md)): an app installed with the installer looks for a new
  release at launch and every 6 hours, downloads it in the background
  and installs it when you quit, after every tab is saved. It never
  restarts on its own: "Update ready: vX · installs on restart" in the
  status bar offers a restart that reopens the same set. Help ▸ Check
  for Updates…; Settings ▸ Updates picks the channel (Stable or Beta)
  and whether updates install by themselves
  ([production-builds.md](production-builds.md#automatic-updates)).
- A copy that doesn't update itself (the `.zip`, the `.dmg`'s app, the
  `.tar.gz`, a `.deb` or `.rpm`) still looks, on the same schedule
  (Settings ▸ Updates ▸ Check for updates), and says "vX.Y.Z is
  available" in the status bar: a click offers the installer for this
  computer (or, for a package, the new `.deb`/`.rpm` and the command
  that installs it) and the release notes; it never downloads anything
  itself. The `.zip`, `.dmg` and `.tar.gz` offer once a launch to install
  the copy that keeps itself up to date (Install, Not Now, Don't Ask
  Again) ([auto-updates.md](auto-updates.md#copies-that-dont-update-themselves)).

## GitHub

- **Add Magic Set…** (File menu) adds a read-only Magic set from Scryfall.
  The first import automatically downloads [shared card data](magic-sets.md#shared-card-data).
  Later sets and whole formats reuse it, with separate artwork downloads.
- **Share on GitHub…** puts a set in a private repository (with its whole
  history), **Invite People…** adds collaborators by GitHub name, and
  **Open from GitHub…** lists the sets shared with you and downloads one.
  Signing in is GitHub's device flow (a code to type on github.com) or a
  pasted token, kept in the Keychain.
- A set inside another Git repository (a set kept in a project's own
  repository) is shared as a copy: **Share a Copy…** asks for a folder, copies
  the set there with its history, shares the copy and goes on in it; the
  original stays as it was, and both are in the recent sets.
- A set cloned from GitHub some other way (`git clone`, GitHub Desktop)
  shows **☁ GitHub copy · turn on syncing** and a banner on opening;
  **Turn On Syncing** (also in the GitHub menu) makes it sync like one
  opened from GitHub ([github.md](github.md#a-set-you-cloned-yourself)).
- A shared set gets a `README.md` (if it has none) saying how to install
  the app, open the set and work on it together; its generated part
  follows the set's name and repository, and **GitHub ▸ Update README**
  rewrites it ([github.md](github.md#the-readme)).
- Shared sets sync by themselves (on opening and closing, a couple of
  minutes after edits stop, every five minutes) and on a click on the
  status bar's cloud, which says how things stand: ✓ Synced, ↑ changes,
  ↓ incoming, ⚠ needs attention, offline.
- A set you can open but not push to (not invited yet) opens read-only,
  after a warning: others' changes keep coming in, yours wait on this
  computer, and the status bar says 👁 Read-only until the owner invites
  you ([github.md](github.md#opening-a-set-you-cant-edit)).
- Changes to different fields of the same card merge by themselves. When
  two people changed the same field, **Resolve changes** says so in words
  and offers Keep Mine / Keep Theirs per field, or, with an AI
  connected, ✦ Let AI Merge (a preview to accept, edit or reject) and ✦
  Let AI Merge All; images keep mine, theirs or both.
  Only those files wait (yours here, theirs on GitHub) while everything
  else keeps syncing; the status bar says how long they've waited.
  **Force Sync…** is the last resort: every waiting file takes the
  version of the side that changed more (or the other, if you pick it),
  after a confirmation that says whose and why; a normal commit and push,
  the replaced versions kept in History
  ([github.md](github.md#force-sync-last-resort)). The set is a normal Git repository for those who'd rather use their own
  tools ([github.md](github.md)).

## The sample set

- **File ▸ Open Sample Set** downloads the sample set (every preview card,
  their art, print runs and boosters) the first time into
  `~/Documents/MTG Sets/Sample Set` and opens it; **Reset Sample Set…**
  keeps your copy beside it as `Sample Set (before reset <date>)` and
  puts a fresh one in its place (offline too,
  from the cached download); **New Set from Sample…** makes a copy of
  your own, in `~/Documents/MTG Sets` under the name you type. It isn't stored in the app: it is a GitHub release of this
  repository, so signing in with GitHub is needed while the repository is
  private ([sample-set.md](sample-set.md)). In a clone of this repository,
  its `examples/sample-set` opens as your copy (made from it, offline),
  never itself ([sample-set.md](sample-set.md#a-checkouts-examplessample-set)).

## Export

- A Cockatrice custom card database (`export/<CODE>.xml`, `⌘⇧E`) and
  print-size card images (744 × 1039 PNG, about 300 dpi, transparent
  corners) in `export/images/`, from the Print menu or the command line
  ([cli.md](cli.md#export-cockatrice), [development.md](development.md#exporting)),
  in the set's language ([languages.md](languages.md#exports)).
- `card-render`, the renderer's own CLI, draws cards and contact sheets
  without the app ([cli.md](cli.md#card-render)).
- Magic Set Editor: File ▸ Export ▸ Magic Set Editor Set (.mse-set)… writes
  the set as an MSE set (a stylesheet to pick, the art included), and File
  ▸ Import ▸ Magic Set Editor Set (.mse-set)… reads one into a new set or
  this one (skip, rename or overwrite cards it has already), with a report
  of what was lossy; also `import-mse` and `export-mse`
  ([mse.md](mse.md)). The set symbol (converted to an SVG and back),
  custom keywords (keyword files, their reminder scripts translated),
  two-color frame colors and
  italics come across both ways.

![A contact sheet from card-render](screenshots/sheet.jpg)

## Play Mode

**Play Mode** (the menu bar's Play Mode menu, or Play Limited in the project
tree) is a window of its own, one for the app, with or without a set open. It
has two modes, [**Limited**](play-mode.md#limited) (the sets you add, each with its
[Draft Lobby](play-mode.md#the-draft-lobby), events, pick order, analytics and
games) and **Constructed** (collections of the sets you pick, and their
decks), each with a project tree, tabs and split panes as the set editor
has. From a set's editor, Limited opens that set's Draft Lobby. Drafts and their
games are saved in that set, and recorded by its editor when one has it
open, else by Play Mode; constructed decks and games live in the Play
library, a folder with a history of its own.

Draft Booster against seven LLM bots (one model, picked from the agent's
list, with its [thinking level and speed](play-mode.md#thinking-level-and-speed))
or Non-LLM bots, or build alone from six-pack Sealed or Arena (45
picks, one of three cards each time), from the set’s booster file, or
all its print runs as one pile. What can't start says
[why, and what to do](play-mode.md#when-a-draft-cant-start).
The [agent](agent.md#limited) advises on the pack in front of you and changes
your deck when asked; it never picks, and never sees hidden cards.
Booster drafts default to a [pick guide](play-mode.md#pick-history-and-pick-order)
based on human picks, with LLM picks breaking ties. Choose **Blind draft**
to hide the ranks.
Hover a card for a large preview (marked if edited since the deal),
right-click it to pick or move it, build in columns sorted by mana cost
or color or arranged by dragging, and replay key decisions from Results.
Sort and filter the [pick order](play-mode.md#pick-history-and-pick-order)
as a table or as cards. In Set analytics, compare human and LLM preferences
or run a [Balance test](play-mode.md#balance-checks): offline Booster
batches that don't affect pick history.
Arena uses past Booster and
Arena picks plus Sealed main-deck inclusion rates to weight offers. Choose
human or LLM history. An event is one tab with **Draft**, **Deck**,
**Results** and **Replay**. Close an unfinished one to set it aside. See
[Play Mode](play-mode.md) for choosing sets, sampling, costs, privacy and
where things are saved.

A **Game Lobby** plays the decks on a table like paper Magic: zones and
cards, no rules enforced, every action in a log that can be taken back.
Play a saved build (**Play This Deck** on its event), a quick random deck or,
in a constructed game, the Play library's decks against yourself,
another person at the same keyboard, the scripted Non-LLM bot or an LLM bot whose plays a judge checks first; ask the judge
about a play, the coach what it would do, and for a review once the game
is over (one request each, never sent unasked); replay any game, and read
the Statistics of a set's games. Limited games are saved in the set's
`games/<id>.json`, constructed ones in the Play library. In a set's folder in Limited, and below
the collections in Constructed, **Active Games** lets you [resume an unfinished game](play-mode.md#constructed)
after closing its tab or restarting. **Game Lobby** opens a new tab.
Right-click an active game or choose **Rename…** in the lobby to give it a name.
Keys: [shortcuts](shortcuts.md#gameplay); costs and privacy:
[Games](play-mode.md#games).

In both deck builders, the active area has a blue border and title.
**⌘1** and **⌘2** zoom it out and in; **⌘⇧Enter** toggles
[filling the window](play-mode.md#a-section-that-fills-the-window)
(Ctrl instead of ⌘ on Windows and Linux).

Its **Constructed** view is the set editor's window on your **deck collections**
and decks. Pick sets yourself or [add a format](magic-sets.md#add-format)
such as Standard or Vintage, with dated card bans and restrictions.
[Magic originals](magic-sets.md#originals-and-editable-copies) are
read-only; make an editable copy to customize them. You get
the same sidebar and search, tabs and split panes, Preview, TOML and
History, commands beside the preview, agent panel (it builds, changes, lays out and moves decks
here, with Undo: [Decks](agent.md#decks)) and View menu. Each
collection is a folder with its card overview, its Collection overview, its `collection.toml` (the name), its
`format.toml` (the sets its decks may use) and its
`decks/` folder (**+** for a new deck, or a folder to keep decks in, at any depth: [Folders](play-mode.md#folders)), and decks and folders are
[moved and copied](play-mode.md#moving-and-copying-decks) between collections by dragging, from their menus or with ⌘C and ⌘V. A collection's **card overview** shows every card of its format's sets with
the Cards overview's filters and search; select [several cards](play-mode.md#selecting-several-cards) at once, there and in a deck, to drag, copy or remove them together, with [undo](play-mode.md#undo-in-a-deck); drag a card onto a deck in the
sidebar, into a deck's preview in another pane, or pick Decks ▸ a deck ▸ a
section from its right-click menu. Its **Collection overview** is a table of its decks: size, sideboard,
lands, creatures, mana curve, colors and checks ([more](play-mode.md#the-collection-overview)). A deck's **preview** shows its main
deck, sideboard and cards of interest, each sorted by mana value or color,
or arranged by hand, in columns or placed freely, with basic lands, legality
lints (a card outside the format's sets), a sample hand,
Play This Deck and a [review thread](play-mode.md#reviewing-a-deck); its
**TOML** view edits the same file as text, with
the deck's notes for an LLM opponent. Decks and collections are files in the
Play library, saved as you build, with a history for each collection, which
can be shared on GitHub as a set is ([Constructed](play-mode.md#constructed),
[deck files](deck-format.md), keys: [shortcuts](shortcuts.md#constructed)).
The agent there [changes decks](agent.md#decks), compares any of them and
gives the exact odds of a draw.

## Print runs, boosters and printing

- Made as a factory makes them: first **print runs** (`print runs/<run>.toml`),
  finite physical cards on sheets (a rare sheet with each rare ×2 and each
  mythic ×1, an uncommon sheet, commons split over sheets A and B, basic
  lands, all cards 4×, a cube pool, or a custom list), times a number of
  sheets, cut short at a total; then **boosters** (`boosters/<file>.toml`):
  Play, Draft or Classic Boosters (Time Spiral's slot, custom slots),
  **collated** from the runs without replacement, each slot taking the next
  copy of its rarity from the runs feeding it, no card twice in a booster
  where avoidable, a number of boosters or as many as the runs fill, extras
  (basic lands from a run or the set, proxies), sealed grouping per player
  ([print-runs.md](print-runs.md)). A run prints on its own too, in sheet
  order: playsets, proxies, cubes.
- **Size runs for N** makes the runs fill exactly N boosters with real
  sheet ratios (24 Draft Boosters: rare sheet for 24 rare slots, 72
  uncommons, 240 commons, 24 lands), making missing runs from templates.
- **Warnings**: a run changed since the boosters were collated ("Print run
  Rare sheet changed: regenerate the boosters to use it", with
  Regenerate), shortfalls ("Rare sheet has 20 copies for the rare slot; 24
  boosters need 24"), leftovers ("12 commons from Common sheet A unused"),
  short boosters, copies no run printed; a run's tab lists the booster
  files that use it.
- The **tabs** (Print ▸ New Print Run… with templates, New Boosters…,
  `⌘⇧R`, the file tree) have a compact header: the name with, beside it,
  a cog button (**Generate New Booster Configuration**, or **Print Run
  Settings**) that opens the file's **configuration page** and
  Regenerate when out of date, then the totals. The page has a section per part of the
  recipe (a booster file's type, count, sources per slot with Size runs,
  extras, seed, print setup; a run's template, copies per sheet, listed
  cards, order, seed, print setup), each setting explained in a line, and
  Generate, Back and Discard Changes ([print-runs.md](print-runs.md#the-tabs));
  **List** shows each booster's (or the run's) cards small;
  **Preview** the pages as they print, each booster labeled where it
  starts, a page across the pane at 100% (cards at least 240 pt), sharp
  at any zoom. Right-click a card to replace it, add one, change its art or foil
  mark, or remove it; drag it to move it, in List or Preview, within a
  booster or into another ([print-runs.md](print-runs.md#editing)).
- File ▸ Print… (`⌥⇧⌘P`) opens the **Print page**: choose a booster file,
  a print run or All cards (one of each); see what it prints (cards,
  pages, ⚠ out of date, skipped cards, short boosters) with a strip of its
  first pages; set up the print (quality, paper, bleed, gap, files, crop
  marks, backs, saved to the file); and **Print**. The active booster or
  run tab's file comes chosen ([print-runs.md](print-runs.md#printing)).
  Print writes the print-ready PDF,
  `export/print/<code>-<file>-<paper>.pdf`: boosters back to back with no
  page breaks, the footer naming the boosters on each page (a run in sheet
  order); 9 cards a page on A4 or US Letter at exactly 63 × 88 mm at 300
  dpi (600 or 200 with `quality`), each different card drawn and embedded
  once, with optional bleed, crop marks, gaps and mirrored card backs.
  Big jobs split into a PDF per N boosters and print in the background
  with progress and Cancel ([print-runs.md](print-runs.md#the-pdf),
  [cli.md](cli.md#print)). Sets from before move their `print/` files
  (and an older `pickorder.toml`) to the new folders on open, keeping
  their boosters.
