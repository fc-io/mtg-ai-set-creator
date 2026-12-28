//! How the set agent's less common actions work ([`topics`]): with the
//! lookup tools its instructions only name them, a line each
//! ([`shortened`]), and it reads a topic with the `how_to` tool before it
//! uses one; without the tools they are all in the instructions
//! ([`whole`]). A request about cards is then not sent with how print runs
//! are sized.

use super::prompt::SYSTEM_PROMPT;
use super::tools::Topic;

/// Where the print runs' part of [`SYSTEM_PROMPT`] starts and ends.
const PRINT: [&str; 2] = ["Print runs and boosters (files in print runs/", "Earlier versions: the request lists"];
/// The line of [`SYSTEM_PROMPT`] the other topics go before.
const ONLY: &str = "These are the only actions.";

const REVIEW: Topic = Topic {
    name: "review",
    about: "reply_to_review (a comment in a card's review thread)",
    text: r#"{"type": "reply_to_review", "filename": "ember_hound.toml", "text": "…"}: your comment in the card's review thread, its flag left as it is. People read it there, and in a shared set everyone does: only when the user asks you to reply or comment, saying what they ask for, and say that you posted it. An answer to the user goes in the chat, never there. The request has only the last comments of flagged cards; read_comments gives a card's whole thread. Resolving a review is the user's own click: never say you did it."#,
};

const LINTS: Topic = Topic {
    name: "lints",
    about: "fix_lints (the app's own exact fixes of its lints)",
    text: r#"{"type": "fix_lints", "lints": ["etb-wording"], "cards": ["ember_hound.toml"]}: the app applies its own one-click fixes, exactly as its Issues page does; without lints, of every kind; without cards, on the whole set. Asked to fix wording or lints, use this first, not set_fields: it costs nothing and never guesses. list_lints says how many there are, by kind, and which the app fixes itself; say that number. The app writes under your answer how many it fixed and what is left without a fix of its own: offer to rewrite those cards yourself, and do it only when asked for those too."#,
};

const SETTINGS: Topic = Topic {
    name: "settings",
    about: "set_goals, update_set (the set's goals, its name, description, language, default art style and archetypes)",
    text: r#"{"type": "set_goals", "size": 250, "rarities": {"common": 101}, "colors": {"white": 40, "multicolor": 20}, "types": {"creature": 130}, "creature_share": 55, "curve": {"2": 55, "7+": 6}, "common_curve": {"white": {"2": 5}}, "preset": "bloomburrow", "reset": ["common"]}: only the goals to change, as counts of cards (creature_share is the percent of commons that are creatures); the others stay. preset bases every goal on a real set (time-spiral, zendikar, bloomburrow and so on, or "default"), and drops those set by hand; reset gives goals back to it. When the goals no longer add up (the rarities to the size, say), tell the user.
{"type": "update_set", "name": "Dusk", "description": "…", "language": "sv", "code": "DSK", "art_style": "ink-wash", "copyright": "…", "archetypes": [{"pair": "UR", "name": "Spells", "description": "…"}], "remove_archetypes": ["WB"]}: only the fields to change. An archetype whose pair is there is changed, else added. art_style is a style's id. Change the code or the language only when the user asks for exactly that: every card is drawn in the language, and decks know the set by its code. Settings of the app, keys and sharing aren't yours to change: say where the user does it (Settings, or the Share button)."#,
};

const ARCHIVE: Topic = Topic {
    name: "archive",
    about: "archive_files (cards, lore pages and keywords into the archive), restore_archived",
    text: r#"{"type": "archive_files", "files": ["ember_hound.toml", "places/bog.md", "keywords/swarm.toml"]}: moves cards (by file), lore pages (their path in lore/) and keywords into the set's archive, as deleting them in the sidebar does: a card's art and review thread go along and it leaves the print runs; restore_archived and Undo bring it all back. Only when the user asks to delete, remove or archive them, and only what they name: ask when it isn't clear which. Name every file in one action, never in several answers. For more than ten the app shows how many and which under your answer and waits for the user's yes, so write that nothing is archived until they answer; then {"type": "archive_files", "confirmed": true}. In a shared set the others lose them too, at the next sync: say so."#,
};

