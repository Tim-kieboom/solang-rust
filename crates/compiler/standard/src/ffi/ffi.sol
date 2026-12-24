// std.ffi (GRAMMAR 5.21): the C types whose size or sign depends on the target. The compiler gives each its size
// from the target, so the type written here is only its usual one. `PtrMut`, `CStr` and `CString` are still to
// come.

pub type CChar := distinct i8
pub type CSChar := distinct i8
pub type CUChar := distinct u8
pub type CShort := distinct i16
pub type CUShort := distinct u16
pub type CInt := distinct i32
pub type CUInt := distinct u32
pub type CLong := distinct i64
pub type CULong := distinct u64
pub type CLongLong := distinct i64
pub type CULongLong := distinct u64
pub type CSize := distinct uint
pub type CSSize := distinct int
pub type CWChar := distinct i32

pub import crate.ptr.Ptr
