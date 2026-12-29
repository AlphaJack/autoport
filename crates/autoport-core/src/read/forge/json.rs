//! Fields of the manifest's JSON objects.

use serde_json::Value as Json;

use crate::names::{ForgeKey, Name as _};

/// The value of `key` in `object`, one of the manifest's objects; null when it has none.
#[must_use]
pub fn field(object: &Json, key: ForgeKey) -> &Json {
    &object[key.as_str()]
}
