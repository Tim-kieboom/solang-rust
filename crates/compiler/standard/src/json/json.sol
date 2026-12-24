// std.json: JSON text from values (docs/SERDE.md 5). Not in docs/PRELUDE.md yet. A stub: the signature is the contract,
// the body is a placeholder.

pub type JsonStr := str
pub struct JsonError(message str)

pub toString<T>(value &T) Res<JsonStr, JsonError> => todo()
