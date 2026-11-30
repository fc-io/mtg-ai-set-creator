//! A framing for each image: how far the camera is, where it looks from,
//! where the subject looks and sits in the frame, picked at random from
//! short lists, so a card's art isn't always a side-profile medium shot
//! of a figure (what image models draw when nothing says otherwise), and
//! the images of one "Generate 4" differ from each other.
//!
//! What's picked follows the card's type line ([`Subject`]): a creature or
//! planeswalker gets a gaze, a land views of a place, an artifact or
//! enchantment views of a thing. An axis the scene or the style already
//! sets ("close-up", "from behind", "looking at…", "centred"; [`fixed`])
//! is left to them.

use card::Card;
use card::print_run::sheets::Rng;

/// What the art is mostly of, from the card's type line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A creature or planeswalker: someone with a pose and a gaze.
    Figure,
    /// A land.
    Place,
    /// An artifact or enchantment (but a saga): a thing.
    Object,
    /// An instant, sorcery, saga, battle or anything else: an event.
    Moment,
}

/// The subject of `card`'s art.
pub fn subject(card: &Card) -> Subject {
    let types = card.type_line.as_deref().unwrap_or_default().to_lowercase();
    let types = types.split('—').next().unwrap_or_default();
    if types.contains("creature") || types.contains("planeswalker") {
        Subject::Figure
    } else if types.contains("land") {
        Subject::Place
    } else if card.type_line.as_deref().is_some_and(|t| t.to_lowercase().contains("saga")) {
        Subject::Moment
    } else if types.contains("artifact") || types.contains("enchantment") {
        Subject::Object
    } else {
        Subject::Moment
    }
}

/// One of the things a framing says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Distance,
    Angle,
    Gaze,
    Placement,
}

const FIGURE_DISTANCES: &[&str] = &[
    "an extreme close-up on the face or a telling detail, cropped tight",
    "a close-up, head and shoulders filling the frame",
    "a medium shot from the waist up",
    "a full-figure shot, head to toe, with the ground beneath",
    "a wide shot, the subject small in a large environment",
    "a distant view, the subject small and far off in a vast landscape or sky",
];
const MOMENT_DISTANCES: &[&str] = &[
    "a close-up on the heart of the action",
    "a medium view, close enough to feel the moment",
    "a full view of the scene, every figure in it whole",
    "a wide shot, the action small in a large environment",
    "a far-off view of the event across a vast landscape or sky",
];
const OBJECT_DISTANCES: &[&str] = &[
    "a close macro view of its finest detail",
    "a close view, the subject filling the frame",
    "the subject seen whole in its setting",
    "a wide view, the subject small in a large room or landscape",
];
const PLACE_VIEWS: &[&str] = &[
    "a sweeping wide vista",
    "an aerial view from high above",
    "a view from low to the ground, the land rising up ahead",
    "a close foreground detail, the land opening up behind it",
    "a mid-distance view of one striking landmark",
    "a view from a path or doorway leading into the land",
];
const ANGLES: &[&str] = &[
    "seen from a low angle, looking up",
    "seen from high above, looking down",
    "seen three-quarter on at eye level",
    "seen head-on",
    "seen from behind",
    "seen over the shoulder of someone or something in the foreground",
    "with a tilted, dutch-angle camera",
];
const OBJECT_ANGLES: &[&str] = &[
    "seen from a low angle",
    "seen from above",
    "seen three-quarter on at eye level",
    "with a tilted, dutch-angle camera",
];
const GAZES: &[&str] = &[
    "looking straight at the viewer",
    "looking away into the distance",
    "looking up at something above",
    "looking down at something at its feet or in its hands",
    "caught mid-motion, mid-stride or mid-strike",
    "turned toward something out of frame",
    "lunging or reaching toward the viewer",
];
const PLACEMENTS: &[&str] = &[
    "placed off-centre on a rule-of-thirds line",
    "framed by foreground shapes, with deep space behind",
    "low in the frame under a big sky",
    "on a strong diagonal that leads the eye",
    "centred and filling the frame",
];

/// The choices for `subject` on `axis` (none: the axis isn't said).
pub fn choices(subject: Subject, axis: Axis) -> &'static [&'static str] {
    match (subject, axis) {
        (Subject::Figure, Axis::Distance) => FIGURE_DISTANCES,
        (Subject::Moment, Axis::Distance) => MOMENT_DISTANCES,
        (Subject::Object, Axis::Distance) => OBJECT_DISTANCES,
        (Subject::Place, Axis::Distance) => PLACE_VIEWS,
        (Subject::Figure | Subject::Moment, Axis::Angle) => ANGLES,
        (Subject::Object, Axis::Angle) => OBJECT_ANGLES,
        (Subject::Place, Axis::Angle) => &[],
        (Subject::Figure, Axis::Gaze) => GAZES,
        (_, Axis::Gaze) => &[],
        (_, Axis::Placement) => PLACEMENTS,
    }
}

