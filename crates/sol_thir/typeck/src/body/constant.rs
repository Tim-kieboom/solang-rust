//! The compile-time statements (GRAMMAR 5.13). Each asks for the value of an expression, which is typed as a
//! body of its own and worked out by the driver; the statement is then expanded with it: the branch or arm
//! that is taken, the copies of a loop, the value of a block.

use thir::{ConstKey, ConstValue, ExpressionKind, Reflected, Statement, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType, Literal, LiteralString, NumberValue, SuffixedNumber};

use super::{Asker, BodyChecker, Context, Typed};
use crate::{TypeFaultKind, enums::VariantName, infer::Variable};

/// The most rounds a `const for` is unrolled to.
const ROUNDS: u128 = 1024;

/// A local whose value is known when the body is compiled, without being a local of it.
#[derive(Debug, Clone)]
pub(crate) enum ConstLocal {
    /// a `const for` variable or a `const match` binding, in the copy that is being typed
    Value(ConstValue, TypeId),
    /// a `const` local: what is written as its value, with its written type
    Written(hir::ExpressionId, Option<hir::Type>),
}

pub(super) fn of_reflected(reflected: Reflected) -> ConstLocal {
    ConstLocal::Value(ConstValue::Reflected(reflected), TypeId::ERROR)
}

