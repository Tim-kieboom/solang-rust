// std.io (docs/PRELUDE.md 8): the console and the errors of input and output. A stub: `Read`, `Write` and the
// standard streams come when a mock needs them.

pub enum IoError(
    NotFound,
    PermissionDenied,
    Other(str),
)

/// Writes to standard output. A failed write (a closed pipe) is dropped.
pub print(value impl Display) => todo()

pub println(value impl Display) => todo()

pub eprintln(value impl Display) => todo()
