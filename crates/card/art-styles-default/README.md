# Art styles

Each `.toml` file here is one style that generated art can be drawn in.
The file's name (without `.toml`) is the style's id.

- **The set's default** is `art_style` in `set.toml`: a style id
  (`art_style = "classic-painterly"`). Older sets that wrote a sentence
  there ("oil painting, muted palette") keep working: text that isn't a
  style id is used as the style itself.
- **A card or a face** can use another style with its own `art_style`
  line (`art_style = "ukiyo-e"`), set from the card sidebar's Style menu.
- **Built-in styles** come with the app. A new set gets a copy of each;
  editing a copy changes the style for this set only, and deleting it
  brings back the built-in. Set ▸ Copy Default Art Styles into Set adds
  any that are missing, without touching the ones that are here.
- **Your own styles**: add a file, or make a blank one or a copy on the
  Create New Art Style page (Set ▸ Create New Art Style…).

## A style file

```toml
name = "Watercolour"
description = "One line, shown in menus."
prompt = "The style itself: medium, technique, lighting, era…"
avoid = "What the picture must not have."
palette = "Optional colour notes."
mood = "Optional mood notes."
composition = "Optional composition notes."
references = ["references/example.jpg"]   # optional, images in references/
```

A style describes how pictures look (medium, line, palette, light,
mood, composition, texture), never what is in them: people, creatures or
animals it names as examples get drawn into every card. A card's own
`art_prompt` says who and what is in its picture, extra characters
included when the card needs them.

Reference images go in `art styles/references/`. Backends that can take
an image (Codex, OpenAI) are shown them as a guide to the look; the
others ignore them.
