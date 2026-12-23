//! Text: the embedded fonts, shaping with cosmic-text, fitting text to its
//! box, and drawing glyphs on the canvas. Layout happens in canonical
//! pixels; glyphs are rasterized at the canvas's scale.

use std::collections::HashMap;
use std::sync::Mutex;

use card::mana::{self, Piece, Symbol};
use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, Wrap, fontdb,
};

use crate::canvas::Canvas;
use crate::layout::{Box2, Rules};
use crate::template::Template;
use crate::template::manifest::TextStyle;

/// The mana symbols' glyphs (andrewgioia/mana): only the advance of one
/// stands in for a symbol in running text; the symbols themselves are the
/// template's SVGs.
pub const MANA_FONT: &[u8] = include_bytes!("../assets/mana/mana.ttf");

/// Where a symbol in running text stands in: a mana-font glyph whose
/// advance is sized to the symbol, then drawn over by the symbol itself.
const PLACEHOLDER: &str = "\u{e600}";

/// A text element, each with its style in the template's `[text]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Title,
    Type,
    Pt,
    Loyalty,
    Rules,
    RulesItalic,
    Collector,
    Artist,
    Prompt,
    /// The other face's P/T on a double-faced card's front.
    BackPt,
    /// The set's legal line in the collector line.
    Legal,
    /// A modal double-faced card's hint banner's mana ability.
    Hint,
    /// A token's name, in small caps.
    TitleSc,
}

impl Face {
    const ALL: [Face; 13] = [
        Face::Title,
        Face::Type,
        Face::Pt,
        Face::Loyalty,
        Face::Rules,
        Face::RulesItalic,
        Face::Collector,
        Face::Artist,
        Face::Prompt,
        Face::BackPt,
        Face::Legal,
        Face::Hint,
        Face::TitleSc,
    ];

    pub fn style(self, template: &Template) -> &TextStyle {
        let text = &template.manifest.text;
        match self {
            Face::Title => &text.title,
            Face::Type => &text.type_line,
            Face::Pt => &text.pt,
            Face::Loyalty => &text.loyalty,
            Face::Rules => &text.rules,
            Face::RulesItalic => &text.rules_italic,
            Face::Collector => &text.collector,
            Face::Artist => &text.artist,
            Face::Prompt => &text.prompt,
            Face::BackPt => &text.back_pt,
            Face::Legal => &text.legal,
            Face::Hint => &text.hint,
            Face::TitleSc => &text.title_sc,
        }
    }
}

/// A font loaded into the font system, as text asks for it.
#[derive(Clone, Copy, Debug)]
struct FontRef {
    family: &'static str,
    weight: Weight,
    style: Style,
    /// Cap height, in ems.
    cap: f32,
    /// Extra space after each letter, in ems (negative: tighter).
    tracking: f32,
}

pub struct Fonts {
    pub system: FontSystem,
    pub swash: SwashCache,
    /// The placeholder glyph's advance, in ems.
    placeholder_em: f32,
    /// Fonts loaded, by their bytes' hash.
    loaded: HashMap<blake3::Hash, FontRef>,
    /// Each face's font, for the template in use.
    faces: HashMap<Face, FontRef>,
    /// The template `faces` is for.
    template: Option<blake3::Hash>,
    /// Shape lines centered (a token's rules text) while set.
    center: bool,
}

/// Font systems not in use. Each render takes one for itself
/// ([`fonts`]), so cards draw in parallel; there are as many as cards have
/// ever been drawn at once.
static POOL: Mutex<Vec<Fonts>> = Mutex::new(Vec::new());

/// A font system with the mana font and the default template's fonts.
fn new_fonts() -> Fonts {
    let mut db = fontdb::Database::new();
    db.load_font_data(MANA_FONT.to_vec());
    let mana = ttf_parser::Face::parse(MANA_FONT, 0).expect("the mana font parses");
    let glyph = mana.glyph_index('\u{e600}').expect("the mana font has W");
    let advance = mana.glyph_hor_advance(glyph).unwrap_or(mana.units_per_em());
    let mut fonts = Fonts {
        system: FontSystem::new_with_locale_and_db("en-US".into(), db),
        swash: SwashCache::new(),
        placeholder_em: advance as f32 / mana.units_per_em() as f32,
        loaded: HashMap::new(),
        faces: HashMap::new(),
        template: None,
        center: false,
    };
    fonts.use_template(&Template::builtin());
    fonts
}

