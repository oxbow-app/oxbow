//! Reading a tool call's arguments.

use serde_json::Value;

use super::outcome::Refusal;

pub(super) fn required_str<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    optional_str(arguments, key)
        .ok_or_else(|| Refusal::blocked(format!("The `{key}` argument is required.")))
}

pub(super) fn optional_str<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
}
