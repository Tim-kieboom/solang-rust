//! Unsafe code and `undefined` (GRAMMAR 5.12, 5.31).

unsafe readRaw(pointer Ptr<u8>) u8 => pointer.read()
pub unsafe const writeRaw(pointer PtrMut<u8>, value u8) { pointer.write(value) }

useUnsafe() {
    zero := u8.(undefined)
    buffer := unsafe { Buffer.(undefined) }
    value := unsafe { readRaw(pointer) }
    unsafe {
        writeRaw(target, 1)
    }
    nested := unsafe { unsafe { 1 } }
}
