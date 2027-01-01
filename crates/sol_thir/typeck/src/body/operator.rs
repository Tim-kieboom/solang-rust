//! Operators of types that are not primitives, through the trait methods `std` binds them to.

use ast::{ArrayKind, BinaryOperatorKind, UnaryOperatorKind};
use collect::DefId;
use thir::{ExpressionId, ExpressionKind, OperatorResolution, Type, TypeId};
use utils::span::Span;
use vocab::InternalType;

use super::{Asker, BodyChecker, Typed};
use crate::{
    TypeFaultKind,
    infer::{Shape, Variable, View},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type of an operand whose operators are those of its impls: a type of the program or a type
    /// parameter.
    pub(super) fn overloaded(&mut self, operand: Variable) -> Option<TypeId> {
        // a tuple and a slice are known once their parts are
        if let View::Holds(Shape::Tuple | Shape::Array(ArrayKind::Unsized), _) =
            self.inference.view(operand)
        {
            return Some(self.inference.decide(operand, &mut self.checker.thir));
        }
        let r#type = self.inference.known_type(operand)?;
        match self.checker.thir.types().get(r#type) {
            Type::Parameter { .. } | Type::Tuple(_) => Some(r#type),
            // `==` of slices is an impl of `std`
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            } => Some(r#type),
            Type::Named { def, .. } if !self.checker.language.c_types.contains_key(def) => {
                Some(r#type)
            }
            _ => None,
        }
    }

    /// The method `token` calls on `this`, or `None` when the type does not implement its trait.
    fn implemented_operator(&mut self, token: &str, this: TypeId) -> Option<DefId> {
        let method = self.checker.operator_method(token)?;
        let r#trait = self.checker.definition(method)?.parent()?;
        self.checker.satisfies(this, r#trait).then_some(method)
    }

    /// The method of `token` and what it gives for operands of the type of `operand`.
    fn operator_call(
        &mut self,
        token: &'static str,
        operand: Variable,
        span: Span,
    ) -> Option<(DefId, Variable)> {
        if self.checker.operator_method(token).is_none() {
            self.fault(TypeFaultKind::MissingLangItem { item: token }, span);
            return None;
        }
        let this = self.overloaded(operand)?;
        let Some(method) = self.implemented_operator(token, this) else {
            self.unsupported("this operator on these types", span);
            return None;
        };
        let signature = self.signature(method, span)?;
        // `This`, and the parameters of a generic trait, which are the type of the other operand, the same one
        let parameters = vec![operand; signature.generics.len()];
        let result = self.instantiate(signature.return_type, &parameters);
        Some((method, result))
    }

    pub(super) fn overloaded_not(
        &mut self,
        operand: ExpressionId,
        variable: Variable,
        span: Span,
    ) -> Typed {
        let Some((method, result)) = self.operator_call("!", variable, span) else {
            return self.error_node(span);
        };
        let kind = ExpressionKind::Unary {
            operator: UnaryOperatorKind::Not,
            operand,
            resolution: OperatorResolution::TraitMethod(method),
        };
        self.node(kind, span, result)
    }

    pub(super) fn overloaded_binary(
        &mut self,
        operator: BinaryOperatorKind,
        (left, right): (ExpressionId, ExpressionId),
        operands: Variable,
        span: Span,
    ) -> Typed {
        let Some((method, result)) = self.operator_call(operator.as_str(), operands, span) else {
            return self.error_node(span);
        };
        let kind = ExpressionKind::Binary {
            operator,
            left,
            right,
            resolution: OperatorResolution::TraitMethod(method),
        };
        self.node(kind, span, result)
    }

    /// `a += b`: the impl of `+=`, and without one `a = a + b` (O54).
    pub(super) fn overloaded_assign(
        &mut self,
        operator: BinaryOperatorKind,
        (left, right): (ExpressionId, ExpressionId),
        operands: Variable,
        span: Span,
    ) -> Typed {
        let compound = compound(operator);
        let own = compound.and_then(|token| {
            let this = self.overloaded(operands)?;
            self.implemented_operator(token, this)
        });
        let resolution = match own {
            Some(method) => {
                // the signature is what the lowering of the call reads
                self.signature(method, span);
                OperatorResolution::TraitMethod(method)
            }
            None => {
                let Some((method, result)) = self.operator_call(operator.as_str(), operands, span)
                else {
                    return self.error_node(span);
                };
                self.coerce(result, operands, Asker::Nothing, span);
                OperatorResolution::AssignThrough(method)
            }
        };
        let none = self.primitive(InternalType::None);
        let kind = ExpressionKind::AssignOperator {
            operator,
            left,
            right,
            resolution,
        };
        self.typed(kind, span, none)
    }
}

/// The token of `operator=`.
fn compound(operator: BinaryOperatorKind) -> Option<&'static str> {
    use BinaryOperatorKind::*;
    let token = match operator {
        Add => "+=",
        Sub => "-=",
        Mul => "*=",
        Div => "/=",
        Rem => "%=",
        Pow => "**=",
        And => "&=",
        Or => "|=",
        Xor => "^=",
        ShiftLeft => "<<=",
        ShiftRight => ">>=",
        _ => return None,
    };
    Some(token)
}
