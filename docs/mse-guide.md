# Import and export with Magic Set Editor

How to bring a [Magic Set Editor](https://magicseteditor.boards.net)
(MSE) set into the app, and send a set from the app back to MSE. The
field-by-field mapping and the file format: [mse.md](mse.md).

> **Good to know:** this works well for typical Magic sets, but not
> everything MSE can do is supported or tested. It has been tested with a
> handful of real `.mse-set` files (planeswalkers, double-faced cards,
> sagas, custom keywords; [the test files](../crates/mse/tests/fixtures/README.md)).
> MSE's own scripts aren't run: keyword reminder scripts beyond the
> common functions are kept for export but not drawn. MSE's stylesheets
> aren't drawn either: cards use the app's own card template (a card's
> stylesheet and styling go back out on export). Only Magic sets
> (`game: magic`) import. Check the import report, and keep your
> `.mse-set` file.

## Import an MSE set

1. In MSE, save the set (File ▸ Save). You get one `.mse-set` file, or a
   folder if you saved it as one; the app reads either.
2. In the app: **File ▸ Import ▸ Magic Set Editor Set (.mse-set)…** (or
   "File: Import Magic Set Editor Set" in the command palette, `⌘⇧P`),
   and pick the file.
3. The dialog shows the set's title and how many cards it has. Choose:
   - **Import into**: **A new set…** makes a set folder named after the
     MSE set (with the default card template, lore folder and art styles)
     and asks where to put it. **This set** adds the cards to the set
     that's open.
   - **Same name** (into this set only): for a card whose name the set
     has already, **Skip** it, **Rename** it ("Rajang (imported)") or
     **Overwrite** the set's card.
   - **Art**: copy the card images into `card art/`, named after the
     cards so they show up on them.
4. Read the report: how many cards and images came in, what was skipped,
   renamed or overwritten, the keywords added, the set symbol, and
   warnings for anything that didn't convert cleanly. For a new set,
   **Open the Set** opens it.

Each card becomes a TOML file in `card/`. Along with the cards come:

- **The set symbol**: a new set gets MSE's symbol as
  `template/set-symbol/symbol.svg`, drawn in the rarity colors on every
  card (open it in the tree to see all five rarities). Into a set with a
  symbol, it's saved as `template/set-symbol/symbol (imported).svg`
  beside the set's own (which stays). To switch, select it in
  [Set symbol overview](templates.md#set-symbol) and choose **Use on cards**.
- **Custom keywords**: one file each in `keywords/` (into this set, the
  ones it lacks), on Set ▸ Keywords… with example cards. Cards show their
  reminder text after them, as MSE does; MSE's reminder scripts (numbers
  in words, plurals, "this creature", costs) are translated
  ([mse.md](mse.md#keywords)).
- **Frame colors**: `blue, red, multicolor` and the like draw the same
  two-color frame here (Rajang's back in the Monster Hunter set).
- **Italics** (`<i>` in MSE's text) stay italics.

MSE fields the app has no use for (notes, styling, …) are kept in the
card's `[mse]` table, so they go back to MSE unchanged when you export.

## Export a set to MSE

1. **File ▸ Export ▸ Magic Set Editor Set (.mse-set)…** (or "File:
   Export Magic Set Editor Set" in the palette).
2. Choose:
   - **Stylesheet**: the MSE frame for the set. `m15` unless the set came
     from MSE, then the one it had. Double-faced, split, adventure, flip,
     saga, token, battle and planeswalker cards get MSE's own frames for
     them whatever you pick.
   - **Art**: include each card's art (the version the card shows).
   The set symbol, keywords, frame colors and italics always go.
3. Pick where to save (`export/<Set>.mse-set` by default). The app says
   how many cards and images went out and anything MSE can't show.
4. Open the file in MSE (File ▸ Open). MSE needs the stylesheet
   installed; the `m15` frames come with the community
   [Full Magic Pack](https://github.com/MagicSetEditorPacks/Full-Magic-Pack).

## Going back and forth

You can design in the app, export, tweak in MSE, and import again:

- Import the edited file into **This set** with **Overwrite** to update
  the cards you had (each card's image becomes a new art version, so the
  old art is still there among its versions).
- Or import into **A new set…** to compare side by side.

What doesn't survive the trip:

- **MSE → app**: text formatting other than italics, and keyword
  reminder scripts beyond the common functions (kept for export, not
  drawn: the keyword's Preview shows it without reminder text).
  MSE's set symbol comes in as an SVG; its outer border is the app's own
  outline. Frame colors, blends included, come in as they were drawn.
- **App → MSE**: art prompts and art styles, archetypes, lore links,
  flags, extra art versions, borderless borders. Meld and class cards
  have no MSE frame; they go out in the set's frame with a warning. An
  SVG set symbol made elsewhere goes out as its filled shapes; strokes,
  masks and text are left out (a warning), and one too complex isn't
  exported at all.

All of it is listed in [mse.md](mse.md#whats-lost).

## From the command line

```bash
mtg-ai-set-creator import-mse my-set.mse-set path/to/set [--conflict skip|rename|overwrite] [--no-art]
mtg-ai-set-creator export-mse path/to/set my-set.mse-set [--stylesheet m15] [--no-art]
```

`import-mse` makes a new set when the folder has no `set.toml`, else adds
to it (skipping cards whose names it has, unless `--conflict` says
otherwise). Both print the same report as the app. More:
[cli.md](cli.md#import-mse-and-export-mse).

## If something looks wrong

- **A card has no art**: the MSE card had no image, or you unticked
  **Art**. Add one from the card's Commands sidebar (`⌘⇧K`).
- **A keyword's reminder text shows twice**: the card's text has it
  written out and the set's keyword draws it too; remove it from the
  text, or set `auto_reminder = false` on the card.
- **The set symbol looks different from MSE's**: the app draws it with
  its own rarity colors and outline; lines inside it are drawn in the
  outline color, as MSE draws its borders.
- **MSE says the stylesheet is missing**: install the Full Magic Pack, or
  export again with a stylesheet you have.
- **The report lists a card file that didn't parse**: open it in the app
  (its TOML view shows the error), fix it, and export again.
