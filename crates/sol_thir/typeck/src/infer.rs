//! The inference variables of one body. A variable is a type, a number whose type is not known yet, or a type
//! with variables inside it (`&x` of an undecided `x`), and unifying two makes them one.

use std::collections::HashSet;

use ast::{ArrayKind, Mutable};
use collect::DefId;
use thir::{Type, TypeId, TypeTable};
use utils::collections::array::Arr;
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

/// What a type that holds other types is, apart from them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
    Named(DefId),
    Reference(Mutable),
    Pointer,
    Tuple,
    Array(ArrayKind),
    /// `[N]T` of a parameter `N`: it holds the length and the element
    Counted,
    /// an associated type, of the type it holds
    Associated(DefId),
    /// `dyn Trait`, which holds what its associated types are
    Dyn(DefId, Arr<DefId>),
    /// `impl Bound` of a function, which holds this many type arguments, then what its associated types are
    Opaque(DefId, usize, Arr<DefId>),
}

impl Shape {
    /// The shape of `r#type` and the types it holds; `None` for a parameter and the error type.
    pub(crate) fn of(r#type: &Type) -> Option<(Self, Vec<TypeId>)> {
        Some(match r#type {
            Type::Primitive(_)
            | Type::Parameter { .. }
            | Type::Length(_)
            | Type::Limited { .. }
            | Type::Error => {
                return None;
            }
            Type::Counted { length, element } => (Self::Counted, vec![*length, *element]),
            Type::Named { def, arguments } => {
                (Self::Named(*def), arguments.iter().copied().collect())
            }
            Type::Reference { mutable, inner } => (Self::Reference(*mutable), vec![*inner]),
            Type::Pointer(inner) => (Self::Pointer, vec![*inner]),
            Type::Tuple(items) => (Self::Tuple, items.iter().copied().collect()),
            Type::Array { kind, element } => (Self::Array(*kind), vec![*element]),
            Type::Associated { base, associated } => (Self::Associated(*associated), vec![*base]),
            Type::Opaque {
                function,
                arguments,
                associated,
            } => {
                let names = associated.iter().map(|(def, _)| *def).collect();
                let types = arguments
                    .iter()
                    .copied()
                    .chain(associated.iter().map(|(_, it)| *it))
                    .collect();
                let shape = Self::Opaque(*function, arguments.len(), Arr::from_vec(names));
                (shape, types)
            }
            Type::Dyn {
                r#trait,
                associated,
            } => {
                let names = associated.iter().map(|(def, _)| *def).collect();
                let types = associated.iter().map(|(_, it)| *it).collect();
                (Self::Dyn(*r#trait, Arr::from_vec(names)), types)
            }
        })
    }

    /// The type of this shape that holds `parts`, which are as many as [`Shape::of`] gave.
    pub(crate) fn holding(&self, parts: Vec<TypeId>) -> Type {
        let only = || parts.first().copied().unwrap_or(TypeId::ERROR);
        match self {
            Self::Named(def) => Type::Named {
                def: *def,
                arguments: Arr::from_vec(parts),
            },
            Self::Reference(mutable) => Type::Reference {
                mutable: *mutable,
                inner: only(),
            },
            Self::Pointer => Type::Pointer(only()),
            Self::Tuple => Type::Tuple(Arr::from_vec(parts)),
            Self::Array(kind) => Type::Array {
                kind: *kind,
                element: only(),
            },
            Self::Counted => Type::Counted {
                length: only(),
                element: parts.get(1).copied().unwrap_or(TypeId::ERROR),
            },
            Self::Opaque(function, count, associated) => {
                let mut arguments = parts;
                let given = arguments.split_off((*count).min(arguments.len()));
                Type::Opaque {
                    function: *function,
                    arguments: Arr::from_vec(arguments),
                    associated: Arr::from_vec(associated.iter().copied().zip(given).collect()),
                }
            }
            Self::Dyn(r#trait, associated) => Type::Dyn {
                r#trait: *r#trait,
                associated: Arr::from_vec(associated.iter().copied().zip(parts).collect()),
            },
            Self::Associated(associated) => Type::Associated {
                base: only(),
                associated: *associated,
            },
        }
    }
}

/// What is known of a variable, for a message.
pub(crate) enum View<'a> {
    Known(TypeId),
    Integer,
    Float,
    Unknown,
    Holds(&'a Shape, &'a [Variable]),
}

