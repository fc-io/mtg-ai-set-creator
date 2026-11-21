# Generated art

A card's art can be drawn by an image model. Each image becomes a new
version of the card's art (`art/<card>-<n>.png`, the "Art versions" in
the card sidebar; see `docs/card-format.md`), so nothing is overwritten.

## In the app

The card sidebar's "Art versions" section has **Generate art** (one
image) and **Generate 4**, with the backend in use named under them. While
a job runs, its versions show as pulsing "Generating…" tiles after the
existing ones; a click on one cancels its job. When the images arrive they
are written as the next free versions (numbers are taken when the job
starts, so two jobs for one card don't collide) and the tiles become
thumbnails. A failure shows its message in red above the tiles, and the
tiles turn into "Failed"; a click dismisses them.

A new version becomes the card's art only when the card has no real art
yet: no `art`, a missing file, or placeholder art (`card::art::is_placeholder`:
an image of exactly the placeholder's 548 × 400). Otherwise the card keeps
its art, and a click on a thumbnail picks another.

The agent can ask for art too, with a `generate_art` action
(`{"type": "generate_art", "filename": "serra_angel.toml", "n": 1}`, 1 to 4
images, at most 8 per reply; `docs/agent.md`). Its chip says "Generating
art for …" and the images arrive in the card's sidebar as above. The card
sidebar's agent quick action "Art prompt + art" asks the agent to write an
`art_prompt` and then generate one image. The stub agent understands
"generate art" and "generate 3 arts" for the open card. An action can only
name an existing card, so art for a card the same reply creates has to be
asked for in the next message.

## The prompt

`art::prompt::art_prompt` joins:

1. the card's `art_prompt`, or without one its name, type line and
   flavor text;
2. the set's `art_style` from `set.toml` (for example `art_style =
   "Oil painting, dramatic light, muted palette"`), or a default Magic-art
   style;
3. "Wide landscape composition" (or "Tall portrait" for an art window
   taller than wide), and an instruction to fill the image with one
   illustration with no text, letters, border, frame or card template,
   since the renderer draws the frame.

The image's shape follows the art window of the card's layout
(`card_render::Layout::for_card`): 632 × 468 (about 4:3) for M15 cards and
632 × 400 for planeswalkers, whose window in this renderer is wider, not
taller. Each backend asks for the size nearest that shape; the renderer
crops the rest.

## Backends

`art::choose_backend` picks one when the workspace opens:

| `MTG_ART` | Backend |
| --- | --- |
| unset | OpenAI if there is an `OPENAI_API_KEY`, else fal.ai if there is a `FAL_KEY`, else mflux if `mflux-generate` is installed, else the placeholder |
| `openai` / `fal` / `mflux` | That one (the placeholder, with a note on stderr, if it can't run) |
| `placeholder` | The placeholder |

- **OpenAI** (`art/openai.rs`): `POST https://api.openai.com/v1/images/generations`
  with `gpt-image-1` (`MTG_OPENAI_IMAGE_MODEL`, e.g. `gpt-image-1-mini`),
  `size` `1536x1024` for M15 and planeswalker cards, `quality`
  `MTG_ART_QUALITY` (`low`, `medium` by default, `high`), PNG, `n` images in
  one request. At OpenAI's published prices a medium 1536 × 1024 image is
  about $0.06 (low about $0.02, high about $0.25).
- **fal.ai** (`art/fal.rs`): `POST https://fal.run/fal-ai/flux/dev`
  (`MTG_FAL_MODEL`, e.g. `fal-ai/flux/schnell`) with `image_size` 1216 × 896
  (M15), `num_images` n, PNG, the safety checker on; the images are then
  downloaded from the URLs in the answer. Flux dev is about $0.025 per
  megapixel (about 3 cents an image), schnell a tenth of that.
- **mflux** (`art/mflux.rs`): the local [mflux](https://github.com/filipstrand/mflux)
  on Apple silicon, `mflux-generate --model schnell --steps 4 -q 8` at
  1024 × 752, once per image (`MTG_MFLUX_MODEL`, `MTG_MFLUX_STEPS`,
  `MTG_MFLUX_BIN`). Free, but `uv tool install mflux` and the first run's
  model download (many GB) come first, and an image takes from seconds to
  minutes.
- **Placeholder** (`art/placeholder.rs`): `card::art`'s gradients in the
  card's colours, a different one each time, after a short pause. No
  model, no cost; it shows how generation works.

The HTTP backends run `curl` (on every Mac), with the API key passed as a
header on stdin (`-H @-`), so it never shows in the process list; the
request body goes in a temporary file. Dropping the job (Cancel, closing
the project) kills the process.

### API keys

A key is read from the environment, else from
`~/.config/mtg-ai-set-creator/keys.env` (`MTG_KEYS_FILE` points
elsewhere):

```sh
OPENAI_API_KEY=sk-…
FAL_KEY=…
```

An app started from the Finder, the Dock or Spotlight doesn't see what
`~/.zshrc` exports (macOS starts it from `launchd`, not a shell), so a key
exported only there works with `script/run` in a terminal but not
otherwise; the keys file works both ways. The app never logs or shows a
key.

## Adding a backend

Implement `art::ArtBackend` (`crates/app/src/art/mod.rs`):

```rust
pub trait ArtBackend: Send + Sync + 'static {
    fn name(&self) -> &str;   // shown in the sidebar
    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Vec<GeneratedImage>>>;
}
```

`ArtRequest` holds the prompt, the aspect (width / height), `n`, and the
card's name and frame. `generate` runs on the background executor;
dropping the future must cancel the work (`art::process::run` kills its
process on drop). Return PNG bytes; the workspace writes them
(`workspace/art_jobs.rs`). Then add it to `choose_backend`.
