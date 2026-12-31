# Generated art

> The [AI agent](agent.md) can do this for you: ask it to "write art
> prompts for the cards that have none" or "draw two versions of this
> card's art", and it writes the prompts and has the art drawn. The rest
> of this page is for when you want to do it by hand.

A card's art can be drawn by an image model. Each image becomes a new
version of the card's art (`card art/<card>-<n>.png`, named so it matches the
card's name: `card::art_versions::version_base`; the "Art versions" in
the card sidebar; see `docs/card-format.md`), so nothing is overwritten.
A card with no art at all gets version 1, `card art/<card>.png`; for a
card in a subfolder of `card/` (`card/red/`) that goes in the same
subfolder of `card art/` (`card art/red/<card>.png`) when that folder
exists (`version_base_at`). A card with art already gets new versions
beside its lowest one, wherever that is. Accented letters in the name are
folded as in card file names ("Norrbärke" → `norrbarke.png` or `The Tower
of Norrbarke.png`, not `Norrbrke`); art an older version named with them
dropped still matches, and new versions beside it get the folded name.

## In the app

The card sidebar's **Art versions** shows the images first. Below them,
**Generate New Art** groups the settings and actions for a new version.
**Style** sets the face's [art style](art-styles.md). **Provider** picks
a connected image provider or **Automatic**. **Model** lists its models;
choose **Custom…** to enter a model ID. These two menus change Settings ▸
Art for future card art across sets, not chat or a separately chosen
set symbol model. Running jobs keep their model.

