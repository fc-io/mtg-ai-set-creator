//! Accented Latin letters as plain ASCII, for file names and ids made
//! from names: every slug ([`crate::project::slug`], the print runs',
//! keywords' and art styles') folds a name first, so `Bjära` is
//! `bjara.toml`, not `bj_r.toml`. The agent's prompt gives it the same
//! rule for the file names it writes (`rename_card`).
//!
//! A table, not Unicode decomposition: the letters of the languages a set
//! is written in (Swedish, German, French, Spanish, the Nordic and
//! central European ones), with ligatures and the letters that have no
//! accent to drop spelled out (`æ` → `ae`, `ß` → `ss`, `þ` → `th`).
//! Other characters pass unchanged; each slug decides what to keep.

/// `text` with each accented Latin letter as its plain one(s), case kept:
/// `Gruvrået som lånade` → `Gruvraet som lanade`, `Straße der Æsir` →
/// `Strasse der AEsir`.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match fold_char(ch) {
            Some(plain) => out.push_str(plain),
            None => out.push(ch),
        }
    }
    out
}

/// `name` as a file name or id: [`fold`]ed, its ASCII letters and digits
/// in lower case, every run of anything else one `sep` (none at either
/// end); `fallback` when nothing is left. A card's file is `bjara_s_gift`
/// (`_`, [`crate::project::slug`]); a lore page's, a keyword's and an art
/// style's use `-`. (A print run's keeps other scripts' letters,
/// [`crate::print_run::slug`].)
pub fn slug(name: &str, sep: char, fallback: &str) -> String {
    let mut slug = String::new();
    for ch in fold(name).chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with(sep) {
            slug.push(sep);
        }
    }
    if slug.ends_with(sep) {
        slug.pop();
    }
    if slug.is_empty() {
        return fallback.into();
    }
    // A name Windows keeps for a device (`aux`, `con`, `com1`) is no file
    // name there: a card named Aux is `aux_card.toml`.
    if crate::platform::is_device_name(&slug) {
        slug.push(sep);
        slug.push_str(fallback);
    }
    slug
}

/// `ch` as one plain letter: the first of [`fold`]'s (`ä` → `a`,
/// `ß` → `s`, `Æ` → `A`), or `ch` itself. One character for one, for
/// matchers that highlight by character position (the pickers' fuzzy
/// match).
pub fn fold_letter(ch: char) -> char {
    fold_char(ch).and_then(|plain| plain.chars().next()).unwrap_or(ch)
}

/// One letter without its accent (`ß` → `ss`), or `None` when it has no
/// folding.
/// Whether `ch` is a Latin letter, accented or not: one [`fold`] gives as
/// ASCII letters, which a name key keeps ([`crate::art_match::normalize`]).
pub(crate) fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || fold_char(ch).is_some()
}

/// Whether `ch` and its lowercase have the same name key letters: true but
/// for the few that lowercase into a Latin letter they aren't (`K`, the
/// Kelvin sign, into `k`) or out of one.
pub(crate) fn lowercase_keeps_key(ch: char) -> bool {
    if ch.is_ascii() || ch.is_lowercase() {
        return true;
    }
    let letters = |ch: char| -> (Option<char>, Option<&'static str>) {
        match ch.is_ascii_alphabetic() {
            true => (Some(ch.to_ascii_lowercase()), None),
            false => (None, fold_char(ch)),
        }
    };
    let mut lower = ch.to_lowercase();
    if lower.len() == 1 && lower.clone().next() == Some(ch) {
        return true;
    }
    let key = |(ascii, folded): (Option<char>, Option<&'static str>)| -> String {
        ascii.map(String::from).or(folded.map(str::to_ascii_lowercase)).unwrap_or_default()
    };
    let lowered: String = lower.by_ref().map(|ch| key(letters(ch))).collect();
    key(letters(ch)) == lowered
}

