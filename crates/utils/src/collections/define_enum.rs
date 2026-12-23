#[macro_export]
/// Defines a string-backed enum with convenient helpers.
macro_rules! define_str_enum {
    (
        $(#[$enum_doc:meta])*
        $vis:vis enum $enum_name:ident {
            $( $(#[$attr:meta])* $name:ident => $symbol:expr ),* $(,)?
        }
    ) => {

        $(#[$enum_doc])*
        $vis enum $enum_name {
            $(
                $(#[$attr])*
                $name,
            )*
        }

        impl $enum_name {
            /// All enum variants, in declaration order.
            pub const VARIANTS: &[$enum_name] = &[ $( $enum_name::$name, )* ];
            /// All string values corresponding to enum variants.
            pub const STRING_VALUES: &[&str] = &[ $($symbol,)* ];

            /// Returns the string representation of the variant (const-time).
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $( $enum_name::$name => $symbol, )*
                }
            }
        }

        impl std::fmt::Display for $enum_name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.as_str().fmt(f)
            }
        }

        impl std::str::FromStr for $enum_name {
            type Err = ();

            fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
                match s {
                    $( $symbol => Ok($enum_name::$name), )*
                    _ => Err(()),
                }
            }
        }
    };
    (
        $(#[$enum_doc:meta])*
        $vis:vis enum $enum_name:ident {
            $( $(#[$attr:meta])* $name:ident => $symbol:expr, $precedence:expr ),* $(,)?
        }
    ) => {

        $(#[$enum_doc])*
        $vis enum $enum_name {
            $(
                $(#[$attr])*
                $name,
            )*
        }

        impl $enum_name {
            /// All enum variants, in declaration order.
            pub const VARIANTS: &[$enum_name] = &[ $( $enum_name::$name, )* ];
            /// All string values corresponding to enum variants.
            pub const STRING_VALUES: &[&str] = &[ $($symbol,)* ];

            /// Returns the string representation of the variant (const-time).
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $( $enum_name::$name => $symbol, )*
                }
            }

            /// Returns the precedence value of this variant.
            pub const fn precedence(&self) -> Precedence {
                match self {
                    $( $enum_name::$name => $precedence, )*
                }
            }
        }

        impl std::fmt::Display for $enum_name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.as_str().fmt(f)
            }
        }

        impl std::str::FromStr for $enum_name {
            type Err = ();

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $( $symbol => Ok($enum_name::$name), )*
                    _ => Err(()),
                }
            }
        }
    }
}

