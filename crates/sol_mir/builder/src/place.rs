//! Places, struct literals and the default values that fill what a literal or a call leaves out.

use ast::ArrayKind;
use collect::DefId;
use mir::{FunctionRef, Operand, Owner, Place, Projection, Rvalue};
use thir::Closure;
use thir::{Argument, ExpressionId, ExpressionKind, Item, StructBase, Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use crate::{
    body::{Builder, Lowered, Stop},
    operator::negated,
};

impl Builder<'_> {
    /// The place `id` is in. A value that is in none is written to a temporary.
    pub(crate) fn place_of(&mut self, id: ExpressionId) -> Lowered<Place> {
        let source = self.source;
        let r#type = self.checked(id)?.r#type;
        match &source.expression(id).kind {
            ExpressionKind::Local(local) => self.local_place(*local),
            ExpressionKind::This => self.this.map(Place::local).ok_or(Stop::Unsupported),
            ExpressionKind::Field {
                target,
                index,
                name,
            } => {
                let owner = self.owner(source.expression(*target).r#type);
                let mut place = self.place_of(*target)?;
                place.projections.push(Projection::Field {
                    index: *index,
                    name: name.clone(),
                    owner,
                });
                Ok(place)
            }
            ExpressionKind::Dereference(operand) => {
                let pointer = source.expression(*operand).r#type;
                let mut place = self.place_of(*operand)?;
                place
                    .projections
                    .push(match self.thir.types().get(pointer) {
                        Type::Pointer(_) => Projection::Owned,
                        _ => Projection::Dereference,
                    });
                Ok(place)
            }
            _ => {
                let temporary = Place::local(self.temporary(r#type, source.expression(id).span));
                self.write_into(temporary.clone(), id)?;
                Ok(temporary)
            }
        }
    }

    /// The `[N]T`, where a reference to one, of the type `from`, becomes the slice `to`.
    pub(crate) fn sliced_array(&self, from: TypeId, to: TypeId) -> Option<TypeId> {
        let referred = |r#type: TypeId| match *self.thir.types().get(r#type) {
            Type::Reference { inner, .. } => Some(inner),
            _ => None,
        };
        let (array, slice) = (referred(from)?, referred(to)?);
        let fixed = matches!(
            self.thir.types().get(array),
            Type::Array {
                kind: ArrayKind::Fixed(_),
                ..
            } | Type::Counted { .. }
        );
        let unsized_slice = matches!(
            self.thir.types().get(slice),
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            }
        );
        (fixed && unsized_slice).then_some(array)
    }

    /// A struct literal: the listed fields in the order they are written, then `..value`.
    pub(crate) fn aggregate(
        &mut self,
        r#struct: DefId,
        fields: &[Argument],
        base: Option<StructBase>,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<Rvalue> {
        let declared = match self.thir.shape(r#struct) {
            Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) => {
                &structure.fields[..]
            }
            _ => return Err(Stop::Unsupported),
        };

        let mut values: Vec<_> = fields.iter().map(|field| field.value).collect();
        if let Some(StructBase::Value(base)) = base {
            values.push(base);
        }
        let mut operands = self.operands(&values)?.into_iter();
        let update = match base {
            Some(StructBase::Value(base)) => Some(base),
            _ => None,
        };
        let owner = match update {
            Some(base) => self.owner(self.checked(base)?.r#type),
            None => Owner::Plain,
        };

        let mut given: Vec<Option<Operand>> = vec![None; declared.len()];
        for (field, operand) in fields.iter().zip(operands.by_ref()) {
            *given.get_mut(field.index).ok_or(Stop::Unsupported)? = Some(operand);
        }
        let base = match operands.next() {
            Some(Operand::Copy(place) | Operand::Move(place)) => Some(place),
            Some(Operand::Constant(_)) => return Err(Stop::Unsupported),
            None => None,
        };

        let mut values = Vec::with_capacity(given.len());
        for (index, (operand, field)) in given.into_iter().zip(declared).enumerate() {
            values.push(match (operand, &base) {
                (Some(operand), _) => operand,
                (None, Some(base)) => {
                    let mut place = base.clone();
                    place.projections.push(Projection::Field {
                        index,
                        name: field.name.clone(),
                        owner,
                    });
                    match update.is_some_and(|base| self.source.is_moved_field(base, index)) {
                        true => Operand::Move(place),
                        false => Operand::Copy(place),
                    }
                }
                (None, None) if r#struct.krate() == self.thir.krate() => {
                    self.default_value(r#struct, index, &[])?
                }
                // the default is a body of the crate that declares the struct
                (None, None) => {
                    let generics = match self.thir.types().get(r#type) {
                        Type::Named { arguments, .. } => arguments.iter().copied().collect(),
                        _ => return Err(Stop::Unsupported),
                    };
                    let function = FunctionRef {
                        function: r#struct,
                        generics,
                        default: Some(index),
                        callee: Default::default(),
                    };
                    self.default_call(&function, index, field.r#type, &[], span)?
                }
            });
        }
        Ok(Rvalue::Aggregate {
            r#struct,
            fields: Arr::from_vec(values),
        })
    }

    /// The default value of a parameter or field, evaluated where it is left out: after the written values,
    /// those left out in declaration order. A parameter's default reads `earlier`, the values of the
    /// parameters before it.
    pub(crate) fn default_value(
        &mut self,
        def: DefId,
        position: usize,
        earlier: &[Operand],
    ) -> Lowered<Operand> {
        let thir = self.thir;
        let default = thir.default_value(def, position).ok_or(Stop::Unsupported)?;
        let value = default.value().ok_or(Stop::Unsupported)?;
        let expression = default.expression(value);
        if expression.r#type == TypeId::ERROR {
            return Err(Stop::Failed);
        }
        if let Some(constant) = self.constant(default, expression) {
            return Ok(constant);
        }
        // a default that needs itself would be written out without end
        if self.defaults.contains(&(def, position)) {
            return Err(Stop::Unsupported);
        }
        let temporary = Place::local(self.temporary(expression.r#type, expression.span));
        self.defaults.push((def, position));
        let result = self.inline(default, earlier, temporary.clone(), value);
        self.defaults.pop();
        result?;
        Ok(self.read(temporary, expression.r#type))
    }

    /// The value of `expression` of `source`, when it needs no code.
    fn constant(&self, source: &thir::Body, expression: &thir::Expression) -> Option<Operand> {
        match &expression.kind {
            ExpressionKind::Unit => Some(self.unit_of(expression.r#type)),
            ExpressionKind::Literal(literal) => {
                Some(self.literal(literal.clone(), expression.r#type))
            }
            ExpressionKind::Unary {
                operator, operand, ..
            } => negated(self.thir, source, *operator, *operand, expression.r#type)
                .map(Operand::Constant),
            _ => None,
        }
    }
}
