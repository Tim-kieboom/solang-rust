//! A type as written, in the HIR, to the type it is, in the THIR.

use ast::{AliasKind, ArrayKind, Mutable, ViewKind};
use collect::DefId;
use hir::{ItemKind, Path, Resolution, TypeKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::InternalType;

use crate::Checker;

/// How far the target of an alias is worked out.
pub(crate) enum AliasState {
    /// asked for and not done yet: asking again is a cycle
    Resolving,
    Done(TypeId),
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type `written` stands for. `this` is what `This` means here.
    pub(crate) fn lower_type(&mut self, written: &hir::Type, this: Option<TypeId>) -> TypeId {
        let lowered = match &written.kind {
            TypeKind::Path(path) => return self.path_type(path, this),
            TypeKind::Ref { mutable, inner, .. } => Type::Reference {
                mutable: *mutable,
                inner: self.lower_type(inner, this),
            },
            TypeKind::Pointer(inner) => Type::Pointer(self.lower_type(inner, this)),
            TypeKind::Tuple(items) => Type::Tuple(Arr::from_vec(
                items
                    .iter()
                    .map(|item| self.lower_type(item, this))
                    .collect(),
            )),
            TypeKind::Array {
                kind: ArrayKind::Inferred,
                ..
            } => return self.unsupported_type("`[_]` in a signature", written.span),
            // `[&]T` and `[&mut]T` are `&[..]T` and `&mut [..]T` (GRAMMAR 3.3)
            TypeKind::Array {
                kind: kind @ (ArrayKind::RefSlice | ArrayKind::MutRefSlice),
                element,
                ..
            } => {
                let element = self.lower_type(element, this);
                let inner = self.thir.intern(Type::Array {
                    kind: ArrayKind::Unsized,
                    element,
                });
                let mutable = match kind {
                    ArrayKind::MutRefSlice => Mutable::Mut,
                    _ => Mutable::Immut,
                };
                Type::Reference { mutable, inner }
            }
            TypeKind::Array { kind, element, .. } => Type::Array {
                kind: *kind,
                element: self.lower_type(element, this),
            },
            TypeKind::Bound { .. } => {
                return self.unsupported_type("an associated type", written.span);
            }
            TypeKind::Function { .. } => {
                return self.unsupported_type("a function type", written.span);
            }
            TypeKind::Weak(_) => return self.unsupported_type("`weak`", written.span),
            TypeKind::Optional(_) => {
                return self.unsupported_type("an optional type", written.span);
            }
            TypeKind::View { .. } => return self.unsupported_type("a view type", written.span),
            TypeKind::Dyn(_) => return self.unsupported_type("`dyn`", written.span),
            TypeKind::Opaque(_) => return self.unsupported_type("`impl` as a type", written.span),
            TypeKind::NamedTuple(_) => return self.unsupported_type("a named tuple", written.span),
            TypeKind::Infer => return self.unsupported_type("`_` in a signature", written.span),
            TypeKind::Error => Type::Error,
        };
        self.thir.intern(lowered)
    }

    fn path_type(&mut self, path: &Path, this: Option<TypeId>) -> TypeId {
        if path.resolution == Resolution::Error {
            return TypeId::ERROR;
        }
        if let Resolution::Definition(def) = path.resolution
            && Some(def) == self.language.ptr
            && path.tail.is_empty()
            && let [pointee] = &*path.generics
        {
            let pointee = self.lower_type(pointee, this);
            let byte = self.thir.intern(Type::Primitive(InternalType::U8));
            return match pointee {
                TypeId::ERROR => TypeId::ERROR,
                _ if pointee == byte => self.thir.intern(Type::RawPointer(pointee)),
                _ => self.unsupported_type("a `Ptr` of anything but `u8`", path.span),
            };
        }
        if !path.generics.is_empty() {
            return self.unsupported_type("a generic type", path.span);
        }
        if !path.tail.is_empty() {
            return self.unsupported_type("an associated type", path.span);
        }
        match (path.resolution, this) {
            (Resolution::Primitive(primitive), _) => self.thir.intern(Type::Primitive(primitive)),
            (Resolution::Definition(def), _) => self.named(def, path.span),
            (Resolution::ThisType, Some(this)) => this,
            _ => self.unsupported_type("this type", path.span),
        }
    }

    /// The type a definition names.
    pub(crate) fn named(&mut self, def: DefId, span: Span) -> TypeId {
        let Some(item) = self.item_of(def) else {
            return self.unsupported_type("this type", span);
        };
        match &item.kind {
            ItemKind::Struct(_) | ItemKind::Enum(_) => self.thir.intern(Type::named(def)),
            // nominal: naming it does not ask what it holds, which may be itself; its faults are reported where
            // it is declared
            ItemKind::Alias(alias) if alias.alias == AliasKind::Distinct => {
                self.thir.intern(Type::named(def))
            }
            ItemKind::Alias(_) => self.alias_target(def, span),
            ItemKind::Error => TypeId::ERROR,
            ItemKind::Trait(_) => self.unsupported_type("a trait as a type", span),
            ItemKind::Function(_) | ItemKind::Implementation(_) | ItemKind::Global(_) => {
                self.unsupported_type("this type", span)
            }
        }
    }

    /// What the alias `def` names, worked out once, so that its faults are reported once. `asked_at` is where
    /// the alias is used.
    pub(crate) fn alias_target(&mut self, def: DefId, asked_at: Span) -> TypeId {
        match self.aliases.get(&def) {
            Some(AliasState::Done(target)) => return *target,
            Some(AliasState::Resolving) => {
                return self.unsupported_type("a type that names itself", asked_at);
            }
            None => (),
        }
        // what a C type holds is the target's to say, not the declaration's
        if let Some(c_type) = self.language.c_types.get(&def) {
            let primitive = c_type.primitive(self.target);
            return self.thir.intern(Type::Primitive(primitive));
        }
        let Some(item) = self.item_of(def) else {
            return TypeId::ERROR;
        };
        let ItemKind::Alias(alias) = &item.kind else {
            return TypeId::ERROR;
        };

        // only a plain alias can be a cycle: see `named` for a `distinct` type
        if alias.alias == AliasKind::Alias {
            self.aliases.insert(def, AliasState::Resolving);
        }
        let target = if !alias.generics.parameters.is_empty() {
            self.unsupported_type("a generic type", item.span)
        } else if alias.view == ViewKind::View {
            self.unsupported_type("a view type", item.span)
        } else if alias.limit.is_some() {
            self.unsupported_type("a `limit` type", item.span)
        } else {
            self.lower_type(&alias.r#type, None)
        };
        self.aliases.insert(def, AliasState::Done(target));
        target
    }
}
