// std.io (docs/PRELUDE.md 8): errors of input and output. A stub: `Read`, `Write` and the standard streams come when a mock needs them.

pub enum IoError(
    NotFound,
    PermissionDenied,
    Other(str),
)
