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
    vec![print, REVIEW, LINTS]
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
}
