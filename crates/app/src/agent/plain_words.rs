//! What the chat says went wrong, in words a person reads: never an action's
//! name (`update_set`) nor a file's (`card/bolt.toml`); and an answer whose
//! changes weren't made never says that they were.

use std::path::Path;

use super::AgentReply;

/// What each action tries, for "Couldn't …".
const TRIES: &[(&str, &str)] = &[
    ("create_card", "make the card"),
    ("update_card_type", "change the card type"),
    ("update_card", "change the card"),
    ("set_fields", "change the card"),
    ("rename_card", "rename the card's file"),
    ("copy_card_from_set", "copy the card"),
    ("copy_art", "copy the art"),
    ("generate_art", "draw the art"),
    ("open", "open the card"),
    ("create_lore", "write the lore page"),
    ("update_lore", "change the lore page"),
    ("rename_lore", "rename the lore page"),
    ("create_art_style", "make the art style"),
    ("update_art_style", "change the art style"),
    ("create_keyword", "make the keyword"),
    ("update_keyword", "change the keyword"),
    ("update_dictionary", "change the dictionary"),
    ("update_notes", "change the Agent Instructions"),
    ("set_check", "change the check"),
    ("remove_check", "remove the check"),
    ("restore_archived", "bring it back from the archive"),
    ("archive_files", "archive that"),
    ("fix_lints", "fix that"),
    ("set_goals", "change the goals"),
    ("update_set", "change the set's settings"),
    ("restore_version", "bring that version back"),
    ("reply_to_review", "reply in the review"),
    ("create_print_run", "make the print run"),
    ("update_print_run", "change the print run"),
    ("delete_print_run", "delete the print run"),
    ("create_boosters", "make the boosters"),
    ("update_boosters", "change the boosters"),
    ("size_runs", "size the print runs"),
    ("generate", "generate that"),
    ("check", "check that"),
    ("create_deck", "make the deck"),
    ("deck_from_list", "make a deck of the list"),
    ("add_cards", "add the cards"),
    ("remove_cards", "take the cards out"),
    ("set_cards", "set the cards"),
    ("move_cards", "move the cards"),
    ("set_basics", "set the basic lands"),
    ("suggest_lands", "suggest lands"),
    ("sort_deck", "sort the deck"),
    ("place_cards", "place the cards"),
    ("set_deck_notes", "change the deck's notes"),
    ("set_deck_flag", "flag the deck"),
    ("rename_deck", "rename the deck"),
    ("duplicate_deck", "copy the deck"),
    ("move_deck", "move the deck"),
    ("copy_deck", "copy the deck"),
    ("move_folder", "move the folder"),
    ("copy_folder", "copy the folder"),
    ("create_folder", "make the folder"),
    ("rename_folder", "rename the folder"),
    ("remove_folder", "remove the folder"),
    ("archive_deck", "archive the deck"),
    ("restore_deck", "bring the deck back"),
    ("create_collection", "make the collection"),
    ("rename_collection", "rename the collection"),
    ("set_format_sets", "change the format's sets"),
    ("swap_card", "swap the card"),
];

/// What an answer says when all it asked for failed.
const NONE_MADE: &str = "Nothing was changed.";
/// When some of it did.
const SOME_MADE: &str = "Not all of it could be done:";
/// When it asked for what is so already.
pub const SO_ALREADY: &str = "Nothing was changed: it is that way already.";

/// `error`, of an answer's actions, for the chat of the set (or library) at
/// `root`.
pub fn error(root: &Path, error: &str) -> String {
    let mut said = error.to_owned();
    // "set_fields bolt.toml: …", "update_set: …": what was tried comes first.
    if let Some((action, tries)) = TRIES.iter().find(|(action, _)| starts_with_word(error, action))
        && let Some((of, why)) = error[action.len()..].split_once(": ")
    {
        let of = of.trim();
        let own = (!of.is_empty()).then(|| name_of(root, of));
        said = match own {
            Some(name) => format!("Couldn't {tries} ({name}): {why}"),
            None => format!("Couldn't {tries}: {why}"),
        };
    }
    // Any action or file named inside it.
    let words: Vec<String> = said.split(' ').map(|word| in_words(root, word)).collect();
    words.join(" ")
}

fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|rest| rest.starts_with([' ', ':']))
}