/// A font system for this thread's use until dropped: shaping and the
/// glyph cache need `&mut`. Its fonts are the default template's or the
/// last one's it was used with; call [`Fonts::use_template`]. Fonts give
/// the same glyphs whichever system draws them, so a card's image doesn't
/// depend on which it got.
pub fn fonts() -> FontsGuard {
    let pooled = POOL.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).pop();
    FontsGuard(Some(pooled.unwrap_or_else(new_fonts)))
}

/// A font system taken from the pool, given back when dropped.
pub struct FontsGuard(Option<Fonts>);

impl std::ops::Deref for FontsGuard {
    type Target = Fonts;

    fn deref(&self) -> &Fonts {
        self.0.as_ref().expect("held until dropped")
    }
}

impl std::ops::DerefMut for FontsGuard {
    fn deref_mut(&mut self) -> &mut Fonts {
        self.0.as_mut().expect("held until dropped")
    }
}

impl Drop for FontsGuard {
    fn drop(&mut self) {
        if let Some(fonts) = self.0.take() {
            POOL.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(fonts);
        }
    }
}

impl Fonts {
    /// Takes the text styles' fonts from `template`, loading any not
    /// loaded yet. A font that doesn't load keeps the default's.
    pub fn use_template(&mut self, template: &Template) {
        if self.template == Some(template.fingerprint) {
            return;
        }
        let builtin = Template::builtin();
        for face in Face::ALL {
            let style = face.style(template);
            let font = self.load(template, &style.font).or_else(|| self.load(&builtin, &face.style(&builtin).font));
            if let Some(font) = font {
                self.faces.insert(face, FontRef { weight: Weight(style.weight), tracking: style.tracking, ..font });
            }
        }
        self.template = Some(template.fingerprint);
    }

    /// Loads the font file `rel` of `template` (once per distinct file).
    /// A new file with the family, weight and style of one loaded before
    /// replaces it, so an edited font is the one used.
    fn load(&mut self, template: &Template, rel: &str) -> Option<FontRef> {
        let bytes = template.font(rel)?;
        let hash = blake3::hash(&bytes);
        if let Some(font) = self.loaded.get(&hash) {
            return Some(*font);
        }
        let face = ttf_parser::Face::parse(&bytes, 0).ok()?;
        let cap = face.capital_height().unwrap_or(face.ascender() * 7 / 10) as f32 / face.units_per_em() as f32;
        let db = self.system.db_mut();
        let ids = db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(bytes)));
        let info = db.face(*ids.first()?)?;
        let family = info.families.first()?.0.clone();
        let (weight, style) = (info.weight, info.style);
        // The same family, weight and style from other bytes goes.
        let stale: Vec<_> = db
            .faces()
            .filter(|other| {
                !ids.contains(&other.id)
                    && other.weight == weight
                    && other.style == style
                    && other.families.iter().any(|(name, _)| *name == family)
            })
            .map(|other| other.id)
            .collect();
        for id in stale {
            db.remove_face(id);
        }
        self.loaded.retain(|_, font| font.family != family || font.style != style);
        let font =
            FontRef { family: Box::leak(family.into_boxed_str()), weight: Weight(weight.0), style, cap, tracking: 0. };
        self.loaded.insert(hash, font);
        Some(font)
    }

    fn font(&self, face: Face) -> FontRef {
        self.faces
            .get(&face)
            .or_else(|| self.faces.get(&Face::Rules))
            .copied()
            .expect("the default template's fonts load")
    }

    fn attrs(&self, face: Face) -> Attrs<'static> {
        let font = self.font(face);
        let attrs = Attrs::new().family(Family::Name(font.family)).weight(font.weight).style(font.style);
        if font.tracking != 0. { attrs.letter_spacing(font.tracking) } else { attrs }
    }

    /// `face`'s cap height, in ems.
    pub fn cap_height(&self, face: Face) -> f32 {
        self.font(face).cap
    }
}

