//! The JSON of an answer's ```actions block ([`super::actions`]): where
//! the block is and the value it holds. The JSON parser decides where the
//! value ends, so a ``` inside a string (a code block in a lore page's
//! Markdown) can't end the block, and what follows the value (the closing
//! fence, more text) is ignored.

use serde::Deserialize as _;
use serde_json::Value;

/// The start of the actions block.
pub const FENCE: &str = "```actions";

/// The JSON value in the last ```actions block, if there is one, or the
/// error to show. A block cut off at the end (no closing fence) still
/// counts when its JSON is whole.
/// The error says whether the block was cut off (its JSON breaks off).
pub fn actions_value(answer: &str) -> Option<Result<Value, (String, bool)>> {
    let start = answer.rfind(FENCE)? + FENCE.len();
    let mut json = serde_json::Deserializer::from_str(answer[start..].trim_start());
    Some(Value::deserialize(&mut json).map_err(|err| match err.is_eof() {
        true => (
            format!(
                "The agent's answer looks cut off: its actions stop partway through, so none were made; \
                 try asking again, perhaps for fewer changes at once ({err})"
            ),
            true,
        ),
        false => (format!("The agent's actions aren't valid JSON: {err}"), false),
    }))
}
