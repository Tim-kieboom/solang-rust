//! Typed bodies in sol syntax. A local is written with its type and a number with its type as a suffix.

use ast::{IsKind, RangeKind, visualize::write_literal};
use collect::DefId;
use vocab::Literal;

use crate::{
    Argument, Arm, Body, ExpressionId, ExpressionKind, Local, LoopId, PatternId, PatternKind,
    Statement, StructBase, Type, TypeId,
};

use super::Printer;
use crate::Item;

impl Printer<'_> {
    pub(super) fn expression(&mut self, body: &Body, id: ExpressionId) {
        let expression = body.expression(id);
        match &expression.kind {
            ExpressionKind::Unit => self.write("()"),
            ExpressionKind::CallValue {
                callee, arguments, ..
            } => {
                self.target(body, *callee);
                self.write("(");
                self.arguments(body, arguments);
                self.write(")");
            }
            ExpressionKind::Discard => self.write("_"),
            ExpressionKind::Literal(literal) => self.literal(literal, expression.r#type),
            ExpressionKind::Local(local) => self.write(body.local(*local).name.as_str()),
            ExpressionKind::This => self.write("this"),
            ExpressionKind::Constant(def) => self.name(*def),
            ExpressionKind::Variants(_) => self.write("VARIANTS"),
            ExpressionKind::Unary {
                operator, operand, ..
            } => {
                self.write(operator.as_str());
                self.operand(body, *operand);
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
                ..
            } => {
                self.operand(body, *left);
                self.writer
                    .write_fmt(format_args!(" {} ", operator.as_str()));
                self.operand(body, *right);
            }
            ExpressionKind::Assign { left, right } => {
                self.expression(body, *left);
                self.write(" = ");
                self.expression(body, *right);
            }
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
                ..
            } => {
                self.expression(body, *left);
                self.writer
                    .write_fmt(format_args!(" {}= ", operator.as_str()));
                self.expression(body, *right);
            }
            ExpressionKind::Block { statements, tail } => self.block(body, statements, *tail),
            ExpressionKind::Call {
                function,
                generics,
                receiver,
                arguments,
            } => {
                match receiver {
                    Some(receiver) => {
                        self.target(body, *receiver);
                        self.write(".");
                    }
                    None => self.owner(*function),
                }
                self.name(*function);
                if !generics.is_empty() {
                    self.write("<");
                    for (index, argument) in generics.iter().enumerate() {
                        self.separator(index);
                        self.ty(*argument);
                    }
                    self.write(">");
                }
                self.write("(");
                self.arguments(body, arguments);
                self.write(")");
            }
            ExpressionKind::Array(elements) => {
                self.write("[");
                for (position, &element) in elements.iter().enumerate() {
                    if position > 0 {
                        self.write(", ");
                    }
                    self.expression(body, element);
                }
                self.write("]");
            }
            ExpressionKind::Tuple(parts) => {
                self.write("(");
                for (position, &part) in parts.iter().enumerate() {
                    self.separator(position);
                    self.expression(body, part);
                }
                self.write(if parts.len() == 1 { ",)" } else { ")" });
            }
            ExpressionKind::Struct {
                r#struct,
                fields,
                base,
            } => {
                self.name(*r#struct);
                self.write("(");
                self.arguments(body, fields);
                if let Some(base) = base {
                    self.separator(fields.len());
                    self.write("..");
                    if let StructBase::Value(value) = base {
                        self.expression(body, *value);
                    }
                }
                self.write(")");
            }
            ExpressionKind::Field { target, name, .. } => {
                self.target(body, *target);
                self.write(".");
                self.write(name.as_str());
            }
            ExpressionKind::TryLimit { operand, .. } => {
                if let Type::Named { arguments, .. } = self.types.get(expression.r#type)
                    && let [target] = **arguments
                {
                    self.ty(target);
                }
                self.write(".tryFrom(");
                self.expression(body, *operand);
                self.write(")");
            }
            ExpressionKind::TryCast { operand, .. } => {
                if let Type::Named { arguments, .. } = self.types.get(expression.r#type)
                    && let [target] = **arguments
                {
                    self.ty(target);
                }
                self.write(".tryFrom(");
                self.expression(body, *operand);
                self.write(")");
            }
            ExpressionKind::SizeOf(of) => {
                self.write("sizeOf<");
                self.ty(*of);
                self.write(">()");
            }
            ExpressionKind::Forget(value) => {
                self.write("forget(");
                self.expression(body, *value);
                self.write(")");
            }
            ExpressionKind::Anchored { value, anchor } => {
                self.write("anchored(");
                self.expression(body, *value);
                self.write(", ");
                self.expression(body, *anchor);
                self.write(")");
            }
            ExpressionKind::Length(slice) => {
                self.target(body, *slice);
                self.write(".len()");
            }
            ExpressionKind::Unsize { operand, .. } => {
                self.write("<");
                self.ty(expression.r#type);
                self.write(">.(");
                self.expression(body, *operand);
                self.write(")");
            }
            ExpressionKind::Cast(operand) => {
                // a type that starts with `&` is written in angle brackets (GRAMMAR 2.4)
                let bracketed = matches!(self.types.get(expression.r#type), Type::Reference { .. });
                if bracketed {
                    self.write("<");
                }
                self.ty(expression.r#type);
                if bracketed {
                    self.write(">");
                }
                self.write(".(");
                self.expression(body, *operand);
                self.write(")");
            }
            ExpressionKind::Reference { mutable, operand } => {
                self.write(if mutable.is_mut() { "&mut " } else { "&" });
                self.operand(body, *operand);
            }
            ExpressionKind::Dereference(operand) => {
                self.write("*");
                self.operand(body, *operand);
            }
            ExpressionKind::Return(value) => {
                self.write("return");
                if let Some(value) = value {
                    self.write(" ");
                    self.expression(body, *value);
                }
            }
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.write("if ");
                self.expression(body, *condition);
                self.write(" ");
                self.expression(body, *then);
                if let Some(otherwise) = otherwise {
                    self.write(" else ");
                    self.expression(body, *otherwise);
                }
            }
            ExpressionKind::Loop {
                id,
                body: inner,
                otherwise,
            } => {
                if body.r#loop(*id).label.is_some() {
                    self.label(body, *id);
                    self.write(": ");
                }
                self.write("for ");
                self.expression(body, *inner);
                if let Some(otherwise) = otherwise {
                    self.write(" else ");
                    self.expression(body, *otherwise);
                }
            }
            ExpressionKind::Overrun { target } => {
                self.write("overrun");
                self.jump_target(body, *target);
            }
            ExpressionKind::Break { target, value } => {
                self.write("break");
                self.jump_target(body, *target);
                if let Some(value) = value {
                    self.write(" ");
                    self.expression(body, *value);
                }
            }
            ExpressionKind::Continue { target } => {
                self.write("continue");
                self.jump_target(body, *target);
            }
            ExpressionKind::Match { scrutinee, arms } => {
                self.write("match ");
                self.expression(body, *scrutinee);
                self.arms(body, arms);
            }
            ExpressionKind::Variant { name, fields, .. } => {
                if let Type::Named { def, .. } = self.types.get(expression.r#type) {
                    self.name(*def);
                }
                self.write(".");
                self.write(name.as_str());
                if !fields.is_empty() {
                    self.write("(");
                    for (position, field) in fields.iter().enumerate() {
                        self.separator(position);
                        if !field
                            .name
                            .as_str()
                            .starts_with(|it: char| it.is_ascii_digit())
                        {
                            self.write(field.name.as_str());
                            self.write(": ");
                        }
                        self.expression(body, field.value);
                    }
                    self.write(")");
                }
            }
            ExpressionKind::Is {
                value,
                pattern,
                kind,
            } => {
                self.operand(body, *value);
                self.write(match kind {
                    IsKind::Is => " is ",
                    IsKind::IsNot => " is not ",
                });
                self.pattern(body, *pattern);
            }
            ExpressionKind::Try { value, .. } => {
                self.target(body, *value);
                self.write("?");
            }
            ExpressionKind::Error => self.write("<error>"),
        }
    }

    fn label(&mut self, body: &Body, id: LoopId) {
        if let Some(label) = &body.r#loop(id).label {
            self.write("'");
            self.write(label.as_str());
        }
    }

    /// ` 'name` after a `break` or `continue` of a loop with a label.
    fn jump_target(&mut self, body: &Body, id: LoopId) {
        if body.r#loop(id).label.is_some() {
            self.write(" ");
            self.label(body, id);
        }
    }

    fn arms(&mut self, body: &Body, arms: &[Arm]) {
        self.write(" {");
        self.writer.enter();
        for arm in arms {
            self.writer.newline();
            self.pattern(body, arm.pattern);
            if let Some(guard) = arm.guard {
                self.write(" if ");
                self.expression(body, guard);
            }
            self.write(" => ");
            self.expression(body, arm.body);
            self.write(",");
        }
        self.writer.leave();
        self.writer.newline();
        self.write("}");
    }

    fn pattern(&mut self, body: &Body, id: PatternId) {
        let pattern = body.pattern(id);
        match &pattern.kind {
            PatternKind::Wild => self.write("_"),
            PatternKind::Binding { local, sub } => {
                self.write(body.local(*local).name.as_str());
                if let Some(sub) = sub {
                    self.write(" @ ");
                    self.pattern(body, *sub);
                }
            }
            PatternKind::Literal(literal) => self.literal(literal, pattern.r#type),
            PatternKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    self.literal(start, pattern.r#type);
                }
                self.write(match kind {
                    RangeKind::Exclusive => "..",
                    RangeKind::Inclusive => "..=",
                });
                if let Some(end) = end {
                    self.literal(end, pattern.r#type);
                }
            }
            PatternKind::Or(patterns) => {
                for (index, pattern) in patterns.iter().enumerate() {
                    if index != 0 {
                        self.write(" | ");
                    }
                    self.pattern(body, *pattern);
                }
            }
            PatternKind::Tuple(parts) => {
                self.write("(");
                for (position, &part) in parts.iter().enumerate() {
                    self.separator(position);
                    self.pattern(body, part);
                }
                self.write(if parts.len() == 1 { ",)" } else { ")" });
            }
            PatternKind::Variant { name, fields, .. } => {
                self.write(".");
                self.write(name.as_str());
                if !fields.is_empty() {
                    self.write("(");
                    for (position, (index, field)) in fields.iter().enumerate() {
                        self.separator(position);
                        // which field, when it is not the one in this place
                        if *index != position {
                            self.writer.write_fmt(format_args!("{index}: "));
                        }
                        self.pattern(body, *field);
                    }
                    self.write(")");
                }
            }
            // nothing is written for it in sol
            PatternKind::Deref(inner) => self.pattern(body, *inner),
            PatternKind::Error => self.write("<error>"),
        }
    }

    /// `Point.` before an associated function.
    fn owner(&mut self, function: DefId) {
        if let Some(Item::Function(signature)) = self.items.get(&function)
            && let Some(receiver) = signature.receiver
        {
            self.ty(receiver);
            self.write(".");
        }
    }

    fn arguments(&mut self, body: &Body, arguments: &[Argument]) {
        for (position, argument) in arguments.iter().enumerate() {
            self.separator(position);
            self.write(argument.name.as_str());
            self.write(": ");
            self.expression(body, argument.value);
        }
    }

    /// What a `.` follows, in parentheses when it starts with an operator.
    fn target(&mut self, body: &Body, id: ExpressionId) {
        let prefixed = matches!(
            body.expression(id).kind,
            ExpressionKind::Unary { .. }
                | ExpressionKind::Binary { .. }
                | ExpressionKind::Reference { .. }
                | ExpressionKind::Dereference(_)
        );
        if prefixed {
            self.write("(");
        }
        self.expression(body, id);
        if prefixed {
            self.write(")");
        }
    }

    /// An operand, in parentheses when it is a binary expression itself.
    fn operand(&mut self, body: &Body, id: ExpressionId) {
        let nested = matches!(body.expression(id).kind, ExpressionKind::Binary { .. });
        if nested {
            self.write("(");
        }
        self.expression(body, id);
        if nested {
            self.write(")");
        }
    }

    fn block(&mut self, body: &Body, statements: &[Statement], tail: Option<ExpressionId>) {
        if statements.is_empty() && tail.is_none() {
            self.write("{}");
            return;
        }
        self.write("{");
        self.writer.enter();
        for statement in statements {
            self.writer.newline();
            self.statement(body, statement);
        }
        if let Some(tail) = tail {
            self.writer.newline();
            self.expression(body, tail);
        }
        self.writer.leave();
        self.writer.newline();
        self.write("}");
    }

    fn statement(&mut self, body: &Body, statement: &Statement) {
        match statement {
            Statement::Let { local, initializer } => {
                match local {
                    Some(local) => self.declared(body.local(*local)),
                    None => self.write("_"),
                }
                self.write(" := ");
                self.expression(body, *initializer);
            }
            Statement::Expression(expression) => self.expression(body, *expression),
        }
    }

    fn declared(&mut self, local: &Local) {
        if local.mutable.is_mut() {
            self.write("mut ");
        }
        self.write(local.name.as_str());
        self.write(" ");
        self.ty(local.r#type);
    }

    fn literal(&mut self, literal: &Literal, r#type: TypeId) {
        write_literal(&mut self.writer, literal);
        let unsuffixed = matches!(
            literal,
            Literal::Int(_) | Literal::Uint(_) | Literal::Float(_)
        );
        if unsuffixed && let Type::Primitive(_) = self.types.get(r#type) {
            self.ty(r#type);
        }
    }
}