/// A piece of rich text.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text { text: String, italic: bool },
    Symbol(Symbol),
}

/// A paragraph of the text box.
#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub spans: Vec<Span>,
    /// A planeswalker ability's cost: `+2`, `−1`, `0`.
    pub loyalty: Option<String>,
    pub flavor: bool,
    /// The flavor's attribution (`—Name`): the quote's next line, at the
    /// left, as printed.
    pub attribution: bool,
}

/// `+2: Draw…` → (`+2`, `Draw…`). Hyphens and en dashes become minus signs.
pub fn loyalty_cost(paragraph: &str) -> Option<(String, &str)> {
    let (cost, rest) = paragraph.split_once(':')?;
    let cost = cost.trim();
    let (sign, number) = match cost.chars().next()? {
        '+' => ("+", &cost[1..]),
        '-' | '−' | '–' => ("−", &cost[cost.chars().next()?.len_utf8()..]),
        _ => ("", cost),
    };
    let number_ok = number == "X" || (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    (number_ok && (sign.is_empty() == (number == "0"))).then(|| (format!("{sign}{number}"), rest.trim_start()))
}

/// The text box's paragraphs: one per line of `rules` (loyalty abilities
/// get their cost split off, parenthesized reminder text is italic), then
/// `flavor`'s lines in italics, a last line starting with a dash (`—`,
/// `–` or `-`) as its attribution, with an em dash.
pub fn paragraphs(rules: &str, flavor: &str) -> Vec<Para> {
    let mut out = Vec::new();
    for line in rules.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (loyalty, text) = match loyalty_cost(line) {
            Some((cost, rest)) => (Some(cost), rest),
            None => (None, line),
        };
        out.push(Para { spans: rich(text), loyalty, flavor: false, attribution: false });
    }
    let lines: Vec<&str> = flavor.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    for (i, line) in lines.iter().enumerate() {
        let name = attribution(line).filter(|_| i + 1 == lines.len() && i > 0);
        let text = typographic(&name.map_or_else(|| line.to_string(), |name| format!("—{name}")));
        out.push(Para {
            spans: vec![Span::Text { text, italic: true }],
            loyalty: None,
            flavor: true,
            attribution: name.is_some(),
        });
    }
    out
}

/// `—Jeorg` (or `– Jeorg`, `-Jeorg`) → `Jeorg`.
fn attribution(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(['—', '–', '-'])?;
    let name = rest.trim_start_matches(['—', '–', '-']).trim_start();
    (!name.is_empty()).then_some(name)
}

/// Text as printed cards set it: curly quotes and apostrophes (an opening
/// one at the start or after a space or bracket), and a hyphenated word
/// (`Niv-Mizzet`, `thin-skinned`) kept on one line with a word joiner
/// after its hyphen.
pub fn typographic(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    for (i, &ch) in chars.iter().enumerate() {
        let opens = i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], '(' | '[' | '—' | '“' | '‘');
        match ch {
            '\'' => out.push(if opens { '‘' } else { '’' }),
            '"' => out.push(if opens { '“' } else { '”' }),
            '-' => {
                out.push('-');
                let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphabetic());
                if i > 0 && word(chars.get(i - 1)) && word(chars.get(i + 1)) {
                    out.push('\u{2060}');
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `+1/+0` and `2/2` stay on one line: a word joiner after each slash
/// between two non-spaces.
fn keep_slashes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &ch) in chars.iter().enumerate() {
        out.push(ch);
        let between = i > 0 && i + 1 < chars.len() && !chars[i - 1].is_whitespace() && !chars[i + 1].is_whitespace();
        if ch == '/' && between {
            out.push('\u{2060}');
        }
    }
    out
}

