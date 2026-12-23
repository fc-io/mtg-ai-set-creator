//! Assembles the PDF with `pdf-writer`: one image object per card (copies
//! draw it again), pages of nine fronts, each followed by its backs when
//! there are backs, crop marks and a footer in Helvetica (a standard font,
//! so nothing is embedded).

use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};

use crate::layout::{Rect as MmRect, Sheet, mm_to_pt};
use crate::{Jpeg, Plan};

const FONT: Name = Name(b"F1");
const FOOTER_PT: f32 = 7.;
/// Crop marks: 0.25 pt, black.
const MARK_WIDTH_PT: f32 = 0.25;

/// Hands out object ids in order.
struct Ids(i32);

impl Ids {
    fn next(&mut self) -> Ref {
        self.0 += 1;
        Ref::new(self.0)
    }
}

fn image_name(ix: usize) -> Vec<u8> {
    format!("Im{ix}").into_bytes()
}

/// `text` in WinAnsi (Latin-1 is close enough for names); other
/// characters become `?`.
fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| match ch {
            '—' | '–' => 0x96,
            '·' => 0xb7,
            '…' => 0x85,
            ch if (ch as u32) < 0x100 => ch as u8,
            _ => b'?',
        })
        .collect()
}

/// Helvetica's width of `text` at 1 pt, roughly (0.55 em a character).
fn text_width(text: &str) -> f32 {
    text.chars().count() as f32 * 0.55
}

/// The PDF of `plan`, with `images` its different images in
/// [`Plan::images`] order (each embedded once, however often printed);
/// `on_page` is called after each page and stops the PDF when it fails.
pub(crate) fn write(
    plan: &Plan,
    sheet: &Sheet,
    images: &[&Jpeg],
    back: Option<&Vec<u8>>,
    on_page: &mut dyn FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<Vec<u8>> {
    let mut ids = Ids(0);
    let mut pdf = Pdf::new();
    let catalog = ids.next();
    let tree = ids.next();
    let font = ids.next();
    let image_ids: Vec<Ref> = images.iter().map(|_| ids.next()).collect();
    let back_id = back.map(|_| ids.next());

    // Slots as images: a card's copies can show different art.
    let (all, slots) = plan.images();
    // With duplex backs, a double-faced card's back behind its front.
    let backs = plan.back_images(&all);
    // Which boosters each page holds, for the footer.
    let places = plan.places();
    let starts = crate::places::group_starts(&places);
    let fronts = crate::layout::pages(&slots);
    let total_pages = plan.pages();
    let (page_w, page_h) = (mm_to_pt(sheet.page_w), mm_to_pt(sheet.page_h));
    // From millimeters down from the top to points up from the bottom.
    let to_pdf = |r: &MmRect| (mm_to_pt(r.x), page_h - mm_to_pt(r.bottom()), mm_to_pt(r.w), mm_to_pt(r.h));

    let mut page_ids = Vec::new();
    let mut page_no = 0;
    for (page_ix, slots) in fronts.iter().enumerate() {
        // The fronts, then (with backs) the same slots mirrored.
        let sides = if back_id.is_some() { 2 } else { 1 };
        for side in 0..sides {
            page_no += 1;
            let page_id = ids.next();
            let content_id = ids.next();
            page_ids.push(page_id);
            let mut content = Content::new();
            let mut used: Vec<usize> = Vec::new();
            for (slot, &card) in slots.iter().enumerate() {
                let (card_rect, clip) = if side == 0 {
                    (sheet.cards[slot], sheet.bleeds[slot])
                } else {
                    (sheet.cards[slot].mirrored(sheet.page_w), sheet.bleeds[slot].mirrored(sheet.page_w))
                };
                let drawn = MmRect {
                    x: card_rect.x - sheet.bleed,
                    y: card_rect.y - sheet.bleed,
                    w: card_rect.w + 2. * sheet.bleed,
                    h: card_rect.h + 2. * sheet.bleed,
                };
                let back = backs.get(page_ix * crate::layout::PER_PAGE + slot).copied().flatten();
                let name = match (side, back) {
                    (0, _) => {
                        if !used.contains(&card) {
                            used.push(card);
                        }
                        image_name(card)
                    }
                    (_, Some(ix)) => {
                        if !used.contains(&ix) {
                            used.push(ix);
                        }
                        image_name(ix)
                    }
                    _ => b"Back".to_vec(),
                };
                let (cx, cy, cw, ch) = to_pdf(&clip);
                let (x, y, w, h) = to_pdf(&drawn);
                content.save_state();
                content.rect(cx, cy, cw, ch).clip_nonzero().end_path();
                content.transform([w, 0., 0., h, x, y]);
                content.x_object(Name(&name));
                content.restore_state();
            }
            if side == 0 && !sheet.crop_marks.is_empty() {
                content.save_state();
                content.set_line_width(MARK_WIDTH_PT).set_stroke_gray(0.);
                for line in &sheet.crop_marks {
                    content.move_to(mm_to_pt(line.x1), page_h - mm_to_pt(line.y1));
                    content.line_to(mm_to_pt(line.x2), page_h - mm_to_pt(line.y2));
                }
                content.stroke();
                content.restore_state();
            }
            let groups = crate::places::groups_on_page(&places, page_ix);
            let footer = footer(plan, page_no, total_pages, side == 1, groups, &starts[page_ix]);
            let x = (page_w - text_width(&footer) * FOOTER_PT) / 2.;
            content.begin_text();
            content.set_fill_gray(0.35);
            content.set_font(FONT, FOOTER_PT);
            content.next_line(x, page_h - mm_to_pt(sheet.footer_y));
            content.show(Str(&win_ansi(&footer)));
            content.end_text();
            pdf.stream(content_id, &content.finish());

            let mut page = pdf.page(page_id);
            page.media_box(Rect::new(0., 0., page_w, page_h));
            page.parent(tree);
            page.contents(content_id);
            let mut resources = page.resources();
            resources.fonts().pair(FONT, font);
            let mut objects = resources.x_objects();
            for &card in &used {
                objects.pair(Name(&image_name(card)), image_ids[card]);
            }
            if let (1, Some(back_id)) = (side, back_id) {
                objects.pair(Name(b"Back"), back_id);
            }
            objects.finish();
            resources.finish();
            page.finish();
            on_page()?;
        }
    }

    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree).kids(page_ids.iter().copied()).count(page_ids.len() as i32);
    pdf.type1_font(font).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
    for (jpeg, id) in images.iter().zip(&image_ids) {
        write_jpeg(&mut pdf, *id, &jpeg.data, jpeg.width, jpeg.height);
    }
    if let (Some(data), Some(id)) = (back, back_id) {
        let image = image::load_from_memory(data)?;
        write_jpeg(&mut pdf, id, data, image.width(), image.height());
    }
    let mut info = pdf.document_info(ids.next());
    let title = if plan.title.is_empty() { "print".to_string() } else { plan.title.clone() };
    info.title(pdf_writer::TextStr(&format!("{} — {title}", display_name(plan))));
    info.creator(pdf_writer::TextStr("Card Set Creator (with AI integration)"));
    info.finish();
    Ok(pdf.finish())
}

