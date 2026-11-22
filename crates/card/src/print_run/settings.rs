//! How a print file goes on paper: `[print]` ([`PrintSettings`]), its
//! paper ([`Paper`]) and the cards' pixels ([`Quality`]).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::A4, Paper::Letter];

    /// Width and height in millimetres, portrait.
    pub fn size_mm(self) -> (f32, f32) {
        match self {
            Paper::A4 => (210., 297.),
            Paper::Letter => (215.9, 279.4),
        }
    }

    /// As written in the file and in file names: `a4`, `letter`.
    pub fn key(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Letter => "letter",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "US Letter",
        }
    }

    pub fn parse(text: &str) -> Option<Paper> {
        match text.trim().to_ascii_lowercase().as_str() {
            "a4" => Some(Paper::A4),
            "letter" | "us-letter" | "us letter" | "usletter" => Some(Paper::Letter),
            _ => None,
        }
    }
}

/// How finely the cards are drawn into the PDF: their pixels per card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// 600 dpi, 1488 × 2078: `card_render` at scale 2.
    High,
    /// 300 dpi, 744 × 1039: `card_render` at scale 1.
    #[default]
    Standard,
    /// 200 dpi, 496 × 693: scale 1, scaled down.
    Draft,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::High, Quality::Standard, Quality::Draft];

    /// As written in the file and on the command line: `standard`.
    pub fn key(self) -> &'static str {
        match self {
            Quality::High => "high",
            Quality::Standard => "standard",
            Quality::Draft => "draft",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quality::High => "High (600 dpi)",
            Quality::Standard => "Standard (300 dpi)",
            Quality::Draft => "Draft (200 dpi)",
        }
    }

    pub fn parse(text: &str) -> Option<Quality> {
        let text = text.trim().to_ascii_lowercase();
        Quality::ALL.into_iter().find(|q| q.key() == text)
    }

    pub fn dpi(self) -> u32 {
        match self {
            Quality::High => 600,
            Quality::Standard => 300,
            Quality::Draft => 200,
        }
    }

    /// A card's size in pixels without bleed.
    pub fn card_px(self) -> (u32, u32) {
        match self {
            Quality::High => (1488, 2078),
            Quality::Standard => (744, 1039),
            Quality::Draft => (496, 693),
        }
    }

    /// The JPEG quality used when `[print] jpeg_quality` isn't set.
    pub fn default_jpeg(self) -> u8 {
        match self {
            Quality::High => 92,
            Quality::Standard => 85,
            Quality::Draft => 80,
        }
    }
}

/// The `[print]` table: how the generated print goes on paper.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintSettings {
    pub paper: Paper,
    /// Printed past each card's cut line, in millimetres (0, 1 or 3 are usual).
    pub bleed_mm: f32,
    pub crop_marks: bool,
    /// Between cards, in millimetres.
    pub gap_mm: f32,
    /// A page of card backs after each page of fronts (`back.png`).
    pub backs: bool,
    pub quality: Quality,
    /// 1–100; `None`: the quality's default ([`Quality::default_jpeg`]).
    pub jpeg_quality: Option<u8>,
    /// Booster runs: a PDF per this many boosters; 0: one PDF.
    pub split_every: u32,
    /// Other runs: a PDF per this many pages of fronts; 0: one PDF.
    pub split_pages: u32,
}

impl Default for PrintSettings {
    fn default() -> Self {
        PrintSettings {
            paper: Paper::A4,
            bleed_mm: 0.,
            crop_marks: true,
            gap_mm: 0.,
            backs: false,
            quality: Quality::Standard,
            jpeg_quality: None,
            split_every: 0,
            split_pages: 0,
        }
    }
}

impl PrintSettings {
    /// The JPEG quality the cards are written at.
    pub fn jpeg(&self) -> u8 {
        self.jpeg_quality.unwrap_or(self.quality.default_jpeg())
    }
}