/// Symbols in braces become symbols, text in parentheses and in `<i>`
/// tags italics ([`card::rules_markup`]).
pub fn rich(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut depth = 0usize;
    for (run, marked) in card::rules_markup::italic_runs(text) {
        for piece in mana::pieces(&run) {
            let piece = match piece {
                Piece::Text(text) => Piece::Text(keep_slashes(&typographic(&text))),
                symbol => symbol,
            };
            match piece {
                Piece::Symbol(symbol) => spans.push(Span::Symbol(symbol)),
                Piece::Text(text) => {
                    let mut current = String::new();
                    for ch in text.chars() {
                        let italic_before = marked || depth > 0;
                        if ch == '(' {
                            depth += 1;
                        }
                        let italic = marked || depth > 0;
                        if italic != italic_before && !current.is_empty() {
                            spans.push(Span::Text { text: std::mem::take(&mut current), italic: italic_before });
                        }
                        current.push(ch);
                        if ch == ')' && depth > 0 {
                            depth -= 1;
                            if depth == 0 {
                                spans.push(Span::Text { text: std::mem::take(&mut current), italic: true });
                            }
                        }
                    }
                    if !current.is_empty() {
                        spans.push(Span::Text { text: current, italic: marked || depth > 0 });
                    }
                }
            }
        }
    }
    spans
}

/// A symbol in laid-out text: its index in the text's symbols, left edge
/// and advance, and baseline, in canonical pixels.
#[derive(Clone, Copy, Debug)]
pub struct SymbolSpot {
    pub index: usize,
    pub x: f32,
    pub w: f32,
    pub baseline: f32,
}

/// Shaped text in canonical pixels.
pub struct Shaped {
    pub buffer: Buffer,
    pub size: f32,
    pub symbols: Vec<Symbol>,
    /// The symbols' size as a share of [`inline_symbol`]'s.
    pub symbol_scale: f32,
}

/// The diameter of a symbol in running text of size `size` (about 1.4×
/// the cap height), and the advance it takes up.
pub fn inline_symbol(size: f32) -> (f32, f32) {
    // As printed: clearly taller than the capitals.
    let diameter = size * 0.82;
    (diameter, diameter + size * 0.1)
}

impl Fonts {
    /// Lays out `spans` at `size` px with line height `line_height` px,
    /// wrapped at `width` (one line if `None`).
    pub fn shape(&mut self, spans: &[Span], face: Face, size: f32, line_height: f32, width: Option<f32>) -> Shaped {
        self.shape_scaled(spans, face, size, line_height, width, 1.)
    }

    /// [`Fonts::shape`] with its symbols `symbol_scale` times the size of
    /// running text's.
    pub fn shape_scaled(
        &mut self,
        spans: &[Span],
        face: Face,
        size: f32,
        line_height: f32,
        width: Option<f32>,
        symbol_scale: f32,
    ) -> Shaped {
        let metrics = Metrics::new(size, line_height);
        let mut buffer = Buffer::new(&mut self.system, metrics);
        buffer.set_wrap(if width.is_some() { Wrap::Word } else { Wrap::None });
        buffer.set_size(width, None);
        let italic = match face {
            Face::Rules | Face::RulesItalic | Face::Prompt | Face::Hint => Face::RulesItalic,
            other => other,
        };
        let advance = inline_symbol(size).1 * symbol_scale;
        let placeholder =
            Attrs::new().family(Family::Name("Mana")).metrics(Metrics::new(advance / self.placeholder_em, line_height));
        let mut symbols = Vec::new();
        let rich: Vec<(&str, Attrs)> = spans
            .iter()
            .map(|span| match span {
                Span::Text { text, italic: true } => (text.as_str(), self.attrs(italic)),
                Span::Text { text, .. } => (text.as_str(), self.attrs(face)),
                Span::Symbol(symbol) => {
                    symbols.push(symbol.clone());
                    (PLACEHOLDER, placeholder.clone().metadata(symbols.len()))
                }
            })
            .collect();
        let default = self.attrs(face);
        buffer.set_rich_text(rich, &default, Shaping::Advanced, None);
        if self.center {
            for line in buffer.lines.iter_mut() {
                line.set_align(Some(cosmic_text::Align::Center));
            }
        }
        buffer.shape_until_scroll(&mut self.system, false);
        Shaped { buffer, size, symbols, symbol_scale }
    }