#[macro_export]
/// Defines a symbol-backed enum that associates each variant with:
/// - a string representation
/// - a [`Symbol`] value
/// - (optionally) a precedence
macro_rules! define_symbols {
    (
        $(#[$enum_doc:meta])*
        $vis:vis enum $enum_name:ident {
            $( $(#[$attr:meta])* $name:ident => $symbol:expr, $symkind:path ),* $(,)?
        }
    ) => {

        $(#[$enum_doc])*
        $vis enum $enum_name {
            $(
                $(#[$attr])*
                $name,
            )*
        }

        impl $enum_name {

            /// All enum variants, in declaration order.
            pub const VARIANTS: &[$enum_name] = &[
                $( $enum_name::$name, )*
            ];

            /// All string values corresponding to enum variants.
            pub const STRING_VALUES: &[&str] = &[
                $( $symbol, )*
            ];

            /// All [`Symbol`] values corresponding to enum variants.
            pub const SYMBOL_VALUES: &[Symbol] = &[
                $( $symkind, )*
            ];

            /// Returns the string representation of the variant (const-time).
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $( $enum_name::$name => $symbol, )*
                }
            }

            /// Returns the [`Symbol`] corresponding to this variant (const-time).
            pub const fn as_symbool(&self) -> Symbol {
                match self {
                    $( $enum_name::$name => $symkind, )*
                }
            }

            /// Parses a variant from its string representation, if `s` matches one.
            pub fn from_str(s: &str) -> Option<Self> {
                match s {
                    $( $symbol => Some($enum_name::$name), )*
                    _ => None,
                }
            }

            /// Returns the variant corresponding to a [`Symbol`], if any matches (const-time).
            pub const fn from_symbool(k: Symbol) -> Option<Self> {
                match k {
                    $( $symkind => Some($enum_name::$name), )*
                    _ => None,
                }
            }
        }
    };
    (
        $(#[$enum_doc:meta])*
        $vis:vis enum $enum_name:ident {
            $( $(#[$attr:meta])* $name:ident => $symbol:expr, $symkind:path, $precedence:expr ),* $(,)?
        }
    ) => {

        $(#[$enum_doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        $vis enum $enum_name {
            $(
                $(#[$attr])*
                $name,
            )*
        }

        impl $enum_name {

            /// All enum variants, in declaration order.
            pub const VARIANTS: &[$enum_name] = &[
                $( $enum_name::$name, )*
            ];

            /// All string values corresponding to enum variants.
            pub const STRING_VALUES: &[&str] = &[
                $( $symbol, )*
            ];

            /// All [`Symbol`] values corresponding to enum variants.
            pub const SYMBOL_VALUES: &[Symbol] = &[
                $( $symkind, )*
            ];

            /// Returns the string representation of the variant (const-time).
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $( $enum_name::$name => $symbol, )*
                }
            }

            /// Returns the [`Symbol`] corresponding to this variant (const-time).
            pub const fn as_symbool(&self) -> Symbol {
                match self {
                    $( $enum_name::$name => $symkind, )*
                }
            }

            /// Returns the variant corresponding to a [`Symbol`], if any matches (const-time).
            pub const fn from_symbool(k: Symbol) -> Option<Self> {
                match k {
                    $( $symkind => Some($enum_name::$name), )*
                    _ => None,
                }
            }

            /// Returns the precedence value of this variant.
            pub const fn precedence(&self) -> Precedence {
                match self {
                    $( $enum_name::$name => $precedence, )*
                }
            }
        }

        impl std::str::FromStr for $enum_name {
            type Err = ();

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $( $symbol => Ok($enum_name::$name), )*
                    _ => Err(()),
                }
            }
        }
    }
}

/// Defines an enum together with its **tag**: a copyable, payload-free enum with one unit variant per variant
/// of the first, and a `tag()` method that maps a value to its tag.
///
/// Tests compare tags (`fault.kind.tag() == FaultTag::PositionalAfterNamed`), never messages or `Debug`
/// strings. The attributes of the enum and of its variants (`#[derive(..)]`, `#[error("..")]`) and the
/// fields of a variant (with their own attributes) are passed through untouched, so a derive such as
/// `thiserror::Error` sees the enum as if it was written by hand. The tag lists the same variants, so it can
/// never fall out of step with the enum.
///
/// ```ignore
/// define_tagged_enum! {
///     #[derive(Debug, Clone)]
///     pub enum Shape => ShapeTag {
///         Empty,
///         Circle(f32),
///         Rect { w: f32, h: f32 },
///     }
/// }
///
/// assert_eq!(Shape::Circle(1.0).tag(), ShapeTag::Circle);
/// ```
#[macro_export]
macro_rules! define_tagged_enum {
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $name:ident => $tag:ident {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident
                $( ( $($tuple:tt)* ) )?
                $( { $($named:tt)* } )?
            ),* $(,)?
        }
    ) => {
        $(#[$enum_meta])*
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                $variant
                $( ( $($tuple)* ) )?
                $( { $($named)* } )?,
            )*
        }

        /// The variant of the enum without its payload.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $tag {
            $( $variant, )*
        }

        impl $name {
            /// The payload-free tag of this value.
            pub fn tag(&self) -> $tag {
                match self {
                    $( $name::$variant { .. } => $tag::$variant, )*
                }
            }
        }

        impl $tag {
            /// Every tag, in declaration order.
            pub const ALL: &[$tag] = &[ $( $tag::$variant, )* ];
        }

        impl std::fmt::Display for $tag {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Debug::fmt(self, f)
            }
        }
    };
}