const HISTORY: Topic = Topic {
    name: "history",
    about: "restore_version (a card, page or the goals as an earlier version had them)",
    text: r#"read_history tells what changed: of a card, page, goals.toml or set.toml, or the whole set, newest first, with who, when, what an agent was asked and each field before → after. Explain a change from it, never from memory: say who made it, when, what it changed and, for an agent's, what was asked. The saves of one answer are told together: explain them as one change.
{"type": "restore_version", "filename": "ember_hound.toml", "version": "3f2a1b9c0d"}: the whole file as that version left it, as a new save; nothing leaves the history, and Undo takes it back. A version is what the file was after that save, so to take a change back restore the version before it ("previous" is the one before the newest). To bring back only a field, use set_fields with its earlier value instead. Lore pages by path in lore/, goals.toml and set.toml too. Something deleted comes back with restore_archived."#,
};

fn print_part() -> &'static str {
    let from = SYSTEM_PROMPT.find(PRINT[0]).unwrap_or(0);
    let to = SYSTEM_PROMPT.find(PRINT[1]).unwrap_or(from);
    SYSTEM_PROMPT[from..to].trim_end()
}

/// Every topic of a set's agent.
pub fn topics() -> Vec<Topic> {
    let print = Topic {
        name: "print",
        about: "create_boosters, update_boosters, size_runs, generate, check, create_print_run, update_print_run, delete_print_run (print runs and boosters)",
        text: print_part(),
    };
    vec![print, REVIEW, LINTS, SETTINGS, ARCHIVE, HISTORY]
}

/// The instructions with every topic whole, for an agent without tools.
pub fn whole() -> String {
    let own: Vec<&str> = topics().iter().skip(1).map(|topic| topic.text).collect();
    SYSTEM_PROMPT.replacen(ONLY, &format!("{}\n\n{ONLY}", own.join("\n")), 1)
}

/// The instructions with a line for each topic.
pub fn shortened() -> String {
    let lines: Vec<String> = topics().iter().map(|topic| format!("- {}: {}", topic.name, topic.about)).collect();
    let more = format!(
        "More actions, by topic (read a topic with how_to before you use one of its actions):\n{}",
        lines.join("\n")
    );
    SYSTEM_PROMPT.replacen(print_part(), "", 1).replacen(ONLY, &format!("{more}\n\n{ONLY}"), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topics_are_named_with_the_tools_and_whole_without() {
        let (short, whole) = (shortened(), whole());
        for topic in topics() {
            assert!(topic.text.len() > 80, "{}", topic.name);
            assert!(short.contains(&format!("- {}: {}", topic.name, topic.about)), "{}", topic.name);
            assert!(!short.contains(topic.text) && whole.contains(topic.text), "{}", topic.name);
        }
        assert!(short.contains("Earlier versions: the request lists") && short.contains(ONLY));
        assert!(short.contains("Example removing only an obsolete alias"), "only the print part went");
        assert!(short.len() < SYSTEM_PROMPT.len(), "{} {}", short.len(), SYSTEM_PROMPT.len());
    }

    /// What goes to the model with every message, the instructions and its
    /// tools' descriptions, stays no larger than before the topics (10,900
    /// characters in Constructed, 32,600 in a set): a new action's details
    /// go in a topic. `-- --nocapture` prints each part's size.
    #[test]
    fn what_every_message_is_sent_with_stays_short() {
        use super::super::tools::calls::Scope;
        let count = |text: &str| text.chars().count();
        for (what, scope, prompt, most) in [
            ("set", Scope::Set(Default::default()), super::super::tools::system_prompt(true), 32_600),
            (
                "Constructed",
                Scope::Collection { library: Default::default(), folder: None },
                super::super::play::system_prompt(true),
                10_900,
            ),
        ] {
            println!("{what}: instructions {}", count(&prompt));
            let line = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            let list = super::super::tools::server::answer(&scope, line).unwrap();
            let mut all = count(&prompt);
            for tool in list["result"]["tools"].as_array().unwrap() {
                // What of it the CLIs give the model.
                let own =
                    [&tool["name"], &tool["description"], &tool["inputSchema"]].map(|part| count(&part.to_string()));
                println!("{what}: tool {} {}", tool["name"], own.iter().sum::<usize>());
                all += own.iter().sum::<usize>();
            }
            println!("{what}: {all} in all");
            assert!(all <= most, "{what}: {all}");
        }
        println!(
            "without tools: set {}, Constructed {}",
            count(&whole()),
            count(&super::super::play::system_prompt(false))
        );
        for topic in topics().iter().chain(&super::super::play::guide::TOPICS) {
            println!("topic {}: {}, read when needed", topic.name, count(topic.text));
        }
    }
}
