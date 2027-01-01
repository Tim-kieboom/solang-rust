//! What a nominal type holds, for what only needs its size and its parts: layout and the interpreter.

use crate::Closure;
use ast::AliasKind;
use collect::DefId;

use crate::{Item, Thir, Type, TypeId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// the types of the fields, in the order they are declared
    Struct(Box<[TypeId]>),
    /// the type a `distinct` type holds
    Distinct(TypeId),
    /// the types of the fields of each variant
    Enum(Box<[Box<[TypeId]>]>),
}

/// Where the shapes of the nominal types of one type table are.
pub trait Shapes {
    /// The shape of `def` with `arguments`; `None` when it is not known.
    fn shape_of(&self, def: DefId, arguments: &[TypeId]) -> Option<Shape>;

    /// The bytes of the tag of the enum `def`, when its `#[repr(..)]` says.
    fn tag_of(&self, def: DefId) -> Option<u64>;
}

/// A crate knows the shapes of its types without arguments: one with arguments gets its shape when it is
/// monomorphized.
impl Shapes for Thir {
    fn tag_of(&self, def: DefId) -> Option<u64> {
        match self.shape(def)? {
            Item::Enum(enumeration) => enumeration.tag,
            _ => None,
        }
    }

    fn shape_of(&self, def: DefId, arguments: &[TypeId]) -> Option<Shape> {
        if !arguments.is_empty() {
            // only a program that is monomorphized knows what an instance holds, unless that is the same in
            // every instance, as for `Ptr<T>`, and `[dyn]T`, which holds its `T` through a pointer
            return match self.shape(def)? {
                Item::Struct(structure)
                    if structure.fields.iter().all(|field| {
                        !self.types().has_parameter(field.r#type)
                            || matches!(
                                self.types().get(field.r#type),
                                Type::Named { def, arguments }
                                    if matches!(
                                        self.shape_of(*def, &arguments.iter().copied().collect::<Vec<_>>()),
                                        Some(Shape::Distinct(_))
                                    )
                            )
                    }) =>
                {
                    Some(Shape::Struct(
                        structure.fields.iter().map(|field| field.r#type).collect(),
                    ))
                }
                Item::Alias(alias)
                    if alias.alias == AliasKind::Distinct
                        && !self.types().has_parameter(alias.r#type) =>
                {
                    Some(Shape::Distinct(alias.r#type))
                }
                _ => None,
            };
        }
        match self.shape(def)? {
            Item::Struct(structure) | Item::Closure(Closure { structure, .. }) => Some(
                Shape::Struct(structure.fields.iter().map(|field| field.r#type).collect()),
            ),
            Item::Enum(enumeration) => Some(Shape::Enum(
                enumeration
                    .variants
                    .iter()
                    .map(|variant| variant.fields.iter().map(|field| field.r#type).collect())
                    .collect(),
            )),
            Item::Alias(alias) if alias.alias == AliasKind::Distinct => {
                Some(Shape::Distinct(alias.r#type))
            }
            _ => None,
        }
    }
}