fn fold_char(ch: char) -> Option<&'static str> {
    Some(match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'æ' => "ae",
        'Æ' => "AE",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Ć' | 'Č' => "C",
        'ď' | 'đ' | 'ð' => "d",
        'Ď' | 'Đ' | 'Ð' => "D",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
        'ğ' => "g",
        'Ğ' => "G",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'Į' | 'İ' => "I",
        'ł' | 'ľ' | 'ĺ' => "l",
        'Ł' | 'Ľ' | 'Ĺ' => "L",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'œ' => "oe",
        'Œ' => "OE",
        'ŕ' | 'ř' => "r",
        'Ŕ' | 'Ř' => "R",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'Ś' | 'Š' | 'Ş' | 'Ș' => "S",
        'ß' => "ss",
        'ẞ' => "SS",
        'ť' | 'ţ' | 'ț' => "t",
        'Ť' | 'Ţ' | 'Ț' => "T",
        'þ' => "th",
        'Þ' => "TH",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' | 'Ų' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'ź' | 'ż' | 'ž' => "z",
        'Ź' | 'Ż' | 'Ž' => "Z",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{fold, fold_letter};

    #[test]
    fn fold_letter_is_the_first_letter_of_fold() {
        for ch in "àáâãäåāăąÄæÆçćčđðéėěğıįİłĺñöøőœŕřșşßẞțţþüųÿž".chars() {
            let folded = fold(&ch.to_string());
            assert_eq!(fold_letter(ch), folded.chars().next().unwrap(), "{ch}");
            assert_ne!(fold_letter(ch), ch, "{ch} folds");
        }
        for ch in "aZ9 -竜".chars() {
            assert_eq!(fold_letter(ch), ch);
        }
    }

    #[test]
    fn folds_accented_letters_and_keeps_the_rest() {
        assert_eq!(fold("Bjära"), "Bjara");
        assert_eq!(fold("Gruvrået som lånade Stinas gryta"), "Gruvraet som lanade Stinas gryta");
        assert_eq!(fold("Öde ÄNG Åsa"), "Ode ANG Asa");
        assert_eq!(fold("Straße der Æsir"), "Strasse der AEsir");
        assert_eq!(fold("Ægir þorn Ðóra"), "AEgir thorn Dora");
        assert_eq!(fold("Cœur de l'Élan, garçon"), "Coeur de l'Elan, garcon");
        assert_eq!(fold("Señor Ýmir ÿ ï ì í î"), "Senor Ymir y i i i i");
        assert_eq!(fold("Brød, Über"), "Brod, Uber");
        // Other scripts and punctuation pass as they are.
        assert_eq!(fold("Serra Angel 2 — 竜"), "Serra Angel 2 — 竜");
    }

    #[test]
    fn slugs_of_the_same_names() {
        let names = [
            "Lightning Bolt",
            "  Bjära's Gift — Part II  ",
            "Straße der Æsir",
            "竜 draft",
            "竜",
            "",
            "--Flying--",
            "Pack 2/3",
            "UPPER_case mix9",
        ];
        let got: Vec<[String; 4]> = names
            .iter()
            .map(|name| {
                [
                    crate::project::slug(name),
                    crate::lore::page_slug(name),
                    crate::keywords::files::slug(name),
                    crate::art_styles::slug(name),
                ]
            })
            .collect();
        let want = [
            ["lightning_bolt", "lightning-bolt", "lightning-bolt", "lightning-bolt"],
            ["bjara_s_gift_part_ii", "bjara-s-gift-part-ii", "bjara-s-gift-part-ii", "bjara-s-gift-part-ii"],
            ["strasse_der_aesir", "strasse-der-aesir", "strasse-der-aesir", "strasse-der-aesir"],
            ["draft", "draft", "draft", "draft"],
            ["card", "page", "keyword", "style"],
            ["card", "page", "keyword", "style"],
            ["flying", "flying", "flying", "flying"],
            ["pack_2_3", "pack-2-3", "pack-2-3", "pack-2-3"],
            ["upper_case_mix9", "upper-case-mix9", "upper-case-mix9", "upper-case-mix9"],
        ];
        for (name, (got, want)) in names.iter().zip(got.iter().zip(want)) {
            assert_eq!(got, &want.map(String::from), "{name:?}");
        }
    }
}