    /// One line of plain text.
    pub fn line(&mut self, text: &str, face: Face, size: f32) -> Shaped {
        let spans = [Span::Text { text: text.to_string(), italic: false }];
        self.shape(&spans, face, size, size, None)
    }

    /// The largest size from `size` down to `min` in 0.5 px steps at which
    /// `text` fits in `width` on one line.
    pub fn fit_line(&mut self, text: &str, face: Face, size: f32, min: f32, width: f32) -> Shaped {
        let mut size = size;
        loop {
            let shaped = self.line(text, face, size);
            if shaped.width() <= width || size <= min {
                return shaped;
            }
            size -= 0.5;
        }
    }

    /// Draws `shaped` with its top left at canonical (`x`, `y`) in `color`
    /// at `alpha` opacity, and returns where its symbols go.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        shaped: &Shaped,
        x: f32,
        y: f32,
        color: u32,
        alpha: f32,
    ) -> Vec<SymbolSpot> {
        let s = canvas.s;
        let alpha = alpha.clamp(0., 1.);
        let base = Color::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
        let mut spots = Vec::new();
        for run in shaped.buffer.layout_runs() {
            for glyph in run.glyphs {
                if glyph.metadata > 0 {
                    spots.push(SymbolSpot {
                        index: glyph.metadata - 1,
                        x: x + glyph.x,
                        w: glyph.w,
                        baseline: y + run.line_y,
                    });
                    continue;
                }
                let physical = glyph.physical((x * s, (y + run.line_y) * s), s);
                self.swash.with_pixels(&mut self.system, physical.cache_key, base, |dx, dy, c| {
                    let a = (c.a() as f32 * alpha).round() as u8;
                    canvas.blend(physical.x + dx, physical.y + dy, c.r(), c.g(), c.b(), a);
                });
            }
        }
        spots
    }
}

impl Shaped {
    /// The widest line's width.
    pub fn width(&self) -> f32 {
        self.buffer.layout_runs().map(|run| run.line_w).fold(0., f32::max)
    }

    pub fn height(&self) -> f32 {
        self.buffer.layout_runs().map(|run| run.line_top + run.line_height).fold(0., f32::max)
    }

    /// Each line's top, height and width, relative to the text's top left.
    pub fn lines(&self) -> Vec<(f32, f32, f32)> {
        self.buffer.layout_runs().map(|run| (run.line_top, run.line_height, run.line_w)).collect()
    }

    /// The first line's baseline below the text's top.
    pub fn baseline(&self) -> f32 {
        self.buffer.layout_runs().next().map_or(self.size, |run| run.line_y)
    }
}

/// Whether `para` is all reminder text: italic, with nothing else.
fn reminder(para: &Para) -> bool {
    !para.flavor && para.spans.iter().all(|span| matches!(span, Span::Text { italic: true, .. } | Span::Symbol(_)))
}

/// The text box, laid out.
pub struct RulesLayout {
    #[cfg_attr(not(test), allow(dead_code))]
    pub size: f32,
    /// Each paragraph, its loyalty cost and its top left (canonical).
    pub paras: Vec<(Shaped, Option<String>, f32, f32)>,
    /// Where the line between rules and flavor text goes.
    pub rule_y: Option<f32>,
    /// With `rows`, each paragraph's row: its top and bottom.
    pub rows: Vec<(f32, f32)>,
    /// Whether the text fit at the smallest size.
    pub fits: bool,
}

impl RulesLayout {
    /// Every line's box, in canonical pixels.
    #[cfg(test)]
    pub fn line_boxes(&self) -> Vec<Box2> {
        let mut boxes = Vec::new();
        for (shaped, _, x, y) in &self.paras {
            for (top, h, w) in shaped.lines() {
                boxes.push(Box2 { x: *x, y: y + top, w, h });
            }
        }
        boxes
    }
}