fn write_jpeg(pdf: &mut Pdf, id: Ref, data: &[u8], width: u32, height: u32) {
    let mut image = pdf.image_xobject(id, data);
    image.filter(Filter::DctDecode);
    image.width(width as i32);
    image.height(height as i32);
    image.color_space().device_rgb();
    image.bits_per_component(8);
    image.finish();
}

fn display_name(plan: &Plan) -> String {
    if plan.set.name.trim().is_empty() {
        plan.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        plan.set.name.trim().to_string()
    }
}

/// `Sample Set (SMP) · Draft night · page 2 of 8 · A4`, the names cut
/// short so it stays between the middle column's crop marks; in a booster
/// run the boosters on the page and where those starting mid-page start:
/// `· boosters 2–3 (3 from card 6)`.
fn footer(
    plan: &Plan,
    page: usize,
    pages: usize,
    back: bool,
    groups: Option<(usize, usize)>,
    starts: &[(usize, usize)],
) -> String {
    let cut = |name: String, max: usize| {
        if name.chars().count() > max { name.chars().take(max - 1).collect::<String>() + "…" } else { name }
    };
    let name = cut(display_name(plan), 28);
    let code = plan.set.code.trim();
    let code = if code.is_empty() { String::new() } else { format!(" ({code})") };
    let run = if plan.title.is_empty() { String::new() } else { format!(" · {}", cut(plan.title.clone(), 24)) };
    let side = if back { " backs" } else { "" };
    let boosters = match groups {
        Some((first, last)) => {
            let range = if first == last {
                format!(" · booster {}", first + 1)
            } else {
                format!(" · boosters {}–{}", first + 1, last + 1)
            };
            let mid: Vec<String> = starts
                .iter()
                .filter(|(_, slot)| *slot > 0)
                .map(|(g, slot)| format!("{} from card {}", g + 1, slot + 1))
                .collect();
            if mid.is_empty() { range } else { format!("{range} ({})", mid.join(", ")) }
        }
        None => String::new(),
    };
    format!("{name}{code}{run} · page {page} of {pages}{side}{boosters} · {}", plan.settings.paper.label())
}
