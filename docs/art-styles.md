# Art styles

> The [AI agent](agent.md) can do this for you: ask it to "write an art
> style from the lore", "make the default style moodier" or "draw the
> legendary dragons in ukiyo-e", and it writes the style files and points
> the cards at them. The rest of this page is for when you want to do it
> by hand.

An art style is the look generated art is drawn in: its medium,
technique, lighting, palette, composition, mood and era. Each style is a
TOML file in the set's `art styles/` folder; the file's name without
`.toml` is the style's id. The set picks its default in `set.toml`, and a
card or face can pick another. The prompt an art backend gets is built
from the style ([art.md](art.md#the-prompt)).

## The folder

```text
art styles/
├── README.md               what the folder is
├── classic-painterly.toml  one file per style
├── mirrodin.toml
├── …
└── references/             optional images that show a style's look
```

- **Built-in styles** are part of the app (`crates/card/art-styles-default/`),
  as the default card template is ([templates.md](templates.md)). New
  sets get a copy of each and the README: File ▸ New Set… and
  `mtg-ai-set-creator init`.
- **A set's file overrides the built-in** of the same id. A built-in
  whose file is missing is used as it is, and a file that doesn't parse is
  skipped (its Preview says so) in favour of the
  built-in.
- **Existing sets**: Set ▸ Copy Default Art Styles into Set copies in
  what's missing. It never overwrites a
  file, so it also brings back a style you deleted.
- **Your own styles**: any other `.toml` file in the folder, or in a
  subfolder of it (not `references/`): `ukiyo/night.toml` is the style
  `ukiyo/night`, as `art_style` names it; renaming it (Rename in the
  file tree, as a style id) or moving it there points the cards and
  `set.toml` at its new id
  ([card-format.md](card-format.md#subfolders)). `references` stay paths
  inside `art styles/`.

The code is `card::art_styles` (the model, resolution, copying, path
checks; tested there) and `crates/app/src/art/prompt.rs` (the prompt).

## A style file

```toml
name = "Mirrodin"
description = "The metal plane: chrome and brass landscapes under five coloured suns."
prompt = """
The metal plane of Mirrodin. Everything is metal: … Crisp painterly rendering with \
strong specular highlights and environment reflections."""
avoid = "Organic soft vegetation, cloudy grey skies with one sun, …"
palette = "Polished silver, brass, copper and verdigris, …"
mood = "Wondrous, gleaming and strange, with an undercurrent of menace."
composition = "Wide vistas with reflective ground planes; …"
references = ["references/mirrodin-sky.jpg"]
```

| Field | |
| --- | --- |
| `name` | Shown in menus and on the Create New Art Style page |
| `description` | One line, for menus and the agent |
| `prompt` | The style itself (required) |
| `avoid` | What the picture must not have; ends the prompt as "Avoid: …" |
| `palette`, `mood`, `composition` | Optional notes, added after the prompt as "Palette: …", "Mood: …", "Composition: …" |
| `references` | Optional images, relative to `art styles/` (`references/x.jpg`) |

Unknown fields are kept. A style is edited in its own file: open it from
the file tree (or click its name on the Create New Art Style page) for a
tab with **Preview**, **TOML** and **History**; it saves itself like
every file and the app follows it live. The Preview shows that style
(its parts, and its reference images when it lists any; there is no
button for them, they're added in the file, [below](#reference-images))
with **Use as set default** (writes
`art_style = "<id>"` into `set.toml`; a set whose `art_style` was text is
told the old text, to keep it), **Duplicate**, **Reset to built-in** (an
edited built-in only), **Draw all art in this style…**
([below](#draw-all-art-in-a-style)) and **Apply to the N cards in the
filter** ([below](#applying-a-style-to-the-filters-cards)),
following the TOML as you type; while the TOML doesn't parse, the error shows above
the last version that did.

Under the style's parts, **Cards in this style (n)** lists every card
whose art is drawn in it by default, resolved as generating does: the
card's (or face's) own `art_style` names it, or it has none and the
style is the set's default (`set.toml`'s `art_style`, the built-in
`classic-painterly` when that is empty). Those that get it from
`set.toml` say "set default"; a double-faced card shows once, naming the
face when only one of its faces is drawn in the style (an adventure
shares its creature's art, so only the creature's style counts). Each
row has the card's name in the set's language and its mana cost, and
opens the card on click, as a creature-type page's list does; every card
shows, and the list follows the cards and `set.toml` as they change. With
none: "No cards use this style yet."

Other TOML in the set that isn't a card, a
print run, a booster file or a style (`set.toml`, `template/`) has only
its TOML and History.

## Picking a style

1. A one-off choice for one generation: **Draw all art in a style…**
   and `generate-art … --style <id>`.
2. The face's `art_style` (in its `[[faces]]` table), else the card's
   `art_style` ([card-format.md](card-format.md)): the card sidebar's
   **Style ▾** in the Art versions section sets it for the face the
   sidebar is on (Set default removes the line).
3. The set's `art_style` in `set.toml` ([set-format.md](set-format.md)).
4. Nothing anywhere: `classic-painterly`.

The card sidebar's **Style ▾** and set.toml's
Preview list only the styles in the set's `art styles/` folder (copies of
the built-ins included); **Set default (…)** stays as its own item. A
built-in whose file was removed from the folder isn't on those menus, even
as the set's default or a card's current style; it's still on the Create
New Art Style page, to duplicate into a new file.

Text that isn't a style id is used as the style itself, as sets made
before styles were files wrote it (`art_style = "Oil painting, muted
palette"`): it is the style text, with no avoid line.

## Creating a new style

Set ▸ Create New Art Style… (also in the command palette) only makes new
files; it never changes a style that exists, nor writes a built-in into
the set except as a copy:

- **A blank style**: type a name (the file it gets shows under it,
  `art styles/<id>.toml`, the id made from the name with `-2`, `-3`… when
  a style has it) and **Create** (or Return). The file has every field,
  each under a comment saying what it's for, `name` filled in and the
  rest empty:

  ```toml
  # An art style (docs/art-styles.md). Fill in prompt; the rest is optional.

  # Shown in menus and on the card sidebar's style menus.
  name = "Ink wash"
  # One line about the look, for menus and the agent.
  description = ""
  # The style itself: medium, technique, lighting, era (required).
  prompt = ""
  # What the picture must not have; ends the prompt as "Avoid: …".
  avoid = ""
  # The colours, added after the prompt as "Palette: …".
  palette = ""
  # The feeling, added as "Mood: …".
  mood = ""
  # How pictures are framed, added as "Composition: …".
  composition = ""
  # Images that show the look, relative to art styles/ ("references/x.jpg").
  references = []
  ```

  It opens on its TOML with the cursor in `prompt`.
- **A copy of a style**: every style, the set's own and the built-ins
  (general, then those inspired by Magic's planes), each with
  **Duplicate**. The copy goes beside the style's file as `<id>-2.toml`
  (`-3`… when taken; a built-in with no file in the set is copied from the
  app into `art styles/`), comments and all, named "<Name> copy", or
  "<Name> copy 2", "… copy 3" when a style already has that name (a copy
  of "Ink copy" is "Ink copy 2"). It opens on its TOML with the cursor in
  `name`. A style file's right-click menu in the file tree, its ⧉ hover
  button and its Preview's Duplicate make the same copy. Clicking a
  style's name opens its file, when the set has one.
- **Write one from the lore (Agent)**: as Set ▸ Art ▸ Write an Art Style from
  the Lore (Agent), below.

A style describes the look only (medium, line, palette, light, mood,
composition, texture), not what is in the picture: people, creatures
or scenes given as examples in its text ("as a tomte lifts a latch")
end up drawn into cards that have none, so leave them out. Each card's
`art_prompt` brings its cast, extra characters included when the card
needs them. The agent writes styles that way, and every
prompt tells the image model that what a style mentions is an example
only ([art.md](art.md#only-the-scenes-cast)).

Each new file is one history step ("Create art styles/ink-wash.toml",
"Duplicate Noir as art styles/noir-2.toml"). The set's default is picked
in set.toml's Preview or a style's Preview; drawing every card in a style
is Set ▸ Art ▸ Draw All Art in a Style….

## Draw all art in a style

Set ▸ Art ▸ Draw All Art in a Style… (or a style Preview's button) is the art batch
([art.md](art.md#art-for-every-card-without-art)) over every card face
that wants art of its own, with art or without (cards with a
`card_image` are left out), the current card filter's by default. The
confirmation has a **Style ▾** (the set's default to start with), the
count, the backend, the time estimate and how many draw at once. When the
card filter (the Filters tab's, [features.md](features.md)) hides cards,
two choices appear below the filter bar: "12 faces (the current filter:
Colour: G; Card type: creature)", picked, and "All 120 faces instead"
(the filter itself stays as it is). With no filter it is every card. The
list names the first four cards, then "…and N more", so the dialog stays
the same size however many there are.

While the confirmation is open its cards follow the filter; **Generate**
takes them as they are at that moment, and the batch draws that list
only: changing the filter while it draws changes nothing, and the
progress counts the list ("Art 3/12").

Each image is written as the card's next version only: no card's shown
or printed art changes, so afterwards you choose card by card in the
sidebar's Art versions. With **Use the new art right away** (off at
first) each image is also made the card's art, shown and printed, as it
arrives, the way the cards without art's images are
([art.md](art.md#art-for-every-card-without-art)): through the card's tab
when it is open (so Undo there takes it back, as after picking a version),
in the same history step as the image ("Generate art for card/x.toml: …").
A card whose image fails keeps the art it had. The switch is remembered
for the set (`use_new_art` in `.mtg/session.toml`). Progress, Cancel all
and Retry failed are the batch's.

Without the window, `mtg-ai-set-creator generate-art <set-dir> --all
--style <id>` runs the same batch: `--filtered` for the cards the card
filter shows (as the dialog picks them), `--use` for **Use the new art
right away**, `--dry-run` to list the cards and the estimate first
([cli.md](cli.md#generate-art)).

## Applying a style to the filter's cards

Use the [filter bar](features.md#filters) in a style's Preview to choose cards.
The Preview has **Apply to the 37 cards in the filter** beside
**Draw all art in this style…** ("Apply to all 120 cards" with no
filter; the count follows the filter). It sets the style as the
`art_style` of each of those cards, as the sidebar's **Style ▾** does for
one (the card's line, which its faces follow unless they set their own),
and draws nothing. The cards are the filter's when it is pressed; those
that have the style already are left alone. It is one step in the
history, "Apply art style Watercolour to 35 cards", undone in one; when
every card has it already, a notice says so and nothing changes.

While it draws, the style's page (and its file's Preview) shows how far
it is, as the set page does: **Draw all art in this style…** turns into a
pulsing dot, "Drawing…" and **Cancel**, and a strip under the style's name
reads "Drawing art in Watercolour 3/12 · Counterspell…" over a filling
bar and a tick per card (waiting, drawing, done, failed, cancelled), the
failed count with **Retry failed**, **Cancel all** and **Details** (the
batch's panel); ✕ hides it once it has ended. It reads the workspace's
batch, so it shows however the batch was started (the menu, the palette,
the set page, the page itself) and survives switching tabs. Another
style's batch shows there too, marked "(another style)", and so does Art
for cards without art; the button stays as it is for those.

## Reference images

Put images in `art styles/references/` and list them in `references`
in the style's file (`references = ["references/x.jpg"]`); the Preview
shows them only when there are any.
Backends that take images are shown them, with a note that they are
style references only (match the medium, technique, palette and lighting,
not the subject):

- **Codex**: `codex exec --image <file>` for each.
- **OpenAI**: `POST /v1/images/edits` with the images as `image[]`
  instead of `/v1/images/generations`.
- **fal.ai, mflux, placeholder**: draw from the prompt alone; the Art
  Styles tab says so under the references.

Missing files are left out (the tab shows them in red). Never add
copyrighted card art as a reference to a set you share.

## The agent

The agent's request lists every style's id and one line, and the set's
default ([agent.md](agent.md)), so it can set `art_style` on cards
("make the legendary dragons ukiyo-e" is a `set_fields` per card). It
also gets the whole file of the open style's tab (as the editor has it),
the set's default, the set's own and edited styles and any style the
message names by id (at most 12 besides the open one), so it can edit
them. Its `create_art_style` action writes a new style file:

```json
{"type": "create_art_style", "id": "glass-coast", "name": "Glass Coast",
 "description": "…", "prompt": "…", "avoid": "…", "palette": "…", "mood": "…", "composition": "…"}
```

The id must be new (no set file and no built-in has it) and valid
(lowercase letters, digits and dashes); the file goes only in
`art styles/<id>.toml`. It is written at once and listed under the
answer like the agent's other changes, with Undo. Set ▸ Art ▸ Write an Art Style from the Lore (Agent) asks for
one from the set's lore and cards.

Asked to change, revise or improve a style, the agent edits it in place
with `update_art_style`; it writes a new style only for a genuinely new
look, or when asked for a variant or copy:

```json
{"type": "update_art_style", "id": "0-green", "prompt": "…", "mood": "", "new_id": "nordic-twilight"}
```

Fields left out are kept and `""` removes one (not the name); the rest of
the file, comments and fields the app doesn't know, stays as it was.
A built-in with no file in the set is copied in first and then edited
(the review item says "Copies the built-in Classic MTG painterly into the
set, then edits it"). `new_id` renames the style in its folder (not onto
a taken id or a built-in's): the cards and `set.toml` that use it follow,
as for a rename in the file tree, and the old file goes to the archive.
The change is one review item with each file's diff.

## The built-in styles

General:

| Id | Name |
| --- | --- |
| `classic-painterly` | Classic MTG painterly (the default) |
| `watercolour` | Watercolour |
| `ukiyo-e` | Ink and wash / ukiyo-e woodblock |
| `retro-90s` | Retro 90s fantasy (gouache and oil on board) |
| `comic` | Comic / graphic novel |
| `anime` | Anime |
| `pixel-art` | Pixel art |
| `stained-glass` | Stained glass |
| `noir` | Noir |
| `storybook` | Storybook |

Inspired by Magic's planes and blocks (the world's look, not specific
cards):

| Id | Name |
| --- | --- |
| `stasis-era` | Stasis era (Alpha to Legends): the original 1993–94 sets' look, where Stasis appeared — loose traditional media, many hands, muted palettes, classical fantasy illustration |
| `tempest` | Tempest (Rath): flowstone, biomechanical, eerie greens and purples |
| `mirrodin` | Mirrodin: chrome and brass, five suns, geometric metal flora |
| `time-spiral` | Time Spiral: time rifts, sepia nostalgia and eerie light |
| `lorwyn` | Lorwyn: idyllic eternal summer, golden light |
| `shadowmoor` | Shadowmoor: Lorwyn's dark twisted mirror |
| `kamigawa` | Kamigawa: spirit world, Edo-period aesthetics |
| `innistrad` | Innistrad: gothic horror |
| `zendikar` | Zendikar: adventure, floating hedrons |
| `ravnica` | Ravnica: the dense guild city |
| `theros` | Theros: Greek myth, pottery and constellation motifs |
| `amonkhet` | Amonkhet: Egyptian-inspired desert and monuments |
| `new-phyrexia` | New Phyrexia: compleated horror |
| `bloomburrow` | Bloomburrow: storybook woodland animals |

Every built-in has a detailed prompt, palette, mood, composition and
avoid line, written in our own words: none names a living artist or a
specific artwork. They describe the look only: a plane's people and
creatures (Theros's bronze and linen, Mirrodin's grafted metal) are
said as how anyone the card prompt names is drawn, never as a cast to
add, and none asks for crowds or small figures for scale.