/// `text` with a capital first letter.
pub fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// One word of an error: an action as what it does, a file as its name.
fn in_words(root: &Path, word: &str) -> String {
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
    let own = match TRIES.iter().find(|(action, _)| *action == bare && action.contains('_')) {
        Some((_, tries)) => Some(format!("“{tries}”")),
        None => [".toml", ".md"].iter().any(|end| bare.ends_with(end)).then(|| name_of(root, bare)),
    };
    own.map_or_else(|| word.to_owned(), |own| word.replacen(bare, &own, 1))
}

/// What the file `file` is called, by its card, page or keyword; else the
/// words of its name.
fn name_of(root: &Path, file: &str) -> String {
    let file = file.trim_matches('"');
    let places = [file.to_owned(), format!("card/{file}"), format!("lore/{file}"), format!("keywords/{file}")];
    let known = places.iter().filter(|place| root.join(place).is_file());
    let named = known.filter_map(|place| super::archiving::name_of(root, place)).next();
    named.unwrap_or_else(|| {
        let base = file.rsplit('/').next().unwrap_or(file);
        base.trim_end_matches(".toml").trim_end_matches(".md").replace('_', " ")
    })
}

/// Has `reply`, whose answer `asked` for actions, say what came of them: that
/// nothing was changed when none could be made or all was so already. `said`:
/// the app has told what came of it already.
pub fn say_what_came(reply: &mut AgentReply, asked: bool, said: bool) {
    if !asked || reply.cut_off.is_some() || reply.bad_json.is_some() {
        return;
    }
    let came = match (reply.actions.is_empty(), reply.errors.is_empty()) {
        (true, false) => NONE_MADE,
        (false, false) => SOME_MADE,
        (true, true) if !said => SO_ALREADY,
        _ => return,
    };
    reply.text = format!("{}\n\n{came}", reply.text).trim().to_owned();
}

/// `reply`, of the built-in helper, without `lead` ("Done.") when not all of
/// it was: what the app says of it stands alone.
pub fn honest(mut reply: AgentReply, lead: &str) -> AgentReply {
    if (reply.actions.is_empty() || !reply.errors.is_empty())
        && let Some(rest) = reply.text.strip_prefix(lead)
    {
        reply.text = rest.trim().to_owned();
    }
    reply
}

/// What a message says whose changes couldn't be written at all, instead of
/// `text`, the built-in helper's or a model's.
pub fn not_written(text: &str) -> String {
    let rest =
        ["Done.", "Archived.", "Posted your reply in the review."].iter().find_map(|lead| text.strip_prefix(lead));
    format!("{NONE_MADE}\n\n{}", rest.unwrap_or(text).trim()).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_name_no_action_and_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("card")).unwrap();
        std::fs::write(root.join("card/bolt.toml"), "name = \"Lightning Bolt\"\n").unwrap();
        for (error, words) in [
            (
                "update_set: nothing to change was given",
                "Couldn't change the set's settings: nothing to change was given",
            ),
            ("set_fields bolt.toml: it has no face 3", "Couldn't change the card (Lightning Bolt): it has no face 3"),
            ("update_card night_owl.toml without toml", "“change the card” night owl without toml"),
            (
                "There is no card file night_owl.toml. Did you mean bolt.toml?",
                "There is no card file night owl. Did you mean Lightning Bolt?",
            ),
            ("deck Burn: no cards given", "deck Burn: no cards given"),
        ] {
            assert_eq!(super::error(root, error), words);
        }
    }

    #[test]
    fn an_answer_never_says_done_when_it_isnt() {
        let of = |errors: &[&str], said: bool| {
            let errors = errors.iter().map(|error| error.to_string()).collect();
            let mut reply = AgentReply { text: "Done.".into(), errors, ..Default::default() };
            say_what_came(&mut reply, true, said);
            honest(reply, "Done.").text
        };
        assert_eq!(of(&["no such card"], false), "Nothing was changed.");
        assert_eq!(of(&[], false), "Nothing was changed: it is that way already.");
        assert_eq!(of(&[], true), "");
        let mut plain = AgentReply::text("Four lands more.");
        say_what_came(&mut plain, false, false);
        assert_eq!(plain.text, "Four lands more.");
        assert_eq!(not_written("Done.\n\nFixed 3."), "Nothing was changed.\n\nFixed 3.");
    }
}
