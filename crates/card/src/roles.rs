//! What a card does for its deck, read from its rules text by the words
//! Magic uses for it: removal, card draw, ramp and so on. A guess by
//! templating, good for counting a set's cards of a role beside another's
//! and for finding cards that could take one's place, never a rule of the
//! game. The bots' deck building counts removal by it too.

use crate::Card;
use crate::stats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Removal,
    Sweeper,
    Counterspell,
    CardDraw,
    Ramp,
    Discard,
    Tokens,
    LifeGain,
    Pump,
    Evasion,
}

impl Role {
    pub const ALL: [Role; 10] = [
        Role::Removal,
        Role::Sweeper,
        Role::Counterspell,
        Role::CardDraw,
        Role::Ramp,
        Role::Discard,
        Role::Tokens,
        Role::LifeGain,
        Role::Pump,
        Role::Evasion,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Role::Removal => "removal",
            Role::Sweeper => "sweeper",
            Role::Counterspell => "counterspell",
            Role::CardDraw => "card draw",
            Role::Ramp => "mana ramp",
            Role::Discard => "discard",
            Role::Tokens => "token maker",
            Role::LifeGain => "life gain",
            Role::Pump => "pump",
            Role::Evasion => "evasive creature",
        }
    }
}

impl Role {
    /// The cards with it, as a table's row: "Counterspells".
    pub fn cards(self) -> &'static str {
        match self {
            Role::Removal => "Removal",
            Role::Sweeper => "Sweepers",
            Role::Counterspell => "Counterspells",
            Role::CardDraw => "Card draw",
            Role::Ramp => "Mana ramp",
            Role::Discard => "Discard",
            Role::Tokens => "Token makers",
            Role::LifeGain => "Life gain",
            Role::Pump => "Pump",
            Role::Evasion => "Evasive creatures",
        }
    }
}

/// The words of removal, for one creature or permanent.
const REMOVAL: [&str; 7] = [
    "destroy target",
    "exile target",
    "damage to any target",
    "damage to target creature",
    "damage to up to one target creature",
    "target creature gets -",
    "fights target",
];

/// Whether rules text (lower case) removes a permanent.
pub fn is_removal(rules: &str) -> bool {
    // "Gets −2/−2": with the minus sign, as cards are written, or a hyphen.
    let rules = rules.replace('−', "-");
    // A flicker brings it back; a graveyard's card isn't a permanent.
    let flicker = rules.contains("then return") && rules.contains("to the battlefield");
    let from_grave = |at: usize| rules[at..].split(['.', '\n']).next().unwrap_or_default().contains("from a graveyard");
    REMOVAL.iter().any(|words| rules.match_indices(words).any(|(at, _)| !(from_grave(at) || flicker)))
}

/// The roles of `card`, any face's; a land has none but what its text does.
pub fn of(card: &Card) -> Vec<Role> {
    let faces = card.face_cards();
    let mut roles: Vec<Role> = faces.iter().flat_map(of_face).collect();
    roles.sort();
    roles.dedup();
    roles
}

fn of_face(card: &Card) -> Vec<Role> {
    let rules = card.rules_text.as_deref().unwrap_or_default().to_lowercase().replace('−', "-");
    let has = |words: &[&str]| words.iter().any(|word| rules.contains(word));
    let mut roles = Vec::new();
    let mut take = |role: Role, is: bool| {
        if is {
            roles.push(role);
        }
    };
    let (land, creature) = (stats::is_land(card), stats::is_creature(card));
    take(Role::Removal, is_removal(&rules));
    take(
        Role::Sweeper,
        has(&["destroy all", "exile all", "damage to each creature", "all creatures get -", "each creature gets -"]),
    );
    take(Role::Counterspell, has(&["counter target"]));
    let draws = ["draw a card", "draw two", "draw three", "draw x", "draw cards", "draws two", "draws three"];
    take(Role::CardDraw, has(&draws));
    let mana = !land
        && (has(&[": add {", "add one mana", "add two mana", "additional land"])
            || (has(&["search your library"]) && has(&["land card"])));
    take(Role::Ramp, mana);
    take(Role::Discard, has(&["opponent discards", "player discards", "opponents discard"]));
    take(Role::Tokens, rules.lines().any(|line| line.contains("create") && line.contains("token")));
    take(Role::LifeGain, has(&["you gain", "lifelink"]));
    take(Role::Pump, has(&["target creature gets +", "creatures you control get +"]));
    let evades = ["flying", "menace", "can't be blocked", "trample", "shadow", "fear"];
    let own = rules.lines().any(|line| {
        let mut words = line.split(',').map(str::trim);
        words.any(|word| evades.iter().any(|evades| word == *evades || word.starts_with(&format!("{evades} ("))))
    });
    take(Role::Evasion, creature && (own || has(&["can't be blocked"])));
    roles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(types: &str, rules: &str) -> Vec<&'static str> {
        let card = Card {
            name: "Test".into(),
            type_line: Some(types.into()),
            rules_text: Some(rules.into()),
            ..Default::default()
        };
        of(&card).into_iter().map(Role::label).collect()
    }

    #[test]
    fn roles_are_read_from_magics_own_words() {
        assert_eq!(roles("Instant", "Shock deals 2 damage to any target."), ["removal"]);
        assert_eq!(roles("Instant", "Target creature gets −2/−2 until end of turn."), ["removal"]);
        assert_eq!(roles("Sorcery", "Destroy all creatures."), ["sweeper"]);
        assert_eq!(roles("Instant", "Counter target spell.\nDraw a card."), ["counterspell", "card draw"]);
        assert_eq!(roles("Creature — Elf", "{T}: Add {G}."), ["mana ramp"]);
        assert_eq!(
            roles("Sorcery", "Search your library for a basic land card, put it onto the battlefield."),
            ["mana ramp"]
        );
        assert_eq!(roles("Creature — Bird", "Flying, lifelink"), ["life gain", "evasive creature"]);
        assert_eq!(roles("Sorcery", "Create two 1/1 white Soldier creature tokens."), ["token maker"]);
        assert_eq!(roles("Instant", "Target creature gets +3/+3 until end of turn."), ["pump"]);
        assert_eq!(roles("Creature — Bear", ""), Vec::<&str>::new());
    }

    #[test]
    fn what_only_sounds_like_a_role_isnt_one() {
        assert_eq!(roles("Land", "{T}: Add {G}."), Vec::<&str>::new(), "a land's mana isn't ramp");
        assert_eq!(
            roles("Creature — Archer", "Reach\nThis creature can block creatures with flying."),
            Vec::<&str>::new()
        );
        let flicker = "Exile target creature you control, then return it to the battlefield under its owner's control.";
        assert_eq!(roles("Instant", flicker), Vec::<&str>::new());
        assert_eq!(roles("Creature", "Exile target card from a graveyard."), Vec::<&str>::new());
        assert_eq!(roles("Instant", "Creatures you control gain flying until end of turn."), Vec::<&str>::new());
    }

    #[test]
    fn every_faces_role_counts() {
        let mut card =
            Card { name: "Giant".into(), type_line: Some("Creature — Giant".into()), ..Default::default() };
        card.faces.push(crate::Face {
            name: "Stomp".into(),
            rules_text: Some("Stomp deals 2 damage to any target.".into()),
            type_line: Some("Instant — Adventure".into()),
            ..Default::default()
        });
        assert_eq!(of(&card), [Role::Removal]);
    }
}
