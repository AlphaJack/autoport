//! Fields of JSON objects, by a name of `autoport_ir::names`.

use serde_json::Value as Json;

/// The value of `key` in `object`; null when it has none.
#[must_use]
pub fn field(object: &Json, key: impl AsRef<str>) -> &Json {
    &object[key.as_ref()]
}
