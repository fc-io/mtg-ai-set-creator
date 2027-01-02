# Card rendering

The design for drawing a card as one finished image: what Cockatrice does,
the layout we draw to, and the plan. Phases 1 to 3 live in
`crates/card_render` ("Status" at the end); the app shows and exports
every card as its image.

Sources: Cockatrice `b5e5ba1` (2026-11-20), cockatrice.github.io (just the
landing page plus Doxygen output, nothing on rendering), MSE
Full-Magic-Pack (`data/magic-m15.mse-style/style`), Card Conjurer (Investigamer fork,
`js/frames/packM15Regular-1.js`, `js/creator-23.js`), andrewgioia/mana. Our code as it was then
(`crates/app/src/card_preview.rs`, `card_style.rs`, `render.rs` @ `eb809ef`; the first two are gone).

## (a) What Cockatrice does

**The model, confirmed from the code:** Cockatrice never lays out a card. It always shows a complete
scanned card image (from local disk or a URL). When there is no image, it paints a flat color fill
with the card name in plain text. It has no frame, mana or text-box code at all.

| Topic | File / symbol | Detail |
|---|---|---|
| Logical card size | `cockatrice/src/game_graphics/card_dimensions.h` | `constexpr int WIDTH = 72; HEIGHT = 102;` (scene units; the ratio 0.706 is slightly off the real 63/88 = 0.716) |
| Widget aspect | `interface/widgets/cards/card_info_picture_widget.h:34` | `static constexpr qreal ASPECT_RATIO = 1.396;` (88/63 = 1.397) |
| Corner radius | `game_graphics/board/abstract_card_item.cpp:128`, `card_info_picture_widget.cpp:245` | `0.05 * width`, only if the `roundCardCorners` setting is on; the image is clipped with `QPainterPath::addRoundedRect` + `setClipPath` |
| Paint | `AbstractCardItem::paintPicture` (`abstract_card_item.cpp:206`) | asks `CardPictureLoader::getPixmap(pixmap, card, translatedSize.toSize())`, so the pixmap is requested at the exact on-screen pixel size (`getTranslatedSize` maps through `combinedTransform`, so zoom is included); skips loading if `width <= 10`; `drawPixmap(boundingRect(), pixmap, …)` inside the rounded clip |
| Fallback | same, lines 234–258 + `cacheBgColor()` (l. 444) | `painter->setBrush(bgColor); drawPath(shape())`, then the name in white on an opaque black background, at `3*scale` px inset, `AlignTop\|AlignLeft\|TextWrapAnywhere`, font `themeManager->appFont(AppFont::CardText)` at `cardTextMaxSize()*scale` px. Colors: B `(0,0,0)`, U `(0,140,180)`, W `(255,250,140)`, R `(230,0,0)`, G `(0,160,0)`, M `(250,190,30)`, else `(230,230,230)` |
| Size cache | `CardPictureLoader::getPixmap` (`interface/card_picture_loader/card_picture_loader.cpp:158`) | Two-level `QPixmapCache`: full-res under `key`; scaled copy under `key + "_" + WxH`. Scaling is `bigPixmap.scaled(size*dpr, Qt::KeepAspectRatio, Qt::SmoothTransformation)` with `setDevicePixelRatio(dpr)`. A null pixmap caches failures, retried after `RETRY_FAILED_CARDS_SECS = 300` |
| Cache key | `libcockatrice_card/.../exact_card.cpp:57` | `"card_" + name + "_" + printingUuid` |
| Cache size | `libcockatrice_settings/.../cache_storage_settings.h:13` | `PIXMAPCACHE_SIZE_DEFAULT 2048` (MB); optional on-disk cache (`FILESYSTEM_CACHE` → `saveCardImageToLocalStorage`) |
| Detail widget | `CardInfoPictureWidget::paintEvent` (`card_info_picture_widget.cpp:207`) | rescales again to the widget's physical size (`size()*dpr`, KeepAspectRatio, Smooth), centers it, clips it to radius `0.05*targetW` |
| Local lookup | `card_picture_loader_local.cpp:136` `tryLoadCardImageFromDisk` + `card_picture_loader_local_schemes.h` | For each name variant, tried in order: the recursive **CUSTOM** index (`picsPath + "/CUSTOM/"`, `cache_settings.cpp:281`; keyed by both `baseName` and `completeBaseName`), then `pics/<SET>/<variant>`, then `pics/downloadedPics/<SET>/<variant>`, then `pics/downloadedPics/<variant>`. Any extension works (`setDecideFormatFromContent(true)`) |
| Name variants | `importSchemes()` | in order: `{name}_{providerId}`, `{name}_{set}_{collector}`, `{set}_{collector}_{name}`, `{name}_{set}`, `{name}`; each also tried with `-` in place of `_`. The name is the "corrected name": Windows-reserved characters are stripped (`card_info.cpp:156`) |
| URL templates | `CardPictureToLoad::transformUrl` (`card_picture_to_load.cpp:260`); defaults in `libcockatrice_settings/.../download_settings.cpp:14-21` | Tokens: `!name!`, `!name_lower!`, `!corrected_name!`, `!setcode!`, `!setname!`, `!sflang!`, `!localizedName!`, `!set:<prop>!`, `!prop:<prop>!`, `!set:uuid_substr_0_1!`. Values are percent-encoded; a template with a missing value is dropped. A per-printing `picurl` is tried first. Default: `https://cards.scryfall.io/large/!prop:side!/!set:uuid_substr_0_1!/!set:uuid_substr_1_1!/!set:uuid!.jpg`, then the Scryfall API by uuid, by multiverse id, Gatherer, then a fuzzy name lookup |

