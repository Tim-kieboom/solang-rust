// std.time (docs/PRELUDE.md 8): durations and clocks. A stub: the signatures are the contract, the bodies are placeholders.

pub struct Duration(nanos u64)

pub struct Instant(nanos u64)

pub struct SystemTime(nanos u64)

Instant::{
    pub now() This => This(nanos: 0)
}

SystemTime::{
    pub now() This => This(nanos: 0)
}