impl Fonts {
    /// Lays out the text box's paragraphs at the largest size (in 0.5 px
    /// steps down from `spec.size`) at which they fit in `area`, keeping
    /// clear of `avoid` (the P/T plate) at the bottom right.
    pub fn fit_rules(&mut self, paras: &[Para], area: Box2, avoid: Option<Box2>, spec: &Rules) -> RulesLayout {
        self.fit_rules_in(paras, area, avoid, spec, Face::Rules)
    }

    /// [`Fonts::fit_rules`] in `face`.
    pub fn fit_rules_in(
        &mut self,
        paras: &[Para],
        area: Box2,
        avoid: Option<Box2>,
        spec: &Rules,
        face: Face,
    ) -> RulesLayout {
        let steps = ((spec.size - spec.min_size) / 0.5).floor() as usize;
        let size_at = |step: usize| spec.size - step as f32 * 0.5;
        // Binary search for the first step that fits: fitting only gets
        // easier as the text shrinks.
        let (mut lo, mut hi) = (0, steps);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.layout_rules(paras, area, avoid, spec, size_at(mid), face).fits {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        self.layout_rules(paras, area, avoid, spec, size_at(lo), face)
    }

    /// The text box laid out at `size`, centered vertically (or from the
    /// top if centering would run into `avoid`).
    pub fn layout_rules(
        &mut self,
        paras: &[Para],
        area: Box2,
        avoid: Option<Box2>,
        spec: &Rules,
        size: f32,
        face: Face,
    ) -> RulesLayout {
        let line_height = (size * spec.line_height).round();
        let mut shaped = Vec::new();
        let (mut y, mut rule_y) = (0., None);
        // Reminder text before abilities with a badge (a saga's).
        let badged = paras.iter().any(|para| para.loyalty.is_some());
        let tight: Vec<bool> = paras.iter().map(|para| badged && para.loyalty.is_none() && reminder(para)).collect();
        for (i, para) in paras.iter().enumerate() {
            if i > 0 {
                let flavor_starts = para.flavor && !paras[i - 1].flavor;
                // The attribution is the quote's next line, as printed.
                let gap = match (flavor_starts, para.attribution) {
                    (true, _) => spec.flavor_gap,
                    (false, true) => 0.,
                    (false, false) => spec.paragraph_gap,
                } * size;
                if flavor_starts {
                    rule_y = Some(y + gap / 2.);
                }
                y += gap;
            }
            let indent = match () {
                _ if para.loyalty.is_some() => spec.loyalty_indent,
                _ if tight[i] => spec.lead_indent,
                _ => 0.,
            };
            self.center = spec.center;
            let text = self.shape(&para.spans, face, size, line_height, Some(area.w - indent));
            self.center = false;
            let h = text.height();
            shaped.push((text, para.loyalty.clone(), indent, y));
            y += h;
        }
        let total = y;
        // A word longer than the line (a long compound, as Swedish has)
        // doesn't wrap: a smaller size has to make room for it.
        let narrow = shaped.iter().all(|(text, _, indent, _)| text.width() <= area.w - indent + 0.5);
        let clear = |shaped: &[(Shaped, Option<String>, f32, f32)]| {
            let Some(avoid) = avoid else { return true };
            shaped.iter().all(|(text, _, indent, y)| {
                text.lines().iter().all(|(line_top, h, w)| {
                    let bottom = area.y + y + line_top + h;
                    let right = area.x + indent + w;
                    bottom <= avoid.y + size * 0.25 || right <= avoid.x - 6.
                })
            })
        };
        let mut rows = Vec::new();
        let fits;
        if spec.rows {
            // Every paragraph a row; the space left over shared between
            // them, each paragraph centered in its row. Reminder text
            // before abilities with a badge (a saga's) takes only its
            // own height.
            let heights: Vec<f32> = shaped.iter().map(|(text, ..)| text.height()).collect();
            let gap = spec.paragraph_gap * size;
            let lead = gap + 2. * spec.lead_pad;
            let n = tight.iter().filter(|tight| !**tight).count().max(1) as f32;
            let sum: f32 = heights.iter().sum::<f32>() + tight.iter().filter(|t| **t).count() as f32 * lead;
            let extra = ((area.h - sum) / n).max(gap);
            let mut top = 0.;
            for ((para, h), tight) in shaped.iter_mut().zip(&heights).zip(&tight) {
                let extra = if *tight { lead } else { extra };
                para.3 = top + extra / 2.;
                rows.push((area.y + top, area.y + top + h + extra));
                top += h + extra;
            }
            fits = top <= area.h + 0.01 && narrow && clear(&shaped);
        } else {
            let centred = ((area.h - total) / 2.).max(0.);
            let shift = |shaped: &mut Vec<(Shaped, Option<String>, f32, f32)>, by: f32| {
                for para in shaped.iter_mut() {
                    para.3 += by;
                }
            };
            shift(&mut shaped, centred);
            if !clear(&shaped) {
                shift(&mut shaped, -centred);
            }
            fits = total <= area.h && narrow && clear(&shaped);
        }
        let rule_y = if spec.rows {
            // Between the rows of the rules and the flavor.
            let first = paras.iter().position(|para| para.flavor);
            first.and_then(|i| rows.get(i)).map(|row| row.0)
        } else {
            let first_y = shaped.first().map_or(0., |para| para.3);
            rule_y.map(|y| area.y + first_y + y)
        };
        RulesLayout {
            size,
            rule_y,
            paras: shaped
                .into_iter()
                .map(|(text, loyalty, indent, y)| (text, loyalty, area.x + indent, area.y + y))
                .collect(),
            rows,
            fits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    #[test]
    fn embedded_fonts_have_the_families_we_ask_for() {
        let fonts = fonts();
        let families: Vec<String> =
            fonts.system.db().faces().flat_map(|face| face.families.iter().map(|(name, _)| name.clone())).collect();
        for name in ["Spectral", "Spectral SC", "Petrona", "Source Sans 3", "Mana"] {
            assert!(families.iter().any(|f| f == name), "{name} not in {families:?}");
        }
    }

    #[test]
    fn splits_loyalty_costs() {
        assert_eq!(loyalty_cost("+2: Look."), Some(("+2".into(), "Look.")));
        assert_eq!(loyalty_cost("−12: Exile."), Some(("−12".into(), "Exile.")));
        assert_eq!(loyalty_cost("-1: Bounce."), Some(("−1".into(), "Bounce.")));
        assert_eq!(loyalty_cost("0: Draw."), Some(("0".into(), "Draw.")));
        assert_eq!(loyalty_cost("−X: Deal X."), Some(("−X".into(), "Deal X.")));
        assert_eq!(loyalty_cost("{T}: Add {G}."), None);
        assert_eq!(loyalty_cost("Equip 2: x"), None);
        assert_eq!(loyalty_cost("2: x"), None);
    }

    #[test]
    fn a_last_dashed_flavor_line_is_the_attribution() {
        for dash in ["—", "–", "-", "- "] {
            let paras = paragraphs("Draw.", &format!("\"Quiet.\"\n{dash}Jeorg"));
            let last = paras.last().unwrap();
            assert!(last.attribution && last.flavor, "{dash}");
            assert_eq!(last.spans, vec![Span::Text { text: "—Jeorg".into(), italic: true }]);
        }
        assert!(!paragraphs("", "—Alone").iter().any(|para| para.attribution));
        assert!(!paragraphs("", "—Not last\nA line.").iter().any(|para| para.attribution));
    }

    #[test]
    fn reminder_text_is_italic() {
        let spans = rich("Flying (This can't be blocked except by {W}.)");
        assert_eq!(spans[0], Span::Text { text: "Flying ".into(), italic: false });
        assert!(matches!(&spans[1], Span::Text { italic: true, text } if text.starts_with('(')));
        assert_eq!(spans[2], Span::Symbol(Symbol("W".into())));
        assert!(matches!(&spans[3], Span::Text { italic: true, text } if text == ".)"));
    }

    #[test]
    fn tagged_text_is_italic() {
        let spans = rich("<i>Landfall</i> — Whenever a land enters, add {G}.");
        assert_eq!(spans[0], Span::Text { text: "Landfall".into(), italic: true });
        assert_eq!(spans[1], Span::Text { text: " — Whenever a land enters, add ".into(), italic: false });
        assert_eq!(spans[2], Span::Symbol(Symbol("G".into())));
        assert_eq!(rich("a \\<i> b"), vec![Span::Text { text: "a <i> b".into(), italic: false }]);
    }

    #[test]
    fn power_toughness_changes_dont_break() {
        let m15 = Layout::m15();
        let spans = rich("Pay three energy: Frostbound Engine gets +3/+0 until end of turn.");
        let shaped = fonts().shape(&spans, Face::Rules, 38., 42., Some(m15.rules.text.w - 100.));
        let lines: Vec<String> = shaped
            .buffer
            .layout_runs()
            .map(|run| run.glyphs.iter().map(|g| &run.text[g.start..g.end]).collect())
            .collect();
        assert!(lines.len() > 1);
        assert!(lines.iter().any(|line| line.contains("+3/\u{2060}+0")), "{lines:?}");
    }

    #[test]
    fn long_text_shrinks_and_never_overflows() {
        let m15 = Layout::m15();
        let area = m15.rules.text.inset(m15.rules.padding);
        let pt = Some(m15.pt.plate);
        let long = "When this creature enters, draw two cards, then discard a card. ".repeat(6);
        for (rules, avoid) in [("Flying", pt), (long.as_str(), pt), (long.as_str(), None)] {
            let paras = paragraphs(rules, "A long flavor line that runs on and on for a while.");
            let laid = fonts().fit_rules(&paras, area, avoid, &m15.rules);
            assert!(laid.fits, "{rules}");
            assert!(laid.size <= m15.rules.size && laid.size >= m15.rules.min_size);
            for line in laid.line_boxes() {
                assert!(line.y >= area.y - 0.01 && line.bottom() <= area.bottom() + 0.01, "{line:?}");
                assert!(line.x >= area.x && line.right() <= area.right() + 0.5, "{line:?}");
                if let Some(pt) = avoid {
                    assert!(line.bottom() <= pt.y + laid.size * 0.25 || line.right() <= pt.x - 6., "{line:?}");
                }
            }
        }
        let short = fonts().fit_rules(&paragraphs("Flying", ""), area, pt, &m15.rules);
        let long = fonts().fit_rules(&paragraphs(&long, ""), area, pt, &m15.rules);
        assert_eq!(short.size, m15.rules.size);
        assert!(long.size < short.size);
    }

    #[test]
    fn four_loyalty_abilities_fit_at_a_readable_size() {
        let pw = Layout::planeswalker();
        let area = pw.rules.text.inset(pw.rules.padding);
        let rules = "+2: Look at the top card of target player's library. You may put that card on the bottom of that player's library.
0: Draw three cards, then put two cards from your hand on top of your library in any order.
−1: Return target creature to its owner's hand.
−12: Exile all cards from target player's library, then that player shuffles their hand into their library.";
        let laid = fonts().fit_rules(&paragraphs(rules, ""), area, Some(pw.pt.plate), &pw.rules);
        assert!(laid.fits && laid.size >= 26., "{}", laid.size);
        assert_eq!(laid.rows.len(), 4);
        for pair in laid.rows.windows(2) {
            assert!((pair[0].1 - pair[1].0).abs() < 0.01, "rows touch");
        }
        let last = laid.rows.last().unwrap();
        assert!(last.1 <= area.bottom() + 0.01);
        for line in laid.line_boxes() {
            assert!(line.bottom() <= area.bottom() + 0.01, "{line:?}");
        }
    }

    #[test]
    fn titles_shrink_to_one_line() {
        let mut fonts = fonts();
        let name = "Asmoranomardicadaistinaculdacar, the Unpronounceable";
        let shaped = fonts.fit_line(name, Face::Title, 40., 10., 400.);
        assert!(shaped.width() <= 400. && shaped.size < 40.);
        assert_eq!(shaped.lines().len(), 1);
        assert_eq!(fonts.fit_line("Bolt", Face::Title, 40., 10., 400.).size, 40.);
    }
}
