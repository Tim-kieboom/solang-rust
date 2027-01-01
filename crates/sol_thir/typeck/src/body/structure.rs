//! Struct literals and fields (GRAMMAR 2.6, 5.7, 5.36).

use collect::DefId;
use thir::{Argument, ExpressionKind, StructBase, Type, TypeId};
use utils::{collections::array::Arr, similar::closest, span::Span};
use vocab::Ident;

use super::{Asker, BodyChecker, Typed};
use crate::{TypeFaultKind, infer::Variable};

/// The fields of a literal as they are matched.
struct Literal<'a> {
    r#struct: DefId,
    declared: &'a hir::Struct,
    fields: thir::Struct,
    given: Vec<bool>,
    /// what stands for each type parameter of the struct
    parameters: Vec<Variable>,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn struct_literal(
        &mut self,
        r#struct: DefId,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let (Some(fields), Some(declared)) = (
            self.checker.structure_of(r#struct),
            self.checker.declared_struct(r#struct),
        ) else {
            if r#struct.krate() != self.checker.thir.krate() {
                self.unsupported("a struct of another crate like this one", span);
            }
            return self.unchecked_call(arguments, span);
        };
        let parameters = self.type_variables(fields.generics.len());
        self.type_arguments(written, &parameters, span);
        let own = self.own_type(r#struct, &fields.generics);
        let mut literal = Literal {
            r#struct,
            declared,
            given: vec![false; fields.fields.len()],
            fields,
            parameters,
        };
        let result = self.instantiate(own, &literal.parameters);

        let source = self.source;
        let mut base = None;
        // a value without a name, or with a wrong one, was meant for some field, which is then not reported
        // as missing too
        let mut unplaced = false;
        let mut matched = Vec::with_capacity(arguments.len());
        for (position, argument) in arguments.iter().enumerate() {
            if let Some(name) = &argument.name {
                let field = self.field_value(&mut literal, name, argument.value);
                unplaced |= field.is_none();
                matched.extend(field);
                continue;
            }
            // `..` and `..value` are read as ranges without a start
            let value = source.expression(argument.value);
            let hir::ExpressionKind::Range {
                start: None, end, ..
            } = value.kind
            else {
                self.expression(argument.value);
                let name = self.checker.name_of(literal.r#struct);
                self.fault(TypeFaultKind::StructPositionalArg { name }, value.span);
                unplaced = true;
                continue;
            };
            if position + 1 != arguments.len() {
                self.fault(TypeFaultKind::UpdateNotLast, value.span);
            }
            base = Some(match end {
                Some(end) => StructBase::Value(self.update_base(end, result)),
                None => StructBase::Defaults,
            });
        }
        if !unplaced {
            self.check_missing(&literal, base, span);
        }

        let kind = ExpressionKind::Struct {
            r#struct,
            fields: Arr::from_vec(matched),
            base,
        };
        self.node(kind, span, result)
    }

    /// `name: value`
    fn field_value(
        &mut self,
        literal: &mut Literal<'a>,
        name: &Ident,
        value: hir::ExpressionId,
    ) -> Option<Argument> {
        let written = name;
        let (value, variable) = self.expression(value);
        let span = self.body.expression(value).span;
        let index = literal
            .fields
            .fields
            .iter()
            .position(|field| field.name.as_str() == name.as_str());
        let Some(index) = index else {
            let name = name.as_str().into();
            let on = self.checker.name_of(literal.r#struct);
            self.fault(TypeFaultKind::UnknownItem { name, on }, written.span);
            return None;
        };
        if std::mem::replace(&mut literal.given[index], true) {
            let name = name.as_str().into();
            self.fault(TypeFaultKind::DuplicateArgument { name }, written.span);
            return None;
        }
        self.visible_field(literal.declared, literal.r#struct, index, written.span);
        let r#type = literal.fields.fields[index].r#type;
        let expected = self.instantiate(r#type, &literal.parameters);
        let asker = Asker::Field {
            name: name.as_str(),
            span: self.field_span(literal.r#struct, index),
        };
        let value = self.coerce_value(value, variable, expected, asker, span);
        Some(Argument {
            index,
            name: literal.fields.fields[index].name.clone(),
            value,
        })
    }

    /// The value of `..value`: the same struct, not a reference to it.
    fn update_base(&mut self, value: hir::ExpressionId, expected: Variable) -> thir::ExpressionId {
        let (value, variable) = self.expression(value);
        let span = self.body.expression(value).span;
        let reference = self
            .inference
            .reference(variable, self.checker.thir.types());
        if reference.is_some() {
            self.fault(TypeFaultKind::UpdateFromReference, span);
        } else {
            self.coerce(variable, expected, Asker::Nothing, span);
        }
        value
    }

    /// Every field has a value, from the literal or from what fills the rest.
    fn check_missing(&mut self, literal: &Literal<'a>, base: Option<StructBase>, span: Span) {
        let fields = literal.declared.fields.iter().zip(&literal.given);
        for (field, _) in fields.filter(|(_, given)| !**given) {
            let name = field.name.as_str().into();
            match base {
                Some(StructBase::Defaults) if field.default.is_some() => (),
                Some(StructBase::Value(_)) => {
                    let assigns =
                        self.checker
                            .assigns(self.def, literal.r#struct, field.write_visibility);
                    if !assigns {
                        self.fault(TypeFaultKind::PrivateFieldUpdate { name }, span);
                    }
                }
                Some(StructBase::Defaults) | None => {
                    let at = self.named(span);
                    self.fault(TypeFaultKind::MissingArgument { name }, at);
                }
            }
        }
    }

    fn visible_field(&mut self, declared: &hir::Struct, r#struct: DefId, index: usize, span: Span) {
        let field = &declared.fields[index];
        if !self.checker.sees(self.def, r#struct, field.visibility) {
            let name = field.name.as_str().into();
            self.fault(TypeFaultKind::PrivateItem { name }, span);
        }
    }

    /// The type of the struct in its own declaration: each of its parameters as its argument.
    pub(super) fn own_type(&mut self, def: DefId, generics: &[Ident]) -> TypeId {
        let arguments: Vec<_> = generics
            .iter()
            .zip(0..)
            .map(|(name, index)| {
                let name = name.str.clone();
                self.checker.thir.intern(Type::Parameter { index, name })
            })
            .collect();
        self.checker.thir.intern(Type::Named {
            def,
            arguments: Arr::from_vec(arguments),
        })
    }

    /// `target.name`
    pub(super) fn field(&mut self, target: hir::ExpressionId, name: &Ident, span: Span) -> Typed {
        let marked = name.span;
        let (target, variable) = self.expression(target);
        let (mut target, mut base) = self.auto_dereferenced(target, variable);
        // a field that the type has not may be one of what it dereferences to
        while base != TypeId::ERROR && !self.has_field(base, name.as_str()) {
            let Some((place, variable)) = self.user_deref(target, base, span) else {
                break;
            };
            (target, base) = self.auto_dereferenced(place, variable);
        }
        if base == TypeId::ERROR {
            return self.error_node(span);
        }
        if let Type::Tuple(parts) = self.checker.thir.types().get(base) {
            let parts = parts.clone();
            return self.tuple_field(target, base, &parts, name, span);
        }
        let def = match self.checker.thir.types().get(base) {
            Type::Named { def, .. } => Some(*def),
            _ => None,
        };
        let found = def.and_then(|def| {
            let fields = self.checker.structure_of(def)?;
            let index = fields
                .fields
                .iter()
                .position(|field| field.name.as_str() == name.as_str())?;
            Some((def, index, fields.fields[index].clone()))
        });
        let Some((def, index, field)) = found else {
            // a struct that cannot be typed, such as a view, has the fields it declares all the same
            let declared = def
                .and_then(|def| self.checker.declared_struct(def))
                .is_some_and(|it| {
                    it.fields
                        .iter()
                        .any(|field| field.name.as_str() == name.as_str())
                });
            if declared {
                return self.not_yet("a field of this struct", span);
            }
            let written = name.as_str();
            let name = written.into();
            let on = self.type_name(base).into();
            let fields = def.and_then(|def| self.checker.structure_of(def));
            let others = fields
                .iter()
                .flat_map(|it| it.fields.iter().map(|field| field.name.as_str()));
            let meant = closest(written, others).map(str::to_owned);
            self.fault(TypeFaultKind::UnknownItem { name, on }, marked);
            self.offer_name(meant.as_deref(), marked);
            return self.error_node(span);
        };
        if let Some(declared) = self.checker.declared_struct(def) {
            self.visible_field(declared, def, index, marked);
        }
        let kind = ExpressionKind::Field {
            target,
            index,
            name: field.name,
        };
        let arguments = match self.checker.thir.types().get(base) {
            Type::Named { arguments, .. } => arguments.iter().copied().collect(),
            _ => Vec::new(),
        };
        let parameters: Vec<_> = arguments
            .into_iter()
            .map(|argument| self.inference.known(argument))
            .collect();
        let r#type = self.instantiate(field.r#type, &parameters);
        self.node(kind, span, r#type)
    }

    /// The value behind every reference of `value`, and its type. A number not decided yet is an `int`
    /// or `f64` from here on (GRAMMAR 5.26).
    pub(super) fn dereferenced(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
    ) -> (thir::ExpressionId, TypeId) {
        let (value, variable) = self.peel(value, variable);
        let r#type = self.inference.decide(variable, &mut self.checker.thir);
        (value, r#type)
    }

    /// The value behind every reference and `*T` of `value`, and its type: what a field and a method are
    /// reached through (GRAMMAR 5.15).
    pub(super) fn auto_dereferenced(
        &mut self,
        mut value: thir::ExpressionId,
        mut variable: Variable,
    ) -> (thir::ExpressionId, TypeId) {
        loop {
            (value, variable) = self.peel(value, variable);
            let types = self.checker.thir.types();
            let Some(inner) = self.inference.pointee(variable, types) else {
                return self.dereferenced(value, variable);
            };
            let span = self.body.expression(value).span;
            value = self.node(ExpressionKind::Dereference(value), span, inner).0;
            self.owned.insert(value);
            variable = inner;
        }
    }

    /// The value behind every reference of `value`, whose type stays as open as it was.
    pub(super) fn peel(
        &mut self,
        mut value: thir::ExpressionId,
        mut variable: Variable,
    ) -> (thir::ExpressionId, Variable) {
        while let Some((_, inner)) = self
            .inference
            .reference(variable, self.checker.thir.types())
        {
            let span = self.body.expression(value).span;
            value = self.node(ExpressionKind::Dereference(value), span, inner).0;
            variable = inner;
        }
        (value, variable)
    }
}
