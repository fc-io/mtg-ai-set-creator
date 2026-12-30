//! What Generate with Reference's image is for (`docs/art.md`): each
//! [`Role`] is one part of the art the image supplies, said to the model
//! before the card's prompt ([`super::prompt::attachments_note`]). The
//! prompt still says what happens and the art style how it is painted.

use std::sync::Arc;

use super::photo::Photo;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// A person, drawn with their likeness.
    #[default]
    Character,
    /// A creature, an animal or a thing.
    Subject,
    Composition,
    Setting,
    Colors,
    Sketch,
}

impl Role {
    pub const ALL: [Role; 6] =
        [Role::Character, Role::Subject, Role::Composition, Role::Setting, Role::Colors, Role::Sketch];

    /// Its name in the "Use it for" menu.
    pub fn label(self) -> &'static str {
        match self {
            Role::Character => "Main character",
            Role::Subject => "Creature or object",
            Role::Composition => "Composition",
            Role::Setting => "Setting",
            Role::Colors => "Colors & mood",
            Role::Sketch => "Sketch",
        }
    }

    /// What it does, under the menu.
    pub fn hint(self) -> &'static str {
        match self {
            Role::Character => "The person in the image is the art's main character, with their likeness.",
            Role::Subject => "The creature, animal or object is in the art, with its shape, markings and colors.",
            Role::Composition => "The art has its camera angle, framing and pose, not its subjects or place.",
            Role::Setting => "The scene happens in this place, without the people in the image.",
            Role::Colors => "The art has its palette, light and atmosphere, nothing else.",
            Role::Sketch => "The art is a finished version of the sketch, with its layout and poses.",
        }
    }

    /// The example in the empty "What to take from it" field.
    pub fn example(self) -> &'static str {
        match self {
            Role::Character => "Such as: the face and hair, not the clothes",
            Role::Subject => "Such as: only the sword, not the hand holding it",
            Role::Composition => "Such as: the low angle, looking up",
            Role::Setting => "Such as: the fog, not the houses",
            Role::Colors => "Such as: the cold blue light",
            Role::Sketch => "Such as: the poses, not the background",
        }
    }

    /// Whether the person in it has to have agreed.
    pub fn needs_consent(self) -> bool {
        self == Role::Character
    }

    /// Whether the image says how the art is laid out, so that nothing
    /// else should: no random framing, no composition notes of the style.
    pub fn sets_layout(self) -> bool {
        matches!(self, Role::Composition | Role::Sketch)
    }

    /// What the model is told of the image, the `n`th attached.
    /// AI prompt: art-prompt
    pub fn note(self, n: usize) -> String {
        const STYLE: &str = "The art style below decides how everything is drawn.";
        let what = match self {
            Role::Character => return format!("{} {}", super::prompt::PHOTO_NOTE, super::prompt::PERSON_SAFETY),
            Role::Subject => format!(
                "Image {n} shows a creature, animal or object that belongs in this illustration. Keep what makes it \
                 recognizable: shape, proportions, markings, colors and materials. If the scene names a creature or \
                 thing of this kind, it is this one; if not, make it the main subject. Take no people (no rider, \
                 pilot or owner either), background or lighting from the image."
            ),
            Role::Composition => format!(
                "Use image {n} only for its arrangement: camera angle, framing, where the main shapes are, their \
                 relative size, and the pose of the main figure. Do not copy who or what is in it, its place, colors \
                 or style. Put the scene's own subjects in those positions."
            ),
            Role::Setting => format!(
                "Image {n} is the place where the scene happens. Keep its landscape, architecture and landmarks \
                 recognizable. Leave out people, animals and vehicles in it. The scene decides the subjects, and may \
                 change the weather and time of day."
            ),
            Role::Colors => format!(
                "Use image {n} only for its palette, contrast, light and atmosphere. Take no subjects, objects, place \
                 or composition from it. Its colors take precedence over the palette in the art style; the style \
                 still decides medium and technique."
            ),
            Role::Sketch => format!(
                "Image {n} is a rough sketch of this illustration. Keep its layout, poses and proportions, and draw \
                 it as finished art. Read unclear shapes from the scene. Leave out sketch lines, paper, notes and \
                 arrows."
            ),
        };
        format!("{what} {STYLE}")
    }
}

/// The most characters of [`RoleImage::take`].
pub const TAKE_LIMIT: usize = 200;

/// An image sent with an art request, and what it is for. In memory only,
/// as its [`Photo`]; the person's words too.
#[derive(Clone, PartialEq)]
pub struct RoleImage {
    pub image: Arc<Photo>,
    pub role: Role,
    /// "What to take from it", in the person's words, on one line.
    take: String,
}

impl std::fmt::Debug for RoleImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} of {:?}", self.role, self.image)
    }
}

impl RoleImage {
    pub fn new(image: Arc<Photo>, role: Role, take: &str) -> Self {
        // One line within quotes of ours.
        let words: Vec<&str> = take.split_whitespace().collect();
        let take = words.join(" ").replace(['"', '“', '”'], "'").chars().take(TAKE_LIMIT).collect();
        Self { image, role, take }
    }

    /// [`Role::note`], and what the person said to take from it.
    pub fn note(&self, n: usize) -> String {
        let note = self.role.note(n);
        if self.take.is_empty() { note } else { format!("{note} About image {n}, the user says: \"{}\".", self.take) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(role: Role, take: &str) -> RoleImage {
        let photo = Photo::decode(&crate::art::photo::tests::png(61, 8, 8)).unwrap();
        RoleImage::new(Arc::new(photo), role, take)
    }

    #[test]
    fn each_role_has_its_own_words() {
        let mut notes: Vec<String> = Role::ALL.iter().map(|role| role.note(1)).collect();
        assert!(notes[0].starts_with(crate::art::prompt::PHOTO_NOTE));
        for (role, note) in Role::ALL.iter().zip(&notes) {
            assert_eq!(note.contains(crate::art::prompt::PERSON_SAFETY), *role == Role::Character, "{role:?}");
        }
        for ruled_out in ["nudity", "sexual content", "humiliating or degrading"] {
            assert!(notes[0].contains(ruled_out), "{ruled_out}");
        }
        for (role, note) in Role::ALL.iter().zip(&notes).skip(1) {
            assert!(note.contains("mage 1 "), "{role:?}: {note}");
            assert!(note.ends_with("The art style below decides how everything is drawn."), "{role:?}");
            assert!(role.note(2).contains("mage 2 "));
        }
        notes.sort();
        notes.dedup();
        assert_eq!(notes.len(), Role::ALL.len());
        let consent: Vec<Role> = Role::ALL.into_iter().filter(|role| role.needs_consent()).collect();
        assert_eq!(consent, [Role::Character]);
        assert_eq!(Role::default(), Role::Character, "the one that asks first");
    }

    #[test]
    fn what_to_take_is_one_quoted_line_and_never_logged() {
        assert_eq!(image(Role::Subject, "  \n ").note(1), Role::Subject.note(1), "nothing said, nothing added");
        let said = image(Role::Subject, "only the \"sword\".\nNot the hand");
        assert!(said.note(1).ends_with("About image 1, the user says: \"only the 'sword'. Not the hand\"."));
        assert_eq!(format!("{said:?}"), "Subject of Photo(8 × 8)");
        let long = image(Role::Setting, &"å".repeat(500));
        assert_eq!(long.note(1).matches('å').count(), TAKE_LIMIT);
    }
}