Lessons for us: (1) treat a card as **one finished image**; (2) cache it per exact physical size
(DPR included) and always downscale from the largest source with a smooth filter; (3) clip it to a rounded rect
of 0.05 × width (a real card's 1/8″ corner on 63 mm is 0.0504 w; we use 0.048); (4) keep a cheap, obvious
fallback while the image is being made.

## (b) Proposed architecture

**One renderer, one image.** `render_card(card, set, root) -> RgbaImage` always draws at a fixed
canonical size, **744 × 1039** (300 dpi; we already use this in `render.rs`), with a 2× variant
**1488 × 2078** for print and hi-DPI zoom. Every view (preview, zoom, set overview, Cockatrice export)
shows that image scaled smoothly and clipped to `0.05·w` corners, which is the Cockatrice model.
The gpui div layout in `card_preview.rs` goes away as a renderer; gpui only shows `img()`.

**`card_image` override.** If a card has `card_image = "path.png"` (a finished card: a scan or an
MSE/Card Conjurer export), show it unchanged, just like Cockatrice's CUSTOM folder, and export that
file. Use it when a card has a frame we don't draw (sagas, split, adventure, showcase, full-art lands) or the
designer has a finished render already. `art` stays the art-window picture for the procedural renderer.

In the editor, **Original** shows the supplied file without cropping. If it is missing or unreadable,
the tab says so rather than silently substituting a drawing. **Preview** renders a temporary copy
without `card_image`, so changes to text or art show immediately. Switching views does not edit the
file or change the image used for overviews, deck building, games, printing or export.

**Layout spec, M15 regular at 744 × 1039 (px, x,y,w,h).** These are measured from two independent
template specs: Card Conjurer (fractions of 1500×2100) and MSE m15 (375×523 px), both converted.
They agree to within about 4 px.

| Element | Card Conjurer → 744×1039 | MSE m15 → 744×1039 | Use |
|---|---|---|---|
| Black border | full card, ≈ 0.0473 w / 0.034 h inset to frame | – | border 35 px sides, 35 px top, ~50 px bottom incl. collector line |
| Title text box | 64, 54, 617, 56 | 63, 60, 613, 46 | **64, 56, 616, 50** |
| Mana cost | right edge 691, center-y ≈ 80, symbol Ø 35 | right 686, top 58, h 46 | right 688, symbols Ø 35, gap 2, drop shadow (−1, +3) |
| Art window | 57, 117, 631, 460 | 58, 117, 627, 459 | **57, 117, 630, 460** |
| Type line text | 64, 588, 617, 56 | 63, 588, 615, 40 | **64, 590, 616, 48** |
| Set symbol | right 685, center-y 614, h 43, max w 89 | – | right 685, cy 614, h 43 |
| Rules text box | 64, 655, 616, 299 | 58, 650, 623, 306 | **64, 655, 616, 299** (inner padding 8) |
| P/T frame plate | 563, 919, 140, 76 | 542, 926, 161, 83 | **563, 919, 140, 76** |
| P/T text | 590, 937, 102, 39 | 567, 932, 119, 56 | 590, 937, 102, 39, centered |
| Collector / artist | 48, 992, 648, 18 | – | 48, 992, 648, 18 (two lines on M15: 980–1015) |

Font sizes (em, px at 744 w): title ≈ 40 (CC 0.0381 h), type ≈ 34 (0.0324 h), rules ≈ 38 max (0.0362 h)
shrinking to fit, P/T ≈ 39, collector ≈ 18. MSE uses 16/13/14 px at 375 w (≈ 32/26/28 px). The two specs
use different fonts with different em sizes, so tune the final values against reference overlays (d).
Store all this as data, e.g. `layouts/m15.toml`, in canonical pixels. Planeswalker, saga and similar
frames become further layout files.

**Layers (bottom → top), each an asset we own or a procedural fill drawn to that spec:**
1. border (black/white/silver/borderless) with rounded corners; 2. frame body per color
(W U B R G M A L C; gold/hybrid by masked blending of two frames, Card Conjurer-style masks:
Pinline, Title, Type, Rules, Frame, Border); 3. art image `cover`-fitted into the art window;
4. title/type bars and text box plates with bevels; 5. legendary crown; 6. P/T plate; 7. text,
mana symbols, set symbol and collector line.
Assets go in `assets/frames/m15/<color>_<layer>.png` at 1488×2078 (or SVG), **drawn by us**.
WotC frame art is copyrighted, and Card Conjurer and MSE ship it without a license, so we must not copy
their PNGs; their *coordinates* are just measurements of a public layout. In the meantime our
current procedural `card::texture` + gradients can fill the same boxes.

**Text.** Use real shaping with embedded fonts. Rules text is laid out as rich text with inline mana
glyphs sized to cap height. Shrink the font in 0.5 px steps until it fits the box (MSE/Card Conjurer both do this;
our `fit_text_size` only estimates character counts). Title and type line shrink on one line; flavor is italic
after a rule; short text is centered vertically.

**Art.** The art drawn is `RenderOptions::art_override` (one of the card's art versions, as the print
cycles them), else the card's `art`, else the image in `card art/` matching its name
(`card_render::resolved_card`, `card::art_versions::primary_art`; `docs/card-format.md`, "Art versions").

**Cache (like `QPixmapCache`).** The key is `blake3(card data, its art resolved as drawn + set meta + art/card_image size and
mtime + layout + RENDERER_VERSION)`. Level 1 is the canonical RgbaImage, in memory (LRU) and on disk
(`~/Library/Caches/mtg-ai-set-creator/cards/<hash>.qoi`). Level 2 is `(hash, physical w×h)`, downscaled with
a Lanczos3/CatmullRom filter (`fast_image_resize` or `image::imageops`), handed to gpui as `Arc<RenderImage>`;
a grid's copies are also kept on disk as thumbnails (`docs/development.md`, "Card images").
Render on a background executor and show the old image (or a Cockatrice-style color plus name
placeholder) until the new one is ready. An edit invalidates the image by its hash.

**Licenses (assets we might use):**
- andrewgioia/mana: the **font is SIL OFL 1.1** and the CSS/LESS/Sass are MIT, but its README says "All mana,
  tap, and card type symbol images are copyright Wizards of the Coast". It is fine for a free fan tool under
  the WotC Fan Content Policy. Its `svg/` folder gives a clean glyph per symbol, which we put on our own colored
  circles.
- Scryfall `/symbology` SVGs and card images: provided free under the Fan Content Policy, but Scryfall's
  API terms forbid paywalling, plain repackaging/proxying, and altering card images. The symbols are still WotC IP.
  Better to bundle the mana font than to hotlink Scryfall at runtime. Never use Scryfall images for our custom cards.
- Beleren and MPlantin are proprietary (MSE's "Magic - Fonts" folder is not redistributable). OFL
  substitutes: **rules: Crimson Pro or EB Garamond** (Plantin-like old style, with italic);
  **title/type/P-T: Cinzel Bold, or Spectral SemiBold/Bold** (Beleren-ish wedge serif; Spectral SC
  for small caps); **collector line: Source Sans 3 / Inter** (in place of Gotham/Relay). All OFL, embeddable with
  `include_bytes!`. Our current `Palatino` is a macOS system font and can't be bundled.
- MSE templates and Card Conjurer have no license file, so use them only as measurement references.

## (c) How to do it in Rust

| Option | Pros | Cons |
|---|---|---|
| **A. Keep gpui offscreen** (today's `render.rs`: hidden window, capture, crop) | already works; no new deps | needs a window and Metal (no headless CI); CoreText shaping and font fallback vary by machine, so pixels drift; no real masks or blend modes; shadows/bevels are approximations; text measurement is the hacky `bold_width`; slow per card |
| **B. Dedicated rasterizer**: `tiny-skia` (paths, gradients, masks, blend modes, AA) + `resvg/usvg` (SVG frames, symbols) + `cosmic-text` (rustybuzz shaping, wrapping, rich spans, italics, glyph cache via swash) + `image`/`fast_image_resize` | pure Rust, CPU, deterministic (embedded fonts, no system fallback), so golden tests are byte-stable on every OS and in CI; runs on any thread; exact layout boxes; the same code produces export and preview | new crate (~1.5–2.5k LOC); we write our own text fitting; 1488×2078 renders take ~20–60 ms per card, which the cache hides |
| C. `fontdue` / `ab_glyph` instead of cosmic-text | smaller, simpler | no shaping (no kerning/ligatures beyond basic kern tables) and no line breaking, so more of our own code |

**Recommendation: B.** Make a new crate `crates/card_render` with no gpui dependency:
`fn render(card, set, root, layout, scale) -> tiny_skia::Pixmap`, modules `layout`, `frame`, `text`,
`symbols`, `cache`. The gpui app converts it to `RenderImage` (BGRA) and shows it with
`img(...).object_fit(Contain)` inside a `rounded(0.05*w).overflow_hidden()` div. `render.rs` then
just writes PNGs, and the hidden-window capture can be deleted. Glyphs come from cosmic-text
`SwashCache::with_pixels` (or outlines turned into tiny-skia paths for exact AA). Symbols: usvg tree → `resvg::render`
into a sub-pixmap at the exact size.

## (d) Pixel-perfect verification

1. **Layout references.** Keep a local folder (git-ignored, not redistributed) of real M15 card scans
   at 744×1039. A debug overlay (`MTG_DEBUG_OVERLAY=1` or a toolbar toggle) draws our render over the
   reference at 50% (onion skin), with a slider and a "difference" blend. It also outlines every layout box
   from `m15.toml` with its name. That is how we tune the boxes and font sizes above.
2. **Golden tests.** In `crates/card_render/tests/golden/`, about 15 fixture cards (each color, gold,
   artifact, land, legendary, P/T, planeswalker, long text, no art, borderless) with committed
   expected PNGs. The test renders each, compares it with **`image-compare`** (MIT; RMS + SSIM), and fails if
   SSIM < 0.995 or more than 0.1% of pixels differ by over 8/255 per channel. On failure it writes
   `actual.png` and `diff.png` (red = changed pixels) next to the golden. `UPDATE_GOLDEN=1` re-blesses.
   (`dssim` is AGPL-3.0, so avoid it unless that license is OK.) With embedded fonts the output should be
   identical across machines, so the tolerance only absorbs AA changes after a dependency bump.
3. **Unit tests** on the layout: text fitting never overflows its box; the title shrinks before it overlaps
   the mana cost; symbols sit on the baseline.

## (e) Phased plan

1. **Foundation (renderer crate and cache).** Add `card_render` with tiny-skia + cosmic-text + resvg,
   embedded OFL fonts, `layouts/m15.toml` with the boxes above, and a flat-color frame. It renders title,
   cost (mana-font glyphs on circles), art cover-fit, type line, set symbol, rules text with fitting,
   P/T and collector line. Add `card_image` override support. The gpui preview, overview and export all
   show the cached image (two-level cache, smooth downscale, 0.05·w corners). Delivers: one source of truth
   and a headless export.
2. **Verification harness.** Golden tests with image-compare, diff PNGs, the onion-skin/box overlay in
   the app, and tuning of boxes and font sizes against reference scans until the overlay lines up within about 2 px.
   Delivers: measurable accuracy.
3. **Frame art.** Our own layered frame assets per color (PNG/SVG at 1488×2078: border, frame,
   pinline, title/type bars, text box, P/T plate, crown), Card Conjurer-style masks for gold and hybrid
   blends, bevels and shadows drawn in tiny-skia, white/silver/borderless borders.
   Delivers: cards that look printed.
4. **More frames and polish.** Planeswalker (loyalty abilities, badge), saga, split/adventure layouts
   as more layout files; flavor bar, italic reminder text, watermark, 2× print export with bleed;
   re-render in the background when a file is saved. Delivers: full coverage and print-ready output.

## Status

Phases 1 to 3 are in `crates/card_render`, and the app uses it
everywhere, as designed in (b): the preview, its zoom and the set
overview show the cached image (`crates/app/src/card_image/`, described
in `docs/development.md`, "Card images"), the exports and the `render`
subcommand write it, and the gpui div renderer and the hidden-window
capture are gone. The layout overlay of (d) is in the app
(`card_tab/overlay.rs`; `MTG_DEBUG_OVERLAY=1` or `⌥⌘⇧L`): boxes with
names, and `<set>/reference/<card>.png` onion-skinned at an opacity set
with `⌥⌘[` / `⌥⌘]` (no "difference" blend yet).

```rust
let image = card_render::render(&card, &set, root, &RenderOptions { scale: 2 })?;
let key = card_render::cache_key(&card, &set, root, &opts); // blake3, for the cache
```

`render` returns an `RgbaImage` of 744 × 1039 (1488 × 2078 at scale 2),
transparent outside the 0.05 × width corners, drawn with the set's **card
template** (`docs/templates.md`): `<set>/template/` over the default built
into the binary (`template-default/`). It takes about 27 ms per card at 1×
and 100 ms at 2× (release, M-series Mac; `card-render --repeat 3`), gold
and two-color frames about 1.6 × that; the first card of a frame color
also decodes that color's PNGs (about 50 ms at 1×, 120 ms at 2×). Drawn
procedurally, it took 34 ms and 200 ms. `card-render <set-dir> <out-dir>
[--scale 2] [--sheet sheet.png] [card …]` writes PNGs without the app.

- **Layout**: the template's `layouts/m15.toml`, the table above tuned against printed
  M15 cards (Serra Angel DOM, Lightning Bolt A25): a 28 px border, plates
  from x 40 to 704, title 36 px, type line 31 px, rules 36 px shrinking in
  0.5 px steps to 12 px, and the printed M15 P/T box (582.5, 929, 121 × 54;
  measured with its light, [templates.md](templates.md#the-pt-box-and-level-badge)).
- **Planeswalkers**: the template's `layouts/planeswalker.toml`, picked by
  `Template::layout_for` for any card whose type line says Planeswalker: a shorter art window (400 px), a text box 392 px tall
  with one row per paragraph (`rows = true`; the space left over shared
  between rows, shaded in turn), the cost badges centered on the frame's
  left edge (`[loyalty]`) and the loyalty shield at the bottom right. Four
  long abilities fit at about 29 px.
- **Template** (phase 3, `template/`, `compose.rs`): the frame is the
  template's `[[layers]]` stacked bottom to top: the marble body
  (`frames/<key>/frame.png`, the whole card), the border, the art, the
  art window's edge, the crown, the title and type plates, the text box,
  the P/T plate and the loyalty shield. Each part image is placed on its
  layout box (nine-slice, so the planeswalker layout's taller text box
  keeps its bevel). The images are ours: `card-render bake-template`
  (`src/bake/`) draws the procedural frame that phase 3 drew at render
  time (`look.rs`'s colors per frame W U B R G, gold, artifact,
  colorless and land: marble, pinline, plate gradient, edge and
  parchment; marble, grain and parchment computed at 2×) into 1488 × 2078
  PNGs. The set symbol (`set_symbol.rs`) is the SVG named by
  `symbol = "path.svg"` in set.toml (or a card's `set_symbol` ending in
  `.svg`, or the template's `set-symbol/symbol.svg`), drawn as a
  silhouette filled with the template's rarity colors inside an outline;
  without one, the template's gem for the rarity (`set-symbol/<rarity>.svg`).
  Lands are tinted toward the colors they make (basic land types and
  the symbols after "Add"; "any color" is gold): the land frame with the
  color's images over it at each layer's `land_tint`.
- **Several colors** (`look::Scheme`, `blend.rs`): a two-color card is
  gold with its pinlines blended left → right between the colors
  (through each part's `masks/pinline/<part>.png` and `masks/split.png`),
  in wheel order (WU, UB, BR, RG, GW; WB, UR, BG, RW, GU); a card whose
  colored symbols are all hybrid, or a land making two colors, gets
  every frame layer mixed from each color's through `masks/split.png`,
  which fades across the middle fifth. A card's `color` can ask for up to
  five colors, blended `vertical`, `radial` or `overlay`, and for a
  colored artifact (artifact trim, colored plates and pinlines), as
  Magic Set Editor draws them ([templates.md](templates.md#colors-lands-and-artifacts)).
- **Text** (`text.rs`): cosmic-text shaping with embedded fonts only, so
  output is the same on every machine. Rules text wraps and shrinks until
  it fits and keeps clear of the P/T box; short text is centered
  vertically; reminder text in parentheses is italic; `+1/+0` doesn't
  break; flavor text is italic after a thin line, its attribution (`—Name`)
  right-aligned; title and type line
  shrink to one line beside the cost and set symbol. Basic lands
  whose text is just the mana reminder show the mana symbol, large.
  `fit.rs` asks the same fitting without drawing whether a card's name,
  type line and text fit at a readable size (60% of the normal size, not
  the layout's smallest), for the agent's check of its changes
  ([agent.md](agent.md#checking-the-agents-changes)).
- **Symbols** (`symbols.rs`): the template's SVGs, one per symbol
  (`symbols/w.svg`, `2.svg`, `wu.svg`, `2r.svg`, `gp.svg`, `t.svg`, …),
  rasterized by resvg; bolder ones from `symbols/small/` when drawn under
  42 px. For title costs, [`symbols/cost/`](templates.md#mana-symbols)
  enlarges the numbers and five color emblems without changing the
  circles, spacing or rules text. The SVGs were baked from our circles and splits with the
  Mana font's glyph outlines: colors, generic numbers, X/Y/Z, C, S, T, Q,
  E, hybrid, two-hybrid, Phyrexian and Phyrexian hybrid. Costs get a
  shadow of the symbol's shape; symbols in rules text are 0.82 em across
  (about 1.4 × the cap height), with a thin dark rim inside their edge
  (the template's `cost_shadow` and `text_rim`). `card-render …
  --symbols symbols.png` draws every symbol in a test sheet
  (`card_render::symbol_sheet`).
- **Fonts**: the template's text styles (`[text.*]`: font file, weight,
  color, shadow), loaded into the font system once per file. The default:
  Spectral Bold for title, type and P/T (its wedge serifs are the nearest
  OFL match to Beleren that has lower case; Cinzel is caps only), Petrona
  regular and italic for rules and flavor (of the OFL serifs measured,
  the nearest to print's MPlantin in cap height, x-height and width:
  printed lines break where ours do; set a little lighter, and tracked
  in a little, the italic more, to match), Source Sans 3 for the
  collector line (set wide, as printed) and Spectral SC Bold for the
  artist's name in small caps.
- **`card_image`**: shown cover-fitted to the canonical size with the
  corners clipped; a missing file falls back to the drawn card.

Bundled assets and their licenses: the default template
(`crates/card_render/template-default/`, `LICENSE.md` there and
`docs/templates.md`, "Licenses"): the frame images, masks, badges and
gems are our own, baked by our code; Spectral, Spectral SC, Petrona and
Source Sans 3 are SIL OFL 1.1 (`fonts/OFL-*.txt`); the symbol SVGs use glyph
outlines of the Mana font by Andrew Gioia, SIL OFL 1.1
(`assets/mana/LICENSE.md`; the symbol shapes themselves are Wizards of
the Coast's, used under the Fan Content Policy). `assets/mana/mana.ttf`
stays in the crate: the baker reads its glyphs, and its advance holds a
symbol's place in running text.

Still to do: saga, split, adventure and other frames as layout files
(phase 4), white/silver-border variants of the frame art, a translucent
planeswalker text box over the art, the
overlay's difference blend and the planeswalker boxes in it.

Cards draw in parallel: each render takes a font system of its own from a
pool (`text::fonts`; cosmic-text's `FontSystem` and swash cache need
`&mut`, so they aren't shared), and the template's caches (images, SVG
trees, placed frames, symbols) lock only to look up or insert. The pool
holds as many font systems as cards were ever drawn at once (a few MB
each). Fonts give the same glyphs whichever system draws them, so a card
is the same bytes drawn alone or beside others (tested in `parallel.rs`).
`card_render::parallel` has the thread count (a core per card but one)
and an ordered parallel map, which the `render` export uses; print jobs
draw on as many threads, at most 6 at once at high quality (2×), for
memory.

A placed frame or a blended one (the template's `placed` and `made`
caches, `template/place.rs`) is made once: a thread asking for one
another thread is making waits for it, rather than making it again, and
its bytes count once toward the cache's budget. Before, eight threads
warming a set each resized the same frames, and the doubled count cleared
the cache at half its budget.

Layers, symbols and the art are drawn over the card by `over.rs`, not
tiny-skia's `draw_pixmap`: a pixmap pattern samples with a `gather` stage
tiny-skia's integer pipeline lacks, so it drew every pixel in f32 through
its stage chain, over half a card's render time. `over::draw` and
`draw_masked` do the same f32 arithmetic in the same order and give the
same bytes (tested against `draw_pixmap` for every pixel value; the few
cases they don't cover go to tiny-skia). On the sample set (the
`card_render` perf guard, warm) a side took 33.5 ms before both and
11 ms after; `render` of a 400-card set took 18.3 s of CPU before and
7.3 s after.
