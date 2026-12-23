use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    pub enum InternalType {
        None => "none",
        Uint => "uint",
        U8 => "u8",
        U16 => "u16",
        U32 => "u32",
        U64 => "u64",
        U128 => "u128",
        Int => "int",
        I8 => "i8",
        I16 => "i16",
        I32 => "i32",
        I64 => "i64",
        I128 => "i128",
        F32 => "f32",
        F64 => "f64",
        Bool => "bool",
        Char => "char",
        Never => "never",
    }
}
