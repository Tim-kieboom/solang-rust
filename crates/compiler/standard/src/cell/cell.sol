// std.cell (GRAMMAR 5.20): values that are changed through a `&`, on one thread. So far `Cell` and `RefCell`.

import crate.ptr.{Ptr, PtrMut}
import crate.mem.drop
import crate.panic.panic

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

// the only field, so that its address is a plain one whatever `T` is
struct Slot<T>(value T)

/// A value that is lent through a `&`: to any number of readers, or to one writer. Which it is is checked when
/// the program runs, and lending it the other way at the same time is a panic.
pub struct RefCell<T>(slot Slot<T>, lent Cell<int>)::{
    /// `RefCell.(value)`.
    pub This.(value T) => This(slot: Slot(value: value), lent: Cell.(0))

    /// The value to read, for as long as the result lives.
    pub borrow(&this) Ref<T>& {
        readers := this.lent.get()
        if readers < 0 {
            panic("the value is already lent to a writer")
        }
        this.lent.set(readers + 1)
        Ref(value: &this.slot.value, lent: &this.lent)
    }

    /// The value to change, for as long as the result lives.
    pub borrowMut(&this) RefMut<T>& {
        if this.lent.get() != 0 {
            panic("the value is already lent")
        }
        this.lent.set(-1)
        place := PtrMut<Slot<T>>.(uint.(Ptr.from(&this.slot)))
        // nothing else reaches the value until the result is dropped, which the count holds to
        slot := unsafe { place.asMutOnce(this) }
        RefMut(value: &mut slot.value, lent: &this.lent)
    }

    /// Puts `value` in, and gives what was there.
    pub replace(&this, value T) T {
        if this.lent.get() != 0 {
            panic("the value is already lent")
        }
        // not through a guard, whose borrow of the cell the result would seem to keep
        place := PtrMut<T>.(uint.(Ptr.from(&this.slot)))
        unsafe {
            old := place.read()
            place.write(value)
            old
        }
    }

    /// The value, once nothing else holds the cell.
    pub intoInner(this) T => this.slot.value
}

/// What `RefCell.borrow` gives.
#[no(Clone)]
pub struct Ref<T>&(value &T, lent &Cell<int>)

Ref<T>::impl Deref {
    type Target := T
    deref(&this) &T => this.value
}

Ref<T>::impl Drop drop(&mut this) {
    this.lent.set(this.lent.get() - 1)
}

/// What `RefCell.borrowMut` gives.
#[no(Clone)]
pub struct RefMut<T>&(value &mut T, lent &Cell<int>)

RefMut<T>::impl Deref {
    type Target := T
    deref(&this) &T => &*this.value
}

RefMut<T>::impl DerefMut {
    derefMut(&mut this) &mut T => &mut *this.value
}

RefMut<T>::impl Drop drop(&mut this) {
    this.lent.set(0)
}
