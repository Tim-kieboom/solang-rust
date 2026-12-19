//! Trait implementations (GRAMMAR 2.3, 5.14, 5.16): `impl`, stacked impls and associated types.

struct Span(start uint, len uint)
struct Connection(socket Socket)
struct Wrapper2<T>(v T)

// a block implementation
Span::impl Debug {
    fmt(&this, f &mut Formatter) none { f.write("span") }
}

// the compact form: one method, no braces; `const` is on the impl
Span::impl const Len len(&this) uint => this.len

// inside a method block
Span::{
    impl const Len len(&this) uint => this.len
    impl AutoCopy{}
    value(&this) uint => this.start
}

// stacked marker impls
Span::impl(Debug, Clone, AutoCopy, PartialEq, Eq, Serialize, Deserialize) {}
Span::{
    impl(Debug, Clone) {}
}

// generics on the impl, a bound `This`, associated types
Wrapper2<T>::impl From<T>{ This.(v T) => This{v} }
MolFault::impl<E: Into<MolFaultKind>> From<E>{ This.(e E) => This{kind: e.into(), ..} }
Span::impl Iterator {
    type Item := uint
    next(&mut this) ?uint => None
}
Span::impl<T> Convert<T> where T: Copy {
    into(this) T => todo()
}

// array heads and blanket impls
[dyn]Fault::impl Report { report(&this) str => todo() }
<E: Serialize> [dyn]E::impl Serialize {}
<T: Deserialize<'static>> T::impl DeserializeOwned {}

// destruction
Connection::impl Drop { drop(&mut this) { this.socket.close() } }

unsafeImpl() {}
Span::unsafe impl Marker {}

useDrop() {
    guard := onExit(Fn{=> log("done") })
    drop(connection)
}
