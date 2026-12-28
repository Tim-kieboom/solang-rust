// std.ffi (GRAMMAR 5.21): the C types whose size or sign depends on the target. The compiler gives each its size
// from the target, so the type written here is only its usual one. `CStr` and `CString` are still to come.

#[lang(CChar)]
pub type CChar := distinct i8
#[lang(CSChar)]
pub type CSChar := distinct i8
#[lang(CUChar)]
pub type CUChar := distinct u8
#[lang(CShort)]
pub type CShort := distinct i16
#[lang(CUShort)]
pub type CUShort := distinct u16
#[lang(CInt)]
pub type CInt := distinct i32
#[lang(CUInt)]
pub type CUInt := distinct u32
#[lang(CLong)]
pub type CLong := distinct i64
#[lang(CULong)]
pub type CULong := distinct u64
#[lang(CLongLong)]
pub type CLongLong := distinct i64
#[lang(CULongLong)]
pub type CULongLong := distinct u64
#[lang(CSize)]
pub type CSize := distinct uint
#[lang(CSSize)]
pub type CSSize := distinct int
#[lang(CWChar)]
pub type CWChar := distinct i32

pub import crate.ptr.{Ptr, PtrMut}
