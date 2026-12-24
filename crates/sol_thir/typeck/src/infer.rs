//! The inference variables of one body. A variable is a type, or a number whose type is not known yet, and
//! unifying two makes them one. A variable never stands for a type with variables inside it.

use std::collections::HashSet;

use collect::DefId;
use thir::{Type, TypeId, TypeTable};
use vocab::InternalType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Variable(usize);

/// What a variable without a type can still become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Any,
    /// an integer literal without a suffix
    Integer,
    /// a float literal without a suffix
    Float,
}

#[derive(Debug, Clone, Copy)]
enum Slot {
    Unknown(Class),
    Known(TypeId),
    Same(Variable),
}

/// Why two variables cannot be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conflict {
    Mismatch,
    /// a float literal where an integer is
    FloatToInt,
    /// an integer literal where a float is
    IntegerAsFloat,
}

#[derive(Debug, Default)]
pub(crate) struct Inference {
    slots: Vec<Slot>,
    /// the named types that a number without a suffix may be: the C types
    integers: HashSet<DefId>,
}

impl Inference {
    pub(crate) fn new(integers: impl IntoIterator<Item = DefId>) -> Self {
        Self {
            slots: Vec::new(),
            integers: integers.into_iter().collect(),
        }
    }

    pub(crate) fn unknown(&mut self, class: Class) -> Variable {
        self.push(Slot::Unknown(class))
    }

    pub(crate) fn known(&mut self, r#type: TypeId) -> Variable {
        self.push(Slot::Known(r#type))
    }

    fn push(&mut self, slot: Slot) -> Variable {
        self.slots.push(slot);
        Variable(self.slots.len() - 1)
    }

    fn root(&self, mut variable: Variable) -> Variable {
        while let Slot::Same(next) = self.slots[variable.0] {
            variable = next;
        }
        variable
    }

    /// The type of `variable`, when it has one already.
    pub(crate) fn known_type(&self, variable: Variable) -> Option<TypeId> {
        match self.slots[self.root(variable).0] {
            Slot::Known(r#type) => Some(r#type),
            Slot::Unknown(_) | Slot::Same(_) => None,
        }
    }

    pub(crate) fn is_error(&self, variable: Variable) -> bool {
        self.known_type(variable) == Some(TypeId::ERROR)
    }

    /// Makes `left` and `right` one type. The error type goes with every type and changes none.
    pub(crate) fn unify(
        &mut self,
        left: Variable,
        right: Variable,
        table: &TypeTable,
    ) -> Result<(), Conflict> {
        let (left, right) = (self.root(left), self.root(right));
        if left == right {
            return Ok(());
        }
        match (self.slots[left.0], self.slots[right.0]) {
            (Slot::Known(a), Slot::Known(b)) => {
                if a == b || a == TypeId::ERROR || b == TypeId::ERROR {
                    Ok(())
                } else {
                    Err(Conflict::Mismatch)
                }
            }
            (Slot::Unknown(a), Slot::Unknown(b)) => {
                let class = match (a, b) {
                    (Class::Any, other) | (other, Class::Any) => other,
                    _ if a == b => a,
                    _ => return Err(Conflict::Mismatch),
                };
                self.slots[right.0] = Slot::Unknown(class);
                self.slots[left.0] = Slot::Same(right);
                Ok(())
            }
            (Slot::Unknown(class), Slot::Known(r#type)) => {
                self.bind(left, class, right, r#type, table)
            }
            (Slot::Known(r#type), Slot::Unknown(class)) => {
                self.bind(right, class, left, r#type, table)
            }
            // a root is never `Same`
            (Slot::Same(_), _) | (_, Slot::Same(_)) => Ok(()),
        }
    }

    fn bind(
        &mut self,
        unknown: Variable,
        class: Class,
        known: Variable,
        r#type: TypeId,
        table: &TypeTable,
    ) -> Result<(), Conflict> {
        let conflict = match (class, table.get(r#type)) {
            (Class::Any, _) => None,
            (Class::Integer, Type::Named(def)) if self.integers.contains(def) => None,
            // a number stays a number, so that its own checks are still made
            (_, Type::Error) => return Ok(()),
            (Class::Integer, Type::Primitive(primitive)) if is_integer(*primitive) => None,
            (Class::Integer, Type::Primitive(primitive)) if is_float(*primitive) => {
                Some(Conflict::IntegerAsFloat)
            }
            (Class::Float, Type::Primitive(primitive)) if is_float(*primitive) => None,
            (Class::Float, Type::Primitive(primitive)) if is_integer(*primitive) => {
                Some(Conflict::FloatToInt)
            }
            _ => Some(Conflict::Mismatch),
        };
        match conflict {
            Some(conflict) => Err(conflict),
            None => {
                self.slots[unknown.0] = Slot::Same(known);
                Ok(())
            }
        }
    }

    /// [`Inference::finish`] now rather than at the end of the body, for where the type must be known.
    pub(crate) fn decide(&mut self, variable: Variable, thir: &mut thir::Thir) -> TypeId {
        let r#type = self.finish(variable, thir);
        let root = self.root(variable);
        self.slots[root.0] = Slot::Known(r#type);
        r#type
    }

    /// The type of `variable` once the body is checked: a number nothing decided is `int` or `f64`.
    pub(crate) fn finish(&self, variable: Variable, thir: &mut thir::Thir) -> TypeId {
        match self.slots[self.root(variable).0] {
            Slot::Known(r#type) => r#type,
            Slot::Unknown(Class::Integer) => thir.intern(Type::Primitive(InternalType::Int)),
            Slot::Unknown(Class::Float) => thir.intern(Type::Primitive(InternalType::F64)),
            Slot::Unknown(Class::Any) | Slot::Same(_) => TypeId::ERROR,
        }
    }
}

pub(crate) fn is_integer(primitive: InternalType) -> bool {
    use InternalType::*;
    matches!(
        primitive,
        Uint | U8 | U16 | U32 | U64 | U128 | Int | I8 | I16 | I32 | I64 | I128
    )
}

pub(crate) fn is_float(primitive: InternalType) -> bool {
    matches!(primitive, InternalType::F32 | InternalType::F64)
}
