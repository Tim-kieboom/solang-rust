//! Foreign functions (GRAMMAR 5.21): `extern` blocks, exports and C function pointers.

#[link("c")]
extern "C" {
    #[extern(name("abs"))]
    cAbs(x i32) i32
    pub max(a i32, b i32) i32
    unsafe free(pointer PtrMut<u8>)
}

extern "C" ( unsafe sqrt(x f64) f64 )

#[export("C", name("sol_add"))]
pub add(a i32, b i32) i32 => a + b

type Compare := extern "C" Fn(PtrMut<u8>, PtrMut<u8>) i32
sorter(compare extern "C" Fn(i32, i32) i32) { }

useForeign() {
    result := unsafe { sqrt(2.0) }
    sorter(compareInts)
}
