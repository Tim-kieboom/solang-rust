// std.cell (GRAMMAR 5.20): values that are changed through a `&`, on one thread. So far `Cell`.

import crate.ptr.{Ptr, PtrMut}
import crate.mem.drop

/// A value that is changed through a `&`. No reference to it is given out, so a change never moves what someone
/// is looking at: it is read as a copy, or swapped for another.
///
/// The compiler knows it by name: what may be written through a `&` borrows like what may be written through
/// `&mut`, and the backend promises nothing about it.
#[lang(cell)]
pub struct Cell<T>(value T)::{
    /// `Cell.(value)`.
    pub This.(value T) => This(value: value)

    /// Puts `value` in, and gives what was there.
    pub replace(&this, value T) T {
        // the value is all of the cell, so it is where the cell is; `&this.value` of a text would be its bytes
        place := PtrMut<T>.(uint.(Ptr.from(this)))
        unsafe {
            old := place.read()
            place.write(value)
            old
        }
    }

    /// Puts `value` in, and drops what was there.
    pub set(&this, value T) {
        drop(this.replace(value))
    }

    /// The value, once nothing else holds the cell.
    pub intoInner(this) T => this.value
}

Cell<T>::where T: AutoClone {
    /// A copy of the value.
    pub get(&this) T => this.value.copy
}