#[derive(Debug, Clone)]
enum Slot {
    Unknown(Class),
    Known(TypeId),
    /// the value of a `const` parameter
    Length(u64),
    /// a type whose parts are variables
    Holds(Shape, Vec<Variable>),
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

    /// The type of `shape` that holds `parts`, some of which may not be decided.
    pub(crate) fn structure(&mut self, shape: Shape, parts: Vec<Variable>) -> Variable {
        self.push(Slot::Holds(shape, parts))
    }

    pub(crate) fn view(&self, variable: Variable) -> View<'_> {
        match &self.slots[self.root(variable).0] {
            Slot::Known(r#type) => View::Known(*r#type),
            Slot::Unknown(Class::Integer) => View::Integer,
            Slot::Unknown(Class::Float) => View::Float,
            Slot::Unknown(Class::Any) | Slot::Same(_) | Slot::Length(_) => View::Unknown,
            Slot::Holds(shape, parts) => View::Holds(shape, parts),
        }
    }

    /// The type of `variable`, when it is known as a whole.
    pub(crate) fn known_type(&self, variable: Variable) -> Option<TypeId> {
        match self.slots[self.root(variable).0] {
            Slot::Known(r#type) => Some(r#type),
            Slot::Unknown(_) | Slot::Holds(..) | Slot::Same(_) | Slot::Length(_) => None,
        }
    }

    /// The definition and type arguments of a named type, also while the arguments are not decided.
    pub(crate) fn named(
        &mut self,
        variable: Variable,
        table: &TypeTable,
    ) -> Option<(DefId, Vec<Variable>)> {
        match &self.slots[self.root(variable).0] {
            Slot::Holds(Shape::Named(def), parts) => Some((*def, parts.clone())),
            Slot::Known(r#type) => match table.get(*r#type) {
                Type::Named { def, arguments } => {
                    let def = *def;
                    let arguments: Vec<_> = arguments.iter().copied().collect();
                    Some((
                        def,
                        arguments.into_iter().map(|it| self.known(it)).collect(),
                    ))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// What a reference refers to, when `variable` is one, also while that is not decided.
    pub(crate) fn reference(
        &mut self,
        variable: Variable,
        table: &TypeTable,
    ) -> Option<(Mutable, Variable)> {
        match &self.slots[self.root(variable).0] {
            Slot::Holds(Shape::Reference(mutable), parts) => Some((*mutable, *parts.first()?)),
            Slot::Known(r#type) => match *table.get(*r#type) {
                Type::Reference { mutable, inner } => Some((mutable, self.known(inner))),
                _ => None,
            },
            _ => None,
        }
    }

    /// What `variable` points at, when it is a `*T`.
    pub(crate) fn pointee(&mut self, variable: Variable, table: &TypeTable) -> Option<Variable> {
        match &self.slots[self.root(variable).0] {
            Slot::Holds(Shape::Pointer, parts) => parts.first().copied(),
            Slot::Known(r#type) => match *table.get(*r#type) {
                Type::Pointer(inner) => Some(self.known(inner)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether nothing is known yet of what `variable` is.
    pub(crate) fn is_open(&self, variable: Variable) -> bool {
        matches!(self.slots[self.root(variable).0], Slot::Unknown(_))
    }

    /// Whether `variable` is a `&` or a `&mut`, when it is a reference.
    pub(crate) fn mutability(&self, variable: Variable, table: &TypeTable) -> Option<Mutable> {
        match &self.slots[self.root(variable).0] {
            Slot::Holds(Shape::Reference(mutable), _) => Some(*mutable),
            Slot::Known(r#type) => match table.get(*r#type) {
                Type::Reference { mutable, .. } => Some(*mutable),
                _ => None,
            },
            _ => None,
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
        match (self.slots[left.0].clone(), self.slots[right.0].clone()) {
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
            (Slot::Length(length), _) => self.bind_length(right, length, table),
            (_, Slot::Length(length)) => self.bind_length(left, length, table),
            (Slot::Unknown(class), Slot::Holds(..)) => self.bind_holder(left, class, right),
            (Slot::Holds(..), Slot::Unknown(class)) => self.bind_holder(right, class, left),
            (
                Slot::Holds(Shape::Counted, parts),
                Slot::Holds(Shape::Array(ArrayKind::Fixed(length)), others),
            ) => self.count(left, &parts, right, length, others.first().copied(), table),
            (
                Slot::Holds(Shape::Array(ArrayKind::Fixed(length)), others),
                Slot::Holds(Shape::Counted, parts),
            ) => self.count(right, &parts, left, length, others.first().copied(), table),
            (Slot::Holds(a, parts), Slot::Holds(b, others)) => {
                if a != b || parts.len() != others.len() {
                    return Err(Conflict::Mismatch);
                }
                for (part, other) in parts.into_iter().zip(others) {
                    self.unify(part, other, table)?;
                }
                self.slots[left.0] = Slot::Same(right);
                Ok(())
            }
            (Slot::Holds(shape, parts), Slot::Known(r#type)) => {
                self.take_apart(left, (shape, parts), right, r#type, table)
            }
            (Slot::Known(r#type), Slot::Holds(shape, parts)) => {
                self.take_apart(right, (shape, parts), left, r#type, table)
            }
            // a root is never `Same`
            (Slot::Same(_), _) | (_, Slot::Same(_)) => Ok(()),
        }
    }

    /// Gives the length of `variable` the value `length`.
    fn bind_length(
        &mut self,
        variable: Variable,
        length: u64,
        table: &TypeTable,
    ) -> Result<(), Conflict> {
        let root = self.root(variable);
        match &self.slots[root.0] {
            Slot::Unknown(Class::Any) => self.slots[root.0] = Slot::Length(length),
            Slot::Length(other) if *other == length => (),
            Slot::Known(r#type)
                if *r#type == TypeId::ERROR
                    || matches!(table.get(*r#type), Type::Length(other) if *other == length) => {}
            _ => return Err(Conflict::Mismatch),
        }
        Ok(())
    }

    /// Unifies `[N]T`, whose parts are `counted`, with the array of `length` that holds `element`.
    fn count(
        &mut self,
        holder: Variable,
        counted: &[Variable],
        array: Variable,
        length: u64,
        element: Option<Variable>,
        table: &TypeTable,
    ) -> Result<(), Conflict> {
        let (Some(&of), Some(&held), Some(element)) = (counted.first(), counted.get(1), element)
        else {
            return Err(Conflict::Mismatch);
        };
        self.bind_length(of, length, table)?;
        self.unify(held, element, table)?;
        self.slots[holder.0] = Slot::Same(array);
        Ok(())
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
            (Class::Integer, Type::Named { def, .. }) if self.integers.contains(def) => None,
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

    /// Makes `unknown` the type that holds others at `holder`.
    fn bind_holder(
        &mut self,
        unknown: Variable,
        class: Class,
        holder: Variable,
    ) -> Result<(), Conflict> {
        // a type that held itself would have no end
        if class != Class::Any || self.occurs(unknown, holder) {
            return Err(Conflict::Mismatch);
        }
        self.slots[unknown.0] = Slot::Same(holder);
        Ok(())
    }

    fn occurs(&self, unknown: Variable, within: Variable) -> bool {
        let within = self.root(within);
        match &self.slots[within.0] {
            Slot::Holds(_, parts) => parts.iter().any(|part| self.occurs(unknown, *part)),
            _ => within == unknown,
        }
    }

    /// Unifies the parts of `holder` with those of the known type at `known`.
    fn take_apart(
        &mut self,
        holder: Variable,
        (shape, parts): (Shape, Vec<Variable>),
        known: Variable,
        r#type: TypeId,
        table: &TypeTable,
    ) -> Result<(), Conflict> {
        if shape == Shape::Counted
            && let Type::Array {
                kind: ArrayKind::Fixed(length),
                element,
            } = *table.get(r#type)
        {
            let element = self.known(element);
            return self.count(holder, &parts, known, length, Some(element), table);
        }
        if r#type == TypeId::ERROR {
            // the parts go with the error too, so that nothing asks what was to decide them
            for part in parts {
                let error = self.known(TypeId::ERROR);
                self.unify(part, error, table)?;
            }
            return Ok(());
        }
        let Some((other, types)) = Shape::of(table.get(r#type)) else {
            return Err(Conflict::Mismatch);
        };
        if shape != other || parts.len() != types.len() {
            return Err(Conflict::Mismatch);
        }
        for (part, r#type) in parts.into_iter().zip(types) {
            let other = self.known(r#type);
            self.unify(part, other, table)?;
        }
        self.slots[holder.0] = Slot::Same(known);
        Ok(())
    }

    /// [`Inference::finish`] now rather than at the end of the body, for where the type must be known.
    pub(crate) fn decide(&mut self, variable: Variable, thir: &mut thir::Thir) -> TypeId {
        let root = self.root(variable);
        // the parts are decided too, so that nothing later says otherwise
        if let Slot::Holds(_, parts) = self.slots[root.0].clone() {
            for part in parts {
                self.decide(part, thir);
            }
        }
        let r#type = self.finish(root, thir);
        self.slots[root.0] = Slot::Known(r#type);
        r#type
    }

    /// The type of `variable` once the body is checked: a number nothing decided is `int` or `f64`.
    pub(crate) fn finish(&self, variable: Variable, thir: &mut thir::Thir) -> TypeId {
        match &self.slots[self.root(variable).0] {
            Slot::Known(r#type) => *r#type,
            Slot::Length(length) => thir.intern(Type::Length(*length)),
            Slot::Unknown(Class::Integer) => thir.intern(Type::Primitive(InternalType::Int)),
            Slot::Unknown(Class::Float) => thir.intern(Type::Primitive(InternalType::F64)),
            Slot::Unknown(Class::Any) | Slot::Same(_) => TypeId::ERROR,
            Slot::Holds(shape, parts) => {
                let parts: Vec<_> = parts.iter().map(|part| self.finish(*part, thir)).collect();
                if parts.contains(&TypeId::ERROR) {
                    TypeId::ERROR
                } else {
                    thir.intern(shape.holding(parts))
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn thir() -> thir::Thir {
        thir::Thir::new(ast::AstContext::new().add_crate(ast::Crate::new))
    }

    fn primitive(thir: &mut thir::Thir, primitive: InternalType) -> TypeId {
        thir.intern(Type::Primitive(primitive))
    }

    #[test]
    fn a_variable_inside_structure_is_decided_by_the_whole() {
        let mut thir = thir();
        let u8 = primitive(&mut thir, InternalType::U8);
        let bool = primitive(&mut thir, InternalType::Bool);
        let wanted = thir.intern(Type::Tuple(Arr::from_vec(vec![u8, bool])));

        let mut inference = Inference::default();
        let number = inference.unknown(Class::Integer);
        let other = inference.unknown(Class::Any);
        let pair = inference.structure(Shape::Tuple, vec![number, other]);
        let wanted_variable = inference.known(wanted);

        assert_eq!(inference.unify(pair, wanted_variable, thir.types()), Ok(()));
        assert_eq!(inference.finish(number, &mut thir), u8);
        assert_eq!(inference.finish(other, &mut thir), bool);
        assert_eq!(inference.finish(pair, &mut thir), wanted);
    }

    #[test]
    fn two_structures_unify_part_by_part() {
        let mut thir = thir();
        let u8 = primitive(&mut thir, InternalType::U8);
        let mut inference = Inference::default();
        let left = inference.unknown(Class::Integer);
        let right = inference.known(u8);
        let shared = Shape::Reference(Mutable::Immut);
        let first = inference.structure(shared.clone(), vec![left]);
        let second = inference.structure(shared, vec![right]);

        assert_eq!(inference.unify(first, second, thir.types()), Ok(()));
        assert_eq!(inference.finish(left, &mut thir), u8);
    }

    #[test]
    fn structures_of_different_shapes_do_not_unify() {
        let thir = thir();
        let mut inference = Inference::default();
        let inner = inference.unknown(Class::Any);
        let shared = inference.structure(Shape::Reference(Mutable::Immut), vec![inner]);
        let exclusive = inference.structure(Shape::Reference(Mutable::Mut), vec![inner]);
        let number = inference.unknown(Class::Integer);

        assert_eq!(
            inference.unify(shared, exclusive, thir.types()),
            Err(Conflict::Mismatch)
        );
        assert_eq!(
            inference.unify(number, shared, thir.types()),
            Err(Conflict::Mismatch)
        );
    }

    #[test]
    fn a_variable_cannot_hold_itself() {
        let thir = thir();
        let mut inference = Inference::default();
        let variable = inference.unknown(Class::Any);
        let inner = inference.structure(Shape::Pointer, vec![variable]);
        let outer = inference.structure(Shape::Pointer, vec![inner]);

        assert_eq!(
            inference.unify(variable, outer, thir.types()),
            Err(Conflict::Mismatch)
        );
    }
}