/// Words that mean a scene or style already sets an axis (a word, or the
/// start of one: "low angle" covers "low angles").
fn keywords(axis: Axis) -> &'static [&'static str] {
    match axis {
        Axis::Distance => &[
            "close-up",
            "close up",
            "closeup",
            "macro",
            "portrait",
            "medium shot",
            "waist up",
            "full figure",
            "full-figure",
            "full body",
            "full-length",
            "head to toe",
            "wide shot",
            "wide view",
            "wide angle",
            "panorama",
            "vista",
            "in the distance",
            "far below",
            "far off",
            "tiny figure",
            "dwarfed",
            "aerial",
        ],
        Axis::Angle => &[
            "profile",
            "from behind",
            "from above",
            "from below",
            "bird's-eye",
            "bird's eye",
            "birds-eye",
            "aerial",
            "overhead view",
            "low angle",
            "low-angle",
            "high angle",
            "high-angle",
            "low camera",
            "camera angle",
            "worm's-eye",
            "over the shoulder",
            "over-the-shoulder",
            "head-on",
            "frontal",
            "facing the viewer",
            "three-quarter",
            "dutch angle",
            "eye level",
            "point of view",
        ],
        Axis::Gaze => &[
            "looking",
            "looks at",
            "looks up",
            "looks down",
            "gazing",
            "gazes",
            "staring",
            "stares",
            "glaring",
            "glares",
            "peering",
            "peers",
            "facing the viewer",
            "at the viewer",
            "toward the viewer",
            "turned away",
            "eyes on",
        ],
        Axis::Placement => &[
            "centred",
            "centered",
            "off-centre",
            "off-center",
            "rule of thirds",
            "symmetrical",
            "filling the frame",
            "fills the frame",
        ],
    }
}

/// Whether `text` mentions `word` at the start of a word.
fn mentions(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| !text[..at].chars().next_back().is_some_and(char::is_alphanumeric))
}

/// Whether `text` (a scene or a style) already sets `axis`.
pub fn fixed(text: &str, axis: Axis) -> bool {
    let text = text.to_lowercase();
    keywords(axis).iter().any(|word| mentions(&text, word))
}

/// Choices that don't go together, as parts of each.
const CLASHES: &[(&str, &str)] = &[
    ("close-up", "from behind"),
    ("close-up", "over the shoulder"),
    ("close-up", "under a big sky"),
    ("from behind", "at the viewer"),
    ("from behind", "toward the viewer"),
    ("small", "at the viewer"),
    ("small", "toward the viewer"),
    ("small", "filling the frame"),
    ("macro", "small"),
];

fn clashes(picked: &[&str], next: &str) -> bool {
    picked.iter().any(|part| {
        CLASHES.iter().any(|(a, b)| (part.contains(a) && next.contains(b)) || (part.contains(b) && next.contains(a)))
    })
}

/// A framing for each of `n` images of `card`, whose scene is `scene` in
/// the style `style`: none when the scene and style set every axis. The
/// images differ on each axis that's free, as far as its choices go.
pub fn pick(card: &Card, scene: &str, style: &str, n: usize, rng: &mut Rng) -> Vec<Option<String>> {
    let subject = subject(card);
    let axes: Vec<(Axis, Vec<&str>)> = [Axis::Distance, Axis::Angle, Axis::Gaze, Axis::Placement]
        .into_iter()
        .filter(|axis| !fixed(scene, *axis) && !fixed(style, *axis))
        .map(|axis| {
            let mut options = choices(subject, axis).to_vec();
            rng.shuffle(&mut options);
            (axis, options)
        })
        .filter(|(_, options)| !options.is_empty())
        .collect();
    // No side profile unless the scene asks for one, which sets the angle.
    let no_profile = matches!(subject, Subject::Figure | Subject::Moment) && !fixed(scene, Axis::Angle);
    (0..n)
        .map(|i| {
            let mut picked: Vec<&str> = Vec::new();
            for (_, options) in &axes {
                let next = (0..options.len()).map(|k| options[(i + k) % options.len()]);
                let fits = next.clone().find(|option| !clashes(&picked, option));
                if let Some(option) = fits {
                    picked.push(option);
                }
            }
            if picked.is_empty() && !no_profile {
                return None;
            }
            let mut text = String::new();
            if !picked.is_empty() {
                text = format!("Framing: {}", picked.join("; "));
            }
            if no_profile {
                let note = if subject == Subject::Figure {
                    "not a side-profile view"
                } else {
                    "any figures turned toward or away from the viewer, not in side profile"
                };
                text = if text.is_empty() { capitalise(note) } else { format!("{text}; {note}") };
            }
            Some(text)
        })
        .collect()
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The lists, for the AI Prompts page.
pub fn describe() -> String {
    let list = |items: &[&str]| items.join(" | ");
    format!(
        "Creatures and planeswalkers: distance <{}>; angle <{}>; gaze <{}>.\nInstants, sorceries, sagas, battles: \
         distance <{}>; angle as creatures'.\nArtifacts and enchantments: distance <{}>; angle <{}>.\nLands: view <{}>.\n\
         Every kind: placement <{}>.\nCreatures add “not a side-profile view”, instants, sorceries, sagas and battles \
         “any figures turned toward or away from the viewer, not in side profile”, unless the scene sets the angle.",
        list(FIGURE_DISTANCES),
        list(ANGLES),
        list(GAZES),
        list(MOMENT_DISTANCES),
        list(OBJECT_DISTANCES),
        list(OBJECT_ANGLES),
        list(PLACE_VIEWS),
        list(PLACEMENTS),
    )
}