**Generate art** draws one image. **Generate with Reference Image**
(**Generate with Reference** in a narrow sidebar) also takes an image you
choose. On a card with more faces that have art (a double-faced or split card), the
**Face** switcher above it picks the face they work on; a double-faced
card's follows the preview's Flip
([card-format.md](card-format.md#layouts-and-faces)). While
a job runs, its versions show as pulsing "Generating…" tiles after the
existing ones; a click on one cancels its job. When the images arrive they
are written as the next free versions (numbers are taken when the job
starts, so two jobs for one card don't collide) and the tiles become
thumbnails. A failure shows its message in red above the tiles, and the
tiles turn into "Failed"; a click dismisses them. When only some of a
job's images fail (Codex draws each in a run of its own), the ones that
came are kept and the status bar says what didn't: "3 new versions of
… art; 1 of 4 images failed: Codex: …".

The card's own Generate art makes the newest image the card's art as
soon as it arrives: of several (the agent can ask for up to 4) the
last one written (the highest version number), whatever the card showed,
even if another version was picked while it ran. Images that fail are
skipped; if all fail, the card keeps its art. The new art is shown and
printed (a `printed_art` line, which could only name placeholders, goes;
`card::art_versions::adopt_art_text`); a click on a thumbnail picks
another. "Art for cards without art" only adopts on cards with no real
art yet (no `art` and no image matching its name, a missing file, or
placeholder art, `card::art::is_placeholder`: an image of exactly the
placeholder's 548 × 400); a style batch only with "Use the new art right
away".

The agent can ask for art too, with a `generate_art` action
(`{"type": "generate_art", "filename": "serra_angel.toml", "n": 1}`, 1 to 4
images, at most 8 per reply; `docs/agent.md`). Its chip says "Generating
art for …" and the images arrive in the card's sidebar as above; the last
becomes the card's art, as with Generate art. The card
sidebar's agent quick action "Art prompt + art" asks the agent to write an
`art_prompt` and then generate one image. The stub agent understands
"generate art" and "generate 3 arts" for the open card, and "… with art"
when it creates one. The action may also name a card the same reply
creates (by its `create_card` filename): the art waits with the new card
(on its row of the answer's changes) and starts once the card is written,
its placeholder art drawn as for any new card
([agent.md](agent.md#the-protocol)).

### Several art prompts

Asking for a new prompt replaces the previous prompt or list on that face.
**Suggest art prompt** and **Art prompt + art** do the same. Retrieve an
older draft from **History**. To keep alternatives together, ask explicitly:
“Keep this prompt and add a second option.” To change just one, ask
“Revise prompt 2.” Generating several images doesn't add prompts.

A card (or face) whose `art_prompt` is a list
([card-format.md](card-format.md#art-prompts)) gets a second menu under
Style ▾: **Prompt: 1 · A knight in plate holding the… (default) ▾**, one
item per prompt, numbered, with the start of its first line. Generate art
draws the one picked; it starts at the first, the default,
and goes back to it when the face's list no longer has the one picked.
With one prompt (or none) there is no menu. The history step says which
it drew: "Generate art for card/x.toml (prompt 2): …" (art versions are
image files only, with nothing of their own to record it in). Draw All
Art in a Style, Art for Cards Without Art, the agent's `generate_art` and
`generate-art` without `--prompt` ([cli.md](cli.md#generate-art)) draw
the first. The art lints check every prompt
([Content, not style](#content-not-style)).

### Generate with Reference Image

**Generate with Reference Image**, under Generate art, draws one new version
that takes something from an image you pick (JPEG, PNG, WebP or an
iPhone's HEIC). **Use it for** says what:

| Use it for | The art gets |
| --- | --- |
| Main character | the person, with their likeness |
| Creature or object | your pet, a sword, a vehicle: its shape, markings, colors |
| Composition | the camera angle, framing and pose, not the subjects |
| Setting | the place, without the people in it |
| Colors & mood | the palette, light and atmosphere |
| Sketch | a finished version of a drawing, with its layout and poses |

**What to take from it** is optional, and its example follows the role:
"the face and hair, not the clothes", "the fog, not the
houses" (up to 200 characters). The card's art prompt still decides the
rest of the scene and its art style how it is painted; a composition or a
sketch also replaces the [framing](#framing) and the style's composition
notes. To copy a painting style, add the image to an
[art style](art-styles.md) instead. The instructions are in
`art/role.rs`, and on the AI Prompts page.

The dialog always says who the image is sent to: OpenAI, with the model
and whether it goes via your ChatGPT account or with your API key. (With
Codex the model named is the one that gets the image and calls OpenAI's
image tool.) For Main character the dialog is titled "Use a photo of a
real person", and Generate waits until you tick "This is me, or the person
has given me permission to use their photo like this, including sending it
to OpenAI." Everything is asked every time: no answer and no image is
kept, and next time you choose it again. Use other people's art only as
you have the right to.

Never use it for nude, sexual or humiliating images of anyone. Every Main
character request tells the model not to make them, whatever the card's
art prompt says (`PERSON_SAFETY` in `art/prompt.rs`). When OpenAI refuses
an image, its reason is shown under Art versions.

The finished art is saved in the set like any other, and nothing in its
name or the set's history says an image was used.

It works with Codex and OpenAI. With fal.ai or mflux, which draw from the
prompt alone, the row is grayed out and its tooltip says so.

Where the image goes (`art/photo.rs`, `workspace/photo_art.rs`):

- In memory it is turned upright, put on white where it is see-through,
  scaled down to at most 1536 px and encoded again, which leaves out the camera's data (place, time,
  device). The dialog holds it, then the request; it is dropped when the
  dialog closes, or the request ends, fails or is canceled.
- The app never writes it to the set, the settings, a cache, a log or the
  agent's chat, and errors don't name its file.
- `codex` and `curl` read images from files, so while one of them runs
  the image is also a file in a private temporary folder (`mtg-photo-…`),
  deleted when the run ends, is canceled or the app quits. If the app
  crashes, the next launch deletes it, and the empty folder Codex ran in
  (`mtg-art-…-codex`).
- What OpenAI keeps is up to its own terms and your settings there.

### A version's right-click menu

Right-click a version's thumbnail in the sidebar for:

- **Open**: the image in a tab of its own (the viewer the file tree
  opens images in);
- **Show in Finder** (**Show in Explorer** on Windows, **Show in File
  Manager** on Linux): the file, selected in its folder;
- **Move to Archive…**: asks "Delete v3?" under the thumbnails, as the
  thumbnail's × does, then moves the file to the set's archive. A card
  that showed or printed it moves to the next version left, or shows no
  art when there is none, and drops its number from `printed_art`.
  Restoring it from **Set ▸ Archive…** undoes both
  ([card-format.md](card-format.md#deleting-a-version)).

There is no Delete for good here: files are only deleted from the archive
itself (Delete for Good, Empty Archive…).

## Art for every card without art

**Generate Art for Cards Without Art…** (Set menu, the set overview's
"✦ Art for cards without art", the command palette's "Set: Generate Art
for Cards Without Art…") draws one image for every card that has no real
art: no version at all, only placeholder versions, or an `art` naming a
missing file. Cards with a `card_image` are left out. Each face that
wants art of its own (both sides of a double-faced card, both halves of a
split card; not an adventure's second face) counts on its own, matched by
the face's name, so a Delver of Secrets with front art but none for
Insectile Aberration gets one image, for the back, written into its
`[[faces]]` table when it needs an `art` line. The selection is
`card::art_missing` (`cards_without_art`), shared with the CLI.

A confirmation comes first (Return generates, Escape cancels). The
[card filter](features.md#filters) selects which of the cards missing art
to draw. Refine it here, or choose all eligible cards without changing
the filter. Search terms don't affect this selection. The bar counts
cards; the batch counts faces that need their own art. The dialog lists
the first four matching faces, then "…and N more", the backend and the model that
draws ([The model line](#the-model-line)), the estimate ([Estimates](#estimates);
with Codex and more than 5 images, a line under it
says the ChatGPT image allowance may slow a long batch to a few images
per 10 minutes and that the estimate updates as images arrive), how many draw at once (−/+, 1 to 8, Codex at most 3; from the "images
at once" setting, [settings.md](settings.md), 2 by default), and, when some cards have no `art_prompt`, what to do
about them:

- **Ask the agent to write them first, in one request** (the default, and
  the recommended one: one reply writes every prompt as `update_card`
  actions, so each image is drawn from a scene written for it). The batch
  waits for the reply, then draws; a card the agent skipped is drawn from
  its name, as below.
- **Draw from the name, type line and flavor text** (the prompt's
  fallback, [below](#the-prompt)).
- **Skip them**: they're listed as skipped when the batch ends.

Both missing-art and style batches use the selection shown when you press
**Generate**. Changing the filter afterwards doesn't change the batch
([art-styles.md](art-styles.md#draw-all-art-in-a-style)). The queue
(`art::batch::Batch`) runs the images as ordinary art jobs,
`parallel` at a time, so an open card's sidebar shows its "Generating…"
tile. Each finished image is written as the card's next version, made
its art (shown and printed) and committed to the history on its own
("Generate art for card/x.toml: card art/x.png", marked with who asked
and the image backend and model:
[agent.md](agent.md#who-asked-and-which-ai)), as a single Generate art
is: a canceled or half-failed batch keeps what it drew, and one bad
image is undone alone. The status bar shows the progress ("Art 3/12 ·
Counterspell…", then "Art: 11 done, 1 failed"), and so does the set
page, from the same batch: a bar, a tick per card, Retry failed and
Cancel all under its heading ([features.md](features.md#set-page-o)); a click opens the
batch's panel, with every card's result (its new art or its error; a
click opens the card), **Cancel all**, **Retry** (the failed and
canceled ones) and **Hide** / **Done**. The batch belongs to the window,
not a tab, so it keeps running while tabs change; switching sets cancels
it with a notice ("Stopped the art batch (5 cards not drawn) in the last
set"), as it does the other jobs. While a batch runs, the command opens
its panel instead of a second batch.

A run that goes on far longer than the backend's usual image is
stalled: 4 times its time per image, at least 2 minutes, so a Codex run
at 2 minutes (its images take about a minute; past that it waits for the
[image allowance](#codex)) and a local mflux render at 4. While a run is
stalled the batch starts no new one, which would only wait too; when it
finishes, starting resumes, up to the chosen number at once. The CLI's
batch does the same.

The time left follows the status bar's count ("Art 3/12 · Counterspell…
· about 5 min left"), and the set page's strip and the batch panel's
heading: the rounds still to draw at the backend's time per image, until
the batch has measured its own pace (3 images done and 5 minutes since
the first started; a retry measures again), then the images left at that
pace, so a batch held to 5 images per 10 minutes says so after its first
window. Once a run is stalled the status says what it waits on instead:
"waiting on Codex 3:12", or "waiting for the agent" while runs wait for
the agent's answer ([below](#codex)); the card's "Generating…" tile and
the run's row in the panel say the same, and the wait moves each second.

The placeholder backend's images are placeholders too (548 × 400), so a
card given one still counts as without art.

Set ▸ **Draw All Art in a Style…** runs the same batch over every card
the card filter shows, in a style, writing new versions only, or with
**Use the new art right away** making each the card's art too
([art-styles.md](art-styles.md#draw-all-art-in-a-style)).

### Estimates

The dialogs and `generate-art`'s header give a range, not one number:
"about 2–5 h", "about 40–80 min, from your last 3 batches (112 images)"
(`art::timing`). Each finished batch (three images or more) records its
pace per backend (images drawn, how many at once, from its first image's
start to its end, failed and hung runs included) in `art-timings.toml`
beside `recent.toml` (`MTG_ART_TIMINGS_FILE` puts it elsewhere; unit tests
write none), the last 20 each. With some, the estimate is the range of
the last eight batches' paces, scaled to how many run at once (but taken
as they were for Codex, whose pace is the account's, not the
parallelism's). Without, it's the backend's own time per image times the
rounds, from ¾ to 1½ times that, and for Codex never faster than its
ChatGPT image allowance allows once it runs low: about 5 images every 10
minutes, however many run at once (past it a run waits for the window,
without an error). A fresh allowance is much faster (34 images in 13
minutes was measured), so the recorded batches are what tell the two
apart; the dialog says so under the parallelism.

### The model line

[Set symbol overview](templates.md#set-symbol) uses the same art
default unless you pick a model specifically for symbols.

The dialogs and `generate-art`'s header name what draws, not only the
backend (`art::model_line`): "Codex (ChatGPT) · gpt-6.2-astra · xhigh ·
fast (from your Codex config)". Codex's art runs pass only the Codex art
model setting, so the effort, the service tier and, with the setting
empty, the model are Codex's own config's (`$CODEX_HOME/config.toml`,
else `~/.codex/config.toml`); with the setting, "gpt-image-2 (art model
setting)". OpenAI adds its quality, mflux its steps; fal's name holds its
model. The card sidebar shows an estimate beside **Generate art**,
with the model and the longer estimate in its tooltip.

## The prompt

`art::prompt::art_prompt` joins:

1. the card's `art_prompt` (the one picked of several, else the first;
   in English, which the image model follows
   best: the agent writes it in English in any set, and the
   `art-prompt-language` lint flags one that isn't;
   [set-format.md](set-format.md#lints)), or without one its name, type
   line and flavor text. An art prompt says only what is in the picture
   ([Content, not style](#content-not-style));
2. the art style ([art-styles.md](art-styles.md#picking-a-style)), after
   the scene and as the look that wins: "Draw it in this style, which
   overrides any conflicting style words above: " (`art::prompt::STYLE_OVERRIDES`),
   then the style of a one-off choice, else the face's or card's
   `art_style`, else the set's (`art_style = "classic-painterly"` in
   `set.toml`), else `classic-painterly`: its `prompt`, then
   "Palette: …", "Mood: …" and "Composition: …" from its notes. An `art_style` that isn't a style id
   (`"Oil painting, dramatic light, muted palette"`, as older sets have)
   is used as the style text itself;
3. "Wide landscape composition" (or "Tall vertical" for an art window
   taller than wide) "with a clear focal point that reads when small",
   an instruction to draw only the subjects the scene names
   ([Only the scene's cast](#only-the-scenes-cast)), and one to fill the
   image with one illustration with no text, letters, border, frame or
   card template, since the renderer draws the frame;
4. "Avoid: " the style's avoid line, then "extra characters, bystanders,
   crowds, unrelated animals" (in every prompt, a free-text style's
   too).

Nothing else goes in: no lore page, creature-type page or set-wide
art direction. The agent reads those when it writes the `art_prompt`
([agent.md](agent.md)), so the scene already carries what matters, and
only the card's own.

### Content, not style

An `art_prompt` describes only the content: who and what is in the
picture, what is happening, where, the key action or moment, and the
viewpoint or framing when it matters to the story. How it looks
(medium, technique, palette or colors as style, lighting mood,
rendering, artist names, "in the style of", texture, film or camera
terms) is the art style's, which the app adds after it, so the cards of
a style look alike and a style change reaches every card. A prompt that
says "in fine sepia ink and red-ochre gouache" fights its card's style
(Red Ochre and Moonlight: red-earth gouache and rough charcoal).

So:

- the agent is told the rule (`agent::prompt::ART_PROMPT_CONTENT`) in
  its system prompt and in every request for an art prompt (Suggest art
  prompt, Art prompt + art, Suggest text for missing fields, Write
  missing art prompts, Fix all of `art-prompt-style`), and sees the
  style each card is drawn in, its name and a line, as context only:
  "the image will be drawn in this style, which the app adds after the
  art_prompt; don't repeat or contradict it" (`art::prompt::style_context`,
  under the open card, beside each card of a fix-lints request about art
  prompts, and per style in the art batch's request);
- the `art-prompt-style` lint ([set-format.md](set-format.md#lints))
  flags an art prompt with style words, and the agent's review list
  shows "⚠ Art prompt has style words (…)" under a proposed one
  ([agent.md](agent.md)); Issues' "✦ Fix all of this kind" has the agent
  rewrite them to the content;
- and the prompt puts the style after the scene as the look that
  overrides any style words left in it.

Colors and light that are part of what happens are content: "a red
cloak", "moonlight on the water", "a lantern in the dark". The same
words as the look aren't: "a red ochre palette", "moonlit palette",
"warm light", "golden hour".

### Only the scene's cast

Image models fill a scene with people and animals of their own, and
take any a style's text mentions as part of the picture: a style whose
composition notes said "look up from the hearthstones as a tomte lifts a
latch" and "come close enough to see what a ferrier holds out in
payment" drew a tomte, coins held out and a cat in a lit window into a
card about a man carrying a beam. So every prompt says, after the
style: "Show only the subjects the scene above names: add no other
people, creatures or animals. People, creatures or things the style text
mentions are examples of its look, not part of this scene"
(`art::prompt::ONLY_NAMED`), and avoids extra characters, bystanders,
crowds and unrelated animals. Subjects the scene names stay, however
many ("a troll and its cat").

The rest is in the words: the agent is asked to name in an art prompt
only the characters and creatures the card is about (its name, rules or
story), and to write art styles that say how pictures look, never what
is in them, with no example people, creatures or scenes. A style that
already has such examples is best rewritten without them ("a figure
against a broad, quiet shape" becomes "the subject against a broad,
quiet shape").

Between the scene and the style goes a framing ([Framing](#framing)),
only for a scene the app built itself.

### Framing

Left to themselves, image models draw most cards as a figure in side
profile at mid distance. So when a card has no `art_prompt` (the app
builds the scene from its name, type line and flavor text) and its style
has no `composition` notes, `art::framing` picks a framing for each
image, at random, from short lists of calm options: how far the camera
is (a close-up, a medium shot, a full figure, a wide shot with the
subject small in its world, a distant view), where it looks from (eye
level, three-quarter, slightly below, slightly above, head-on), where the
subject looks (at the viewer, away, up, down at something, mid-motion, at
something out of frame) and where it sits (off-center, framed by the
foreground, low under a big sky, on a diagonal, centered), as "Framing: a
wide shot, the subject small in a large environment; seen at eye level;
looking away into the distance; placed off-center on a rule-of-thirds
line; not a side-profile view."

- A written `art_prompt` (by you or the agent) gets no framing: it says
  how the scene is seen, in whatever words, and a random framing would
  contradict it. Nor does a style with `composition` notes, which owns
  the composition (every built-in style has them). Several images of such a
  card are all of the same prompt. The agent is asked to
  vary the framing in the art prompts it writes ([agent.md](agent.md)).
- The card's type line picks the lists: creatures and planeswalkers get
  all four; instants, sorceries, sagas and battles distances for an
  event, the angles and "any figures turned toward or away from the
  viewer, not in side profile"; artifacts and enchantments views of a
  thing; lands views of a place (a wide vista, an aerial view, low to the
  ground, a foreground detail, one landmark, a path leading in). Only
  creatures get a gaze.
- What an inline style already says is its own: "close-up", "low angle",
  "looking …" or "centered" keep that part, and the others are still
  picked. Choices that clash aren't put together (a small figure looking
  at the viewer or filling the frame).
- Several images of one card each get a different distance, angle,
  gaze and placement as far as the lists go, so they differ. Codex and
  mflux draw each image with its own prompt; OpenAI and fal.ai, which can
  draw several images of one prompt in a call, send a call for each
  different prompt, at the same time.

The prompt `art_prompt` shows (the AI Prompts page, the open card) has
the framing the card's name picks, so it stays the same; each generation
picks anew.

The style's reference images go with the request to backends that take
images (Codex, OpenAI; [art-styles.md](art-styles.md#reference-images)).

Help ▸ AI Prompts shows this prompt's fixed parts, the set's style with
its parts and the default style, and the whole prompt for the open card,
with the Codex backend's instructions ([agent.md](agent.md#the-ai-prompts-page)).

The image's shape follows the art window of the card's layout
(`card_render::Layout::for_card`): 632 × 468 (about 4:3) for M15 cards and
632 × 400 for planeswalkers, whose window in this renderer is wider, not
taller. Each backend asks for the size nearest that shape; the renderer
crops the rest (the Codex backend crops its images itself).

## Backends

`art::choose_backend` picks one when the workspace opens, and again when
the Settings tab's Art section or a key changes (`⌘,`,
[settings.md](settings.md); the sidebar's "with …" follows). It picks in
the background (`Workspace::pick_art_backend`): asking Codex whether it
draws (`codex features list`, `codex login status`) takes about a quarter
of a second, which the window no longer waits for before its first frame
(startup on a 400-card set went from about 0.52 to 0.25 s). Until the pick
is in, `art::deferred::Deferred` stands in and waits for it only if it's
asked to draw. The backend setting (`MTG_ART` overrides it):

| Art backend | Backend |
| --- | --- |
| `auto` (default) | Codex if `codex` is installed, signed in (a ChatGPT plan is enough) and has `image_generation` on, else OpenAI if there is an `OPENAI_API_KEY`, else fal.ai if there is a `FAL_KEY`, else mflux if `mflux-generate` is installed, else the placeholder |
| `openai` / `fal` / `codex` / `mflux` | That one (the placeholder, with a note on stderr, if it can't run) |
| `placeholder` | The placeholder |

- **OpenAI** (`art/openai.rs`): `POST https://api.openai.com/v1/images/generations`
  with `gpt-image-2.6-sunburst` (the OpenAI model setting; `gpt-image-2.6-flare`
  is faster, at the same price),
  `size` `1536x1024` for M15 and planeswalker cards, the OpenAI quality
  setting (`low`, `medium` by default, `high`, `xhigh`, `max`), PNG, `n` images in
  one request for each different prompt ([Framing](#framing)). At OpenAI's published prices (December 2026) a medium 1536 × 1024 image is
  about $0.034 (low $0.020, high $0.041, xhigh $0.074, max $0.165), plus
  the prompt and any reference images. Settings that name a model OpenAI
  has shut down (`gpt-image-1`, `gpt-image-1-mini`, `gpt-image-1.5`) move to
  the matching 2.6 model at launch, with a note in the status bar; a name in
  `MTG_OPENAI_IMAGE_MODEL` is used as it is. Reference images and photos
  are sent as a form, which OpenAI's stored edits (JSON only) don't keep;
  its [abuse logs](https://developers.openai.com/api/docs/guides/your-data)
  still apply, for up to 30 days.
- **fal.ai** (`art/fal.rs`): `POST https://fal.run/fal-ai/flux/dev`
  (the fal.ai model setting, e.g. `fal-ai/flux/schnell`) with `image_size` 1216 × 896
  (M15), `num_images` n (a request for each different prompt), PNG, the
  safety checker on; the images are then
  downloaded from the URLs in the answer. Flux dev is about $0.025 per
  megapixel (about 3 cents an image), schnell a tenth of that.
- **Codex** (`art/codex.rs`): the signed-in Codex CLI's built-in image
  generation, so a ChatGPT sign-in is enough and no API key is needed
  ("with Codex (ChatGPT)" in the sidebar). See [Codex](#codex) below.
- **mflux** (`art/mflux.rs`): the local [mflux](https://github.com/filipstrand/mflux)
  on Apple silicon, `mflux-generate --model schnell --steps 4 -q 8` at
  1024 × 752, once per image (the mflux model, steps and executable
  settings). Free, but `uv tool install mflux` and the first run's
  model download (many GB) come first, and an image takes from seconds to
  minutes.
- **Placeholder** (`art/placeholder.rs`): `card::art`'s gradients in the
  card's colors, a different one each time, after a short pause. No
  model, no cost; it shows how generation works.

The HTTP backends run `curl` (on every Mac), with the API key passed as a
header on stdin (`-H @-`), so it never shows in the process list; the
request body goes in a temporary file. Dropping the job (Cancel, closing
the project) kills the process.

### Codex

Codex is picked when `codex` is found (the codex executable setting, the `PATH`, or
`~/.bun/bin`, `/opt/homebrew/bin`, `/usr/local/bin`), `codex features
list` shows `image_generation` as `true` (it is stable and on by default
in codex-cli 0.170) and `codex login status` succeeds. Each image is one
run, with the prompt on stdin:

```sh
codex exec --json --skip-git-repo-check --ephemeral --sandbox read-only \
  -c 'approval_policy="never"' -c 'notify=[]' \
  -c mcp_servers.<each configured server>.enabled=false \
  --disable plugins --disable apps --disable hooks … \
  --enable image_generation --disable shell_tool --disable skill_search \
  -c 'developer_instructions="… Call your image generation tool exactly once …"' \
  -C <empty temporary folder> -
```

That is the agent's isolation (`docs/agent.md`) without the shell: the
user's MCP servers, plugins, apps, hooks and notify hook are off, and the
run works in an empty temporary folder in a read-only sandbox, so it can't
see or touch the set. The prompt is the card's art prompt with "Landscape
3:2 image." (or "Portrait 2:3", "Square") in front; Codex's image tool
draws only those three shapes, 1536 × 1024 for landscape.

`codex exec --json` sends no event for the image: it reports
`thread.started` with the thread's id, a short message and
`turn.completed`. Codex saves the image as
`$CODEX_HOME/generated_images/<thread id>/exec-<id>.png` (`~/.codex`
without `CODEX_HOME`), with `--ephemeral` too. A style's reference
images go as `--image=<file>` right after `exec`, with a sentence before
the prompt saying they show the style only. The backend reads it from
there, removes the folder, crops it to the art window's shape around the
center (cover fit: 1536 × 1024 becomes 1383 × 1024 for M15), scales it up
only if it is under 936 px tall (twice the 468 px window), and returns a
PNG.

An image takes about a minute (50 to 60 s when nothing holds it back).
Several images of one card run in two Codex processes at a time (the "images at once"
setting). Codex draws at most 3 at once for all cards and batches in the
app together (`art/gate.rs`); the next run starts when one ends. The
allowance below doesn't grow with more runs, so more would only wait.

The ChatGPT account's image allowance is about 5 images per 10 minutes.
When it is spent, Codex returns no error: the run just waits until the
window opens again. The arrival times of every image drawn on one day
showed it plainly: about 5 images, then nothing for about 8 minutes, then
5 more, the same at 6 at once, at 2 at once and from the app. So a long
run is throttled, not broken. A run is stopped only after 20 minutes (a
dead process) or when its job is canceled; one stopped after 20 minutes
is tried once more, and the job's error then says "Codex: … took longer
than 20 min and was stopped (tried twice)". A shorter limit would turn
the throttled waits into failures. Other failures aren't retried. One failed run doesn't
stop the others: the images that came are kept. The backend removes a
run's `generated_images/<thread id>` folder whether it made an image,
failed or was stopped (it learns the thread id from `thread.started`;
a run stopped before that leaves nothing it can name). Each run sends about 50,000 input
tokens (mostly cached) to the model that calls the tool, besides the image
itself; both count against the ChatGPT plan's Codex limits.
The art section's Codex model setting picks that model (default: Codex's
configured one), with the reasoning effort in Codex's config.

The agent goes first: while the agent answers in any chat (its follow-up
rounds included), no new Codex run starts (`art/gate.rs`). Both use the
same ChatGPT account, and art runs going at the same time slow an answer
down a lot (a one-line edit took over six minutes with four runs going,
15 seconds without). Runs already going finish; each next run (a retry
too) waits for its turn and starts once no chat waits for an answer; the
wait doesn't count against its 20 minutes, and canceling the job ends it.
The agent panel's status says what art does meanwhile ("Thinking… 0:42 ·
art is generating (3 images)"; [agent.md](agent.md#art-waits-for-the-agent)).
When Codex makes no image (a refusal, a usage limit), the job fails with
Codex's message (with every run's, each different one once, when none
made an image).

Without a window, `mtg-ai-set-creator generate-art <set-dir> <card.toml>
[n]` writes `n` new versions of a card's art with the backend the app
would pick (`MTG_ART=codex` to force Codex) and prints their paths and the
time taken. The card keeps its art.

`generate-art <set-dir> --missing [--dry-run] [--parallel N]` is the
batch without a window: it lists the cards (and faces) without art, with
the backend and the estimate, and unless `--dry-run` draws one image
each, `N` at a time (the "images at once" setting, else 2; nothing waits
for an agent here), printing each result
as it comes; each image becomes its card's art, as in the app. Cards with
no `art_prompt` are drawn from their name, type line and flavor text (the
CLI has no agent). It exits with 1 if any card got no art, printing the
command that draws just those again (`--only <card files>`). Two Codex
images at once took 46 s in testing.

`generate-art <set-dir> --all --style <id> [--use] [--filtered]` is Draw
All Art in a Style… without a window: every card face in the style, the
card filter's with `--filtered`, each image a new version or, with
`--use`, the card's art ([cli.md](cli.md#generate-art)).

### API keys

Paste the OpenAI or fal.ai key in the Settings tab's Art section (`⌘,`):
it is kept in the macOS Keychain, and the tab shows only "set ✓" or "not
set" ([settings.md](settings.md#api-keys)). `OPENAI_API_KEY` and
`FAL_KEY` in the environment override it. An app started from the
Finder, the Dock or Spotlight doesn't see what `~/.zshrc` exports (macOS
starts it from `launchd`, not a shell), so a key exported only there
works with `script/run` in a terminal but not otherwise; the Keychain
works both ways. The old `~/.config/mtg-ai-set-creator/keys.env` is still
read, and its keys are moved into the Keychain at launch. The app never
logs or shows a key.

## Adding a backend

Implement `art::ArtBackend` (`crates/app/src/art/mod.rs`):

```rust
pub trait ArtBackend: Send + Sync + 'static {
    fn name(&self) -> &str;   // shown in the sidebar
    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Vec<GeneratedImage>>>;
}
```

`ArtRequest` holds the prompt, the aspect (width / height), `n`, the
card's name and frame, and the style's reference images (override
`takes_references` to return `true` if the backend shows them to the
model). `generate` runs on the background executor;
dropping the future must cancel the work (`art::process::run` kills its
process on drop). Return PNG bytes; the workspace writes them
(`workspace/art_jobs.rs`). Then add it to `choose_backend`.