/// What is known of an expression that was asked for.
struct Answer {
    /// `None` until the driver has worked it out, or when it cannot
    value: Option<ConstValue>,
    r#type: TypeId,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The value of `expression`; `None` when it cannot be typed, which was said.
    fn query(&mut self, expression: hir::ExpressionId, expected: Option<TypeId>) -> Option<Answer> {
        let mut substitutions: Vec<_> = self
            .constants
            .iter()
            .filter_map(|(local, constant)| match constant {
                ConstLocal::Value(value, _) => Some((*local, value.clone())),
                ConstLocal::Written(..) => None,
            })
            .collect();
        substitutions.sort_by_key(|(local, _)| *local);
        let key = ConstKey {
            body: self.source.id(),
            expression,
            instance: self.checker.instance.clone(),
            substitutions: substitutions.into_iter().map(|(_, value)| value).collect(),
        };
        let context = Context {
            captures: Default::default(),
            def: self.def,
            receiver: self.receiver,
            this: None,
            parameters: Vec::new(),
            lifetimes: self.lifetimes.clone(),
            expected,
            safety: self.safety,
        };
        let r#type = self
            .checker
            .type_query(self.source, key.clone(), context, &self.constants)?;
        let value = self.checker.values.get(&key).cloned().flatten();
        Some(Answer { value, r#type })
    }

    /// The literal that is `value`.
    pub(super) fn constant_value(
        &mut self,
        value: &ConstValue,
        r#type: TypeId,
        span: Span,
    ) -> Typed {
        let suffix = match self.checker.thir.types().get(r#type) {
            Type::Primitive(primitive) => Some(*primitive),
            _ => None,
        };
        let number =
            |value| suffix.map(|suffix| Literal::Suffixed(SuffixedNumber { value, suffix }));
        let literal = match value {
            ConstValue::None => return self.typed(ExpressionKind::Unit, span, r#type),
            ConstValue::Bool(value) => Some(Literal::Bool(*value)),
            ConstValue::Char(value) => Some(Literal::Char(*value)),
            ConstValue::Int(value) => number(NumberValue::Int(*value)),
            ConstValue::Uint(value) => number(NumberValue::Uint(*value)),
            ConstValue::Float(bits) => number(NumberValue::Float(f64::from_bits(*bits))),
            ConstValue::Reflected(_) => return self.runtime_type_info(span),
            ConstValue::Str(text) => {
                let text = SharedStrFactory::default().get_shared_str(text);
                Some(Literal::String(LiteralString::new(text)))
            }
        };
        match literal {
            Some(literal) => self.typed(ExpressionKind::Literal(literal), span, r#type),
            None => self.not_yet("a compile-time value of this type", span),
        }
    }

    /// `const` and what stands after it: an `if`, a `match` or a block.
    pub(super) fn comptime(&mut self, inner: hir::ExpressionId, span: Span) -> Typed {
        let source = self.source;
        match &source.expression(inner).kind {
            hir::ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.const_if(*condition, *then, *otherwise, span),
            hir::ExpressionKind::Match { scrutinee, arms } => {
                self.const_match(*scrutinee, arms, span)
            }
            hir::ExpressionKind::Block(_) => match self.query(inner, None) {
                Some(Answer {
                    value: Some(value),
                    r#type,
                }) => self.constant_value(&value, r#type, span),
                _ => self.error_node(span),
            },
            _ => self.not_yet("this `const` statement", span),
        }
    }

    /// Only the branch that is taken is typed.
    fn const_if(
        &mut self,
        condition: hir::ExpressionId,
        then: hir::ExpressionId,
        otherwise: Option<hir::ExpressionId>,
        span: Span,
    ) -> Typed {
        let bool = self.primitive(InternalType::Bool);
        let Some(Answer {
            value: Some(ConstValue::Bool(taken)),
            ..
        }) = self.query(condition, Some(bool))
        else {
            return self.error_node(span);
        };
        if taken {
            let typed = self.expression(then);
            if otherwise.is_none() {
                self.drop_value(typed.1, span);
            }
            return typed;
        }
        let source = self.source;
        match otherwise.map(|otherwise| (otherwise, &source.expression(otherwise).kind)) {
            // `else if` goes on being compile-time
            Some((
                _,
                hir::ExpressionKind::If {
                    condition,
                    then,
                    otherwise,
                },
            )) => self.const_if(*condition, *then, *otherwise, span),
            Some((otherwise, _)) => self.expression(otherwise),
            None => {
                let none = self.primitive(InternalType::None);
                self.typed(ExpressionKind::Unit, span, none)
            }
        }
    }

    fn drop_value(&mut self, variable: Variable, span: Span) {
        let none = self.known_primitive(InternalType::None);
        self.coerce(variable, none, Asker::Nothing, span);
    }

    /// Only the first arm that the value matches is typed; every pattern is checked.
    fn const_match(
        &mut self,
        scrutinee: hir::ExpressionId,
        arms: &[hir::Arm],
        span: Span,
    ) -> Typed {
        if let Some(on @ Reflected::Type(of)) = self.reflected(scrutinee) {
            if let Some(said) = self.template(on, span) {
                return said;
            }
            return self.type_match(of, arms, span);
        }
        let Some(Answer { value, r#type }) = self.query(scrutinee, None) else {
            return self.error_node(span);
        };
        let variable = self.inference.known(r#type);
        let tested = self.tested(variable);
        for arm in arms {
            self.pattern(arm.pattern, &tested);
        }
        let Some(value) = value else {
            return self.error_node(span);
        };
        let source = self.source;
        let mut bound = Vec::new();
        for arm in arms {
            if arm.guard.is_some() {
                return self.not_yet("a guard in a `const match`", span);
            }
            bound.clear();
            match matches(source, arm.pattern, &value, &mut bound) {
                None => return self.not_yet("this pattern in a `const match`", span),
                Some(false) => continue,
                Some(true) => (),
            }
            let around = self.constants.clone();
            let statements: Vec<_> = bound
                .iter()
                .filter_map(|local| self.bind_constant(*local, &value, r#type, span))
                .collect();
            let (body, variable) = self.expression(arm.body);
            self.constants = around;
            let kind = ExpressionKind::Block {
                statements: Arr::from_vec(statements),
                tail: Some(body),
            };
            return self.node(kind, span, variable);
        }
        let r#type = self.type_name(r#type).into();
        self.fault(TypeFaultKind::NonExhaustiveMatch { r#type }, span);
        self.error_node(span)
    }

    /// `const match X.type`: the arms are the kinds of a `TypeInfo`, `.Struct(info)`, `.Enum(info)`,
    /// `.Distinct(info)` and `.Primitive(name)`.
    fn type_match(&mut self, of: TypeId, arms: &[hir::Arm], span: Span) -> Typed {
        let kind = match self.shape(of) {
            Shape::Struct => Some("Struct"),
            Shape::Enum => Some("Enum"),
            Shape::Other => match self.checker.thir.types().get(of) {
                Type::Primitive(_) => Some("Primitive"),
                Type::Named { def, .. } if self.checker.is_distinct(*def) => Some("Distinct"),
                _ => None,
            },
        };
        let source = self.source;
        for arm in arms {
            if arm.guard.is_some() {
                return self.not_yet("a guard in a `const match`", span);
            }
            let pattern = source.pattern(arm.pattern);
            let binding = match &pattern.kind {
                hir::PatternKind::Wild => None,
                hir::PatternKind::Path {
                    path,
                    inferred: true,
                    fields,
                } => {
                    let Some(name) = path.tail.last() else {
                        return self.not_yet("this pattern in a `const match`", span);
                    };
                    let written = name.name.as_str();
                    if !["Struct", "Enum", "Distinct", "Primitive"].contains(&written) {
                        let kind = TypeFaultKind::UnknownItem {
                            name: written.into(),
                            on: "TypeInfo".into(),
                        };
                        self.fault(kind, pattern.span);
                        return self.error_node(span);
                    }
                    if Some(written) != kind {
                        continue;
                    }
                    match fields.as_ref().map(|fields| &*fields.fields) {
                        None | Some([]) => None,
                        Some([field]) => match &source.pattern(field.pattern).kind {
                            hir::PatternKind::Wild => None,
                            hir::PatternKind::Binding {
                                local, sub: None, ..
                            } => Some(*local),
                            _ => return self.not_yet("this pattern in a `const match`", span),
                        },
                        _ => return self.not_yet("this pattern in a `const match`", span),
                    }
                }
                _ => return self.not_yet("this pattern in a `const match`", span),
            };
            let around = self.constants.clone();
            let mut statements = Vec::new();
            match binding {
                Some(local) if kind == Some("Primitive") => {
                    let name = self.type_name(of);
                    let (initializer, variable) = self.text(&name, span);
                    let declared = self.declare(local, variable);
                    statements.push(Statement::Let {
                        local: Some(declared),
                        initializer,
                    });
                }
                Some(local) => {
                    self.constants
                        .insert(local, of_reflected(Reflected::Type(of)));
                }
                None => (),
            }
            let (body, variable) = self.expression(arm.body);
            self.constants = around;
            let kind = ExpressionKind::Block {
                statements: Arr::from_vec(statements),
                tail: Some(body),
            };
            return self.node(kind, span, variable);
        }
        let r#type = "TypeInfo".into();
        self.fault(TypeFaultKind::NonExhaustiveMatch { r#type }, span);
        self.error_node(span)
    }

    fn field_type(&mut self, r#type: TypeId, position: usize) -> TypeId {
        let Type::Named { def, arguments } = self.checker.thir.types().get(r#type) else {
            return TypeId::ERROR;
        };
        let (def, arguments): (_, Vec<_>) = (*def, arguments.iter().copied().collect());
        let Some(field) = self
            .checker
            .structure_of(def)
            .and_then(|it| it.fields.get(position).map(|field| field.r#type))
        else {
            return TypeId::ERROR;
        };
        self.checker.substitute(field, &arguments)
    }

    /// `field.ty` where a type is written; `None` for any other type.
    pub(super) fn type_value(&mut self, written: &hir::Type) -> Option<TypeId> {
        let hir::TypeKind::Path(path) = &written.kind else {
            return None;
        };
        let hir::Resolution::Local(local) = path.resolution else {
            return None;
        };
        if let [member] = &*path.tail
            && member.name.as_str() == "ty"
            && let Some(ConstLocal::Value(ConstValue::Reflected(Reflected::Field(of, position)), _)) =
                self.constants.get(&local)
        {
            return Some(self.field_type(*of, *position));
        }
        let name = self.source.local(local).name.as_str().into();
        self.fault(TypeFaultKind::NotATypeValue { name }, written.span);
        Some(TypeId::ERROR)
    }

    /// `get(value, field)`, the field of `value` that `field` reflects; `None` for any other call.
    pub(super) fn reflected_get(
        &mut self,
        callee: hir::ExpressionId,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Option<Typed> {
        let hir::ExpressionKind::Path(path) = &self.source.expression(callee).kind else {
            return None;
        };
        let get = path.resolution == hir::Resolution::Language(hir::LanguageItem::Get);
        let [value, field] = arguments else {
            return None;
        };
        if !get || value.name.is_some() || field.name.is_some() {
            return None;
        }
        let at = self.source.expression(value.value).span;
        let (value, variable) = self.expression(value.value);
        let Some(on @ Reflected::Field(of, position)) = self.reflected(field.value) else {
            let written = self.source.expression(field.value).span;
            self.expression(field.value);
            return Some(self.not_a_field(written));
        };
        if let Some(said) = self.template(on, span) {
            return Some(said);
        }
        let reference = self.checker.thir.intern(Type::Reference {
            mutable: ast::Mutable::Immut,
            inner: of,
        });
        let expected = self.inference.known(reference);
        let value = self.coerce_value(value, variable, expected, Asker::Nothing, at);
        let (target, _) = self.dereferenced(value, expected);
        let name = self.members(of).get(position)?.clone();
        let name = SharedStrFactory::default().get_shared_str(&name);
        let kind = ExpressionKind::Field {
            target,
            index: position,
            name: Ident { str: name, span },
        };
        let r#type = self.field_type(of, position);
        Some(self.typed(kind, span, r#type))
    }

    fn not_a_field(&mut self, span: Span) -> Typed {
        let kind = TypeFaultKind::MismatchedTypes {
            expected: "FieldInfo".into(),
            found: "a value".into(),
        };
        self.fault(kind, span);
        self.error_node(span)
    }

    /// `This.(variant)`: the variant without a payload that reflection gives.
    pub(super) fn reflected_variant(&mut self, of: TypeId, position: usize, span: Span) -> Typed {
        let Type::Named { def, .. } = *self.checker.thir.types().get(of) else {
            return self.error_node(span);
        };
        let Some(name) = self.members(of).get(position).cloned() else {
            return self.error_node(span);
        };
        let named = VariantName {
            enumeration: def,
            name: SharedStrFactory::default().get_shared_str(&name),
        };
        self.variant(named, &[], span)
    }

    /// Declares `local` as a local of the body that holds `value`, which the compile-time expressions after
    /// it know.
    fn bind_constant(
        &mut self,
        local: hir::LocalId,
        value: &ConstValue,
        r#type: TypeId,
        span: Span,
    ) -> Option<Statement> {
        if matches!(value, ConstValue::Reflected(_)) {
            self.constants
                .insert(local, ConstLocal::Value(value.clone(), r#type));
            return None;
        }
        let (initializer, _) = self.constant_value(value, r#type, span);
        let variable = self.inference.known(r#type);
        let declared = self.declare(local, variable);
        self.constants
            .insert(local, ConstLocal::Value(value.clone(), r#type));
        Some(Statement::Let {
            local: Some(declared),
            initializer,
        })
    }

    /// One copy of the body for each value of the range.
    pub(super) fn const_for(
        &mut self,
        local: Option<hir::LocalId>,
        (start, end): (hir::ExpressionId, hir::ExpressionId),
        kind: ast::RangeKind,
        body: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let source = self.source;
        let literal = |id| matches!(source.expression(id).kind, hir::ExpressionKind::Literal(_));
        // a number that is written takes the type of the other bound
        let (first, second) = match literal(start) && !literal(end) {
            true => (end, start),
            false => (start, end),
        };
        let Some(one) = self.query(first, None) else {
            return self.error_node(span);
        };
        let Some(other) = self.query(second, Some(one.r#type)) else {
            return self.error_node(span);
        };
        let (from, to) = match first == start {
            true => (one.value, other.value),
            false => (other.value, one.value),
        };
        let (Some(from), Some(to)) = (from, to) else {
            return self.error_node(span);
        };
        let values = match (from, to) {
            (ConstValue::Int(from), ConstValue::Int(to)) => {
                numbers(from, to, kind, ConstValue::Int)
            }
            (ConstValue::Uint(from), ConstValue::Uint(to)) => {
                numbers(from, to, kind, ConstValue::Uint)
            }
            _ => return self.not_yet("a range that is not of integers", span),
        };
        let Some(values) = values else {
            return self.not_yet("a `const for` of more than 1024 rounds", span);
        };
        let values = values
            .into_iter()
            .map(|value| (value, one.r#type))
            .collect();
        self.unroll(local, values, body, span)
    }

    /// `const for` over the fields or the variants that reflection gives.
    pub(super) fn const_for_each(
        &mut self,
        local: Option<hir::LocalId>,
        list: hir::ExpressionId,
        body: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let count = |checker: &mut Self, r#type| checker.members(r#type).len();
        let listed = self.reflected(list);
        if let Some(on) = listed
            && let Some(said) = self.template(on, span)
        {
            return said;
        }
        let values: Vec<Reflected> = match listed {
            Some(Reflected::Fields(r#type)) => (0..count(self, r#type))
                .map(|index| Reflected::Field(r#type, index))
                .collect(),
            Some(Reflected::Variants(r#type)) => (0..count(self, r#type))
                .map(|index| Reflected::Variant(r#type, index))
                .collect(),
            Some(Reflected::Type(TypeId::ERROR)) => return self.error_node(span),
            _ => {
                self.expression(list);
                let what = "a `const for` over anything but a range, fields or variants";
                return self.not_yet(what, span);
            }
        };
        let values = values
            .into_iter()
            .map(|value| (ConstValue::Reflected(value), TypeId::ERROR))
            .collect();
        self.unroll(local, values, body, span)
    }

    /// One copy of `body` for each value, which `local` has in it.
    fn unroll(
        &mut self,
        local: Option<hir::LocalId>,
        values: Vec<(ConstValue, TypeId)>,
        body: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let reported = self.checker.faults.len();
        let around = self.unrolling.replace(self.loops.len());
        let (locals, constants) = (self.locals.clone(), self.constants.clone());
        let mut statements = Vec::new();
        for (value, r#type) in values {
            let copy: Vec<_> = local
                .and_then(|local| self.bind_constant(local, &value, r#type, span))
                .into_iter()
                .collect();
            let (body, variable) = self.expression(body);
            self.drop_value(variable, span);
            let block = ExpressionKind::Block {
                statements: Arr::from_vec(copy),
                tail: Some(body),
            };
            let none = self.primitive(InternalType::None);
            statements.push(Statement::Expression(self.typed(block, span, none).0));
            let copied = std::mem::replace(&mut self.locals, locals.clone());
            self.unrolled.extend(
                copied
                    .into_iter()
                    .filter(|(local, _)| !locals.contains_key(local))
                    .map(|(_, declared)| declared),
            );
            self.constants = constants.clone();
        }
        self.unrolling = around;
        self.said_once(reported);
        let kind = ExpressionKind::Block {
            statements: Arr::from_vec(statements),
            tail: None,
        };
        let none = self.primitive(InternalType::None);
        self.typed(kind, span, none)
    }

    /// Every copy of a loop has the mistakes of what is written, which is one mistake each.
    fn said_once(&mut self, from: usize) {
        let mut said: Vec<(Span, TypeFaultKind)> = Vec::new();
        for fault in self.checker.faults.split_off(from) {
            let mistake = (fault.span, fault.kind.clone());
            if !said.contains(&mistake) {
                said.push(mistake);
                self.checker.faults.push(fault);
            }
        }
    }

    pub(super) fn is_reflected(&self, local: hir::LocalId) -> bool {
        matches!(
            self.constants.get(&local),
            Some(ConstLocal::Value(ConstValue::Reflected(_), _))
        )
    }

    /// What `expression` gives when it is reflection; `None` when it is anything else. Says nothing, so
    /// that it can be asked of any expression.
    pub(super) fn reflected(&mut self, expression: hir::ExpressionId) -> Option<Reflected> {
        let source = self.source;
        match &source.expression(expression).kind {
            hir::ExpressionKind::TypeInfo(written) => {
                let r#type = self.lowered(written);
                Some(Reflected::Type(r#type))
            }
            hir::ExpressionKind::Path(path) if path.tail.is_empty() => {
                let hir::Resolution::Local(local) = path.resolution else {
                    return None;
                };
                match self.constants.get(&local) {
                    Some(ConstLocal::Value(ConstValue::Reflected(reflected), _)) => {
                        Some(*reflected)
                    }
                    _ => None,
                }
            }
            hir::ExpressionKind::Field { target, name } if name.as_str() == "ty" => {
                let Some(Reflected::Field(r#type, position)) = self.reflected(*target) else {
                    return None;
                };
                Some(Reflected::Type(self.field_type(r#type, position)))
            }
            hir::ExpressionKind::MethodCall {
                receiver,
                name,
                arguments,
                ..
            } if arguments.is_empty() => {
                let Some(Reflected::Type(r#type)) = self.reflected(*receiver) else {
                    return None;
                };
                let open = self.checker.mentions_parameter(r#type);
                match (name.as_str(), self.shape(r#type)) {
                    ("fields", _) if open => Some(Reflected::Fields(r#type)),
                    ("variants", _) if open => Some(Reflected::Variants(r#type)),
                    ("fields", Shape::Struct) => Some(Reflected::Fields(r#type)),
                    ("variants", Shape::Enum) => Some(Reflected::Variants(r#type)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(super) fn runtime_type_info(&mut self, span: Span) -> Typed {
        self.fault(TypeFaultKind::RuntimeTypeInfo, span);
        self.error_node(span)
    }

    fn shape(&mut self, r#type: TypeId) -> Shape {
        let Type::Named { def, .. } = *self.checker.thir.types().get(r#type) else {
            return Shape::Other;
        };
        if self.checker.structure_of(def).is_some() {
            Shape::Struct
        } else if self.checker.enum_of(def).is_some() {
            Shape::Enum
        } else {
            Shape::Other
        }
    }

    /// The names of the fields of a struct, or of the variants of an enum.
    fn members(&mut self, r#type: TypeId) -> Vec<String> {
        let Type::Named { def, .. } = *self.checker.thir.types().get(r#type) else {
            return Vec::new();
        };
        if let Some(r#struct) = self.checker.structure_of(def) {
            let names = r#struct
                .fields
                .iter()
                .map(|field| field.name.as_str().into());
            return names.collect();
        }
        self.checker.enum_of(def).map_or_else(Vec::new, |r#enum| {
            let names = r#enum
                .variants
                .iter()
                .map(|variant| variant.name.as_str().into());
            names.collect()
        })
    }

    /// Reflection reads a type that is known here; one with a parameter in it needs a check per instance.
    fn template(&mut self, reflected: Reflected, span: Span) -> Option<Typed> {
        let r#type = match reflected {
            Reflected::Type(r#type)
            | Reflected::Fields(r#type)
            | Reflected::Variants(r#type)
            | Reflected::Field(r#type, _)
            | Reflected::Variant(r#type, _) => r#type,
        };
        if r#type == TypeId::ERROR {
            return Some(self.error_node(span));
        }
        self.checker.mentions_parameter(r#type).then(|| {
            self.checker.per_instance = true;
            self.error_node(span)
        })
    }

    /// `info.name()`, and what else reflection has.
    pub(super) fn reflect_method(
        &mut self,
        on: Reflected,
        name: &Ident,
        arguments: &[hir::Argument],
        call: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        if let Some(said) = self.template(on, span) {
            return said;
        }
        if let (Reflected::Type(r#type), true) = (on, arguments.is_empty()) {
            match name.as_str() {
                "name" => {
                    let text = self.type_name(r#type);
                    return self.text(&text, span);
                }
                "isEnum" => {
                    let is_enum = matches!(self.shape(r#type), Shape::Enum);
                    return self.literal(&Literal::Bool(is_enum), span);
                }
                _ if self.reflected(call).is_some() => return self.runtime_type_info(span),
                _ => (),
            }
        }
        self.no_such_reflection(on, name)
    }

    /// `field.name` and `variant.name`.
    pub(super) fn reflect_field(&mut self, on: Reflected, name: &Ident, span: Span) -> Typed {
        if let Some(said) = self.template(on, span) {
            return said;
        }
        if let Reflected::Field(r#type, index) | Reflected::Variant(r#type, index) = on
            && name.as_str() == "name"
            && let Some(text) = self.members(r#type).get(index)
        {
            return self.text(&text.clone(), span);
        }
        if matches!(on, Reflected::Field(..)) && name.as_str() == "ty" {
            return self.runtime_type_info(span);
        }
        self.no_such_reflection(on, name)
    }

    fn text(&mut self, text: &str, span: Span) -> Typed {
        let str = SharedStrFactory::default().get_shared_str(text);
        self.literal(&Literal::String(LiteralString::new(str)), span)
    }

    fn no_such_reflection(&mut self, on: Reflected, name: &Ident) -> Typed {
        let on = match on {
            Reflected::Type(_) => "TypeInfo",
            Reflected::Fields(_) | Reflected::Variants(_) => "[..]",
            Reflected::Field(..) => "FieldInfo",
            Reflected::Variant(..) => "VariantInfo",
        };
        let kind = TypeFaultKind::UnknownItem {
            name: name.as_str().into(),
            on: on.into(),
        };
        self.fault(kind, name.span);
        self.error_node(name.span)
    }

    /// Whether the call `callee(..)` is one of `constPanic` that the compiler makes: every one in a body that
    /// only runs when the program does (GRAMMAR 5.13).
    pub(super) fn is_kept_panic(&self, callee: hir::ExpressionId) -> bool {
        let hir::ExpressionKind::Path(path) = &self.source.expression(callee).kind else {
            return false;
        };
        matches!(path.resolution, hir::Resolution::Definition(def)
            if path.tail.is_empty() && Some(def) == self.checker.language.const_panic)
    }

    pub(super) fn make_panic(&mut self, call: hir::ExpressionId) {
        if !self.querying && !self.checker.is_evaluated(self.def) {
            self.query(call, None);
        }
    }
}

/// What reflection can list of a type.
enum Shape {
    Struct,
    Enum,
    Other,
}

/// The values from `from` to `to`; `None` when there are too many.
fn numbers<T>(
    from: T,
    to: T,
    kind: ast::RangeKind,
    value: fn(T) -> ConstValue,
) -> Option<Vec<ConstValue>>
where
    T: Copy + PartialOrd + std::ops::Add<Output = T> + From<u8>,
{
    let mut values = Vec::new();
    let mut next = from;
    while next < to || (kind == ast::RangeKind::Inclusive && next == to) {
        if values.len() as u128 == ROUNDS {
            return None;
        }
        values.push(value(next));
        if next == to {
            break;
        }
        next = next + T::from(1);
    }
    Some(values)
}

/// Whether `value` matches the pattern, and which locals it binds; `None` for a pattern that cannot be tested
/// when compiling.
fn matches(
    source: &hir::Body,
    pattern: hir::PatternId,
    value: &ConstValue,
    bound: &mut Vec<hir::LocalId>,
) -> Option<bool> {
    match &source.pattern(pattern).kind {
        hir::PatternKind::Wild => Some(true),
        hir::PatternKind::Binding { local, sub, .. } => {
            bound.push(*local);
            match sub {
                Some(sub) => matches(source, *sub, value, bound),
                None => Some(true),
            }
        }
        // a literal of another type matches nothing: the pattern has its fault
        hir::PatternKind::Literal(literal) => {
            Some(order(value, literal).is_some_and(|order| order.is_eq()))
        }
        hir::PatternKind::Range { start, end, kind } => {
            let above = start
                .as_ref()
                .is_none_or(|start| order(value, start).is_some_and(|order| order.is_ge()));
            let below = end.as_ref().is_none_or(|end| {
                order(value, end).is_some_and(|order| match kind {
                    ast::RangeKind::Inclusive => order.is_le(),
                    ast::RangeKind::Exclusive => order.is_lt(),
                })
            });
            Some(above && below)
        }
        hir::PatternKind::Or(alternatives) => {
            for alternative in alternatives.iter() {
                if matches(source, *alternative, value, bound)? {
                    return Some(true);
                }
            }
            Some(false)
        }
        _ => None,
    }
}

/// How `value` compares with `literal`.
fn order(value: &ConstValue, literal: &Literal) -> Option<std::cmp::Ordering> {
    let number = match literal {
        Literal::Int(number) => Some(NumberValue::Int((*number).into())),
        Literal::Uint(number) => Some(NumberValue::Uint(*number)),
        Literal::Suffixed(suffixed) => Some(suffixed.value),
        _ => None,
    };
    let signed = |number| match number {
        NumberValue::Int(number) => Some(number),
        NumberValue::Uint(number) => i128::try_from(number).ok(),
        NumberValue::Float(_) => None,
    };
    match (value, literal) {
        (ConstValue::Bool(value), Literal::Bool(literal)) => Some(value.cmp(literal)),
        (ConstValue::Char(value), Literal::Char(literal)) => Some(value.cmp(literal)),
        (ConstValue::Str(value), Literal::String(literal)) => Some(value[..].cmp(&literal.str)),
        (ConstValue::Int(value), _) => Some(value.cmp(&signed(number?)?)),
        (ConstValue::Uint(value), _) => match number? {
            NumberValue::Uint(literal) => Some(value.cmp(&literal)),
            other => {
                let value = i128::try_from(*value).ok();
                let literal = signed(other)?;
                Some(value.map_or(std::cmp::Ordering::Greater, |value| value.cmp(&literal)))
            }
        },
        _ => None,
    }
}
