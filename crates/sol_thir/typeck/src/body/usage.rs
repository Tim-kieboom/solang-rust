//! How the body of a closure uses what it captures (GRAMMAR 5.25): read, changed or moved out.

use std::collections::HashMap;

use ast::{BinaryOperatorKind, Mutable};
use thir::{
    Body, ExpressionId, ExpressionKind, PatternId, PatternKind, Statement, Type, TypeTable,
};

/// What a closure does with a captured variable, the strongest of all its uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Usage {
    #[default]
    Read,
    Change,
    Move,
}

/// Where an expression is written.
#[derive(Debug, Clone, Copy)]
enum Position {
    /// its place is only looked at
    Read,
    /// its place is written to, or lent as a `&mut`
    Change,
    /// its value is taken
    Value,
}

/// A node that reads the captured variable at `index`: `*((*this).field)`.
#[derive(Debug, Clone, Copy)]
pub(super) struct CaptureRead {
    pub(super) read: ExpressionId,
    pub(super) field: ExpressionId,
    pub(super) closure: ExpressionId,
    pub(super) this: ExpressionId,
    pub(super) index: usize,
}

/// The reads of captured variables in `body`, and how each is used. `is_moved` says whether a value of a
/// type is moved, not copied.
pub(super) fn of<'a>(
    body: &'a Body,
    types: &'a TypeTable,
    is_moved: &'a mut dyn FnMut(thir::TypeId) -> bool,
) -> (Vec<CaptureRead>, HashMap<usize, Usage>) {
    let mut walk = Walk {
        body,
        types,
        is_moved,
        reads: Vec::new(),
        usage: HashMap::new(),
    };
    if let Some(value) = body.value() {
        walk.visit(value, Position::Value);
    }
    (walk.reads, walk.usage)
}

struct Walk<'a> {
    body: &'a Body,
    types: &'a TypeTable,
    is_moved: &'a mut dyn FnMut(thir::TypeId) -> bool,
    reads: Vec<CaptureRead>,
    usage: HashMap<usize, Usage>,
}

impl Walk<'_> {
    /// Only the captured variables are read through `this` in the body of a closure.
    fn capture_read(&self, id: ExpressionId) -> Option<CaptureRead> {
        let kind = |id| &self.body.expression(id).kind;
        let ExpressionKind::Dereference(field) = *kind(id) else {
            return None;
        };
        let ExpressionKind::Field { target, index, .. } = *kind(field) else {
            return None;
        };
        let ExpressionKind::Dereference(this) = *kind(target) else {
            return None;
        };
        matches!(kind(this), ExpressionKind::This).then_some(CaptureRead {
            read: id,
            field,
            closure: target,
            this,
            index,
        })
    }

    fn used(&mut self, read: CaptureRead, position: Position) {
        let r#type = self.body.expression(read.read).r#type;
        let usage = match position {
            Position::Read => Usage::Read,
            Position::Change => Usage::Change,
            Position::Value => match self.types.get(r#type) {
                // a `&mut` is lent again each time it is read
                Type::Reference { mutable, .. } if mutable.is_mut() => Usage::Change,
                _ if (self.is_moved)(r#type) => Usage::Move,
                _ => Usage::Read,
            },
        };
        let found = self.usage.entry(read.index).or_default();
        *found = (*found).max(usage);
        self.reads.push(read);
    }

    fn values(&mut self, ids: impl IntoIterator<Item = ExpressionId>) {
        for id in ids {
            self.visit(id, Position::Value);
        }
    }

    /// Whether a pattern takes a part of what it matches.
    fn takes(&mut self, id: PatternId) -> bool {
        match &self.body.pattern(id).kind {
            PatternKind::Binding { local, sub } => {
                let r#type = self.body.local(*local).r#type;
                let sub = *sub;
                (self.is_moved)(r#type) || sub.is_some_and(|sub| self.takes(sub))
            }
            PatternKind::Or(patterns) | PatternKind::Tuple(patterns) => {
                patterns.iter().any(|&it| self.takes(it))
            }
            PatternKind::Variant { fields, .. } => fields.iter().any(|&(_, it)| self.takes(it)),
            PatternKind::Deref(_)
            | PatternKind::Wild
            | PatternKind::Literal(_)
            | PatternKind::Range { .. }
            | PatternKind::Error => false,
        }
    }

    fn visit(&mut self, id: ExpressionId, position: Position) {
        if let Some(read) = self.capture_read(id) {
            return self.used(read, position);
        }
        let body = self.body;
        match &body.expression(id).kind {
            ExpressionKind::Unit
            | ExpressionKind::Discard
            | ExpressionKind::Literal(_)
            | ExpressionKind::Local(_)
            | ExpressionKind::This
            | ExpressionKind::Constant(_)
            | ExpressionKind::Variants(_)
            | ExpressionKind::SizeOf(_)
            | ExpressionKind::Overrun { .. }
            | ExpressionKind::Continue { .. }
            | ExpressionKind::Error => (),
            ExpressionKind::TryCast { operand, .. }
            | ExpressionKind::TryLimit { operand, .. }
            | ExpressionKind::Unary { operand, .. }
            | ExpressionKind::Cast(operand)
            | ExpressionKind::Unsize { operand, .. }
            | ExpressionKind::Forget(operand) => self.visit(*operand, Position::Value),
            ExpressionKind::Length(slice) => self.visit(*slice, Position::Read),
            ExpressionKind::Binary {
                operator,
                left,
                right,
                ..
            } => {
                use BinaryOperatorKind::*;
                let position = match operator {
                    Eq | NotEq | Lesser | Greater | LesserEQ | GreaterEq => Position::Read,
                    _ => Position::Value,
                };
                self.visit(*left, position);
                self.visit(*right, position);
            }
            ExpressionKind::Assign { left, right }
            | ExpressionKind::AssignOperator { left, right, .. } => {
                self.visit(*left, Position::Change);
                self.visit(*right, Position::Value);
            }
            ExpressionKind::Block { statements, tail } => {
                for statement in statements.iter() {
                    match *statement {
                        Statement::Let {
                            local: Some(_),
                            initializer,
                        } => self.visit(initializer, Position::Value),
                        Statement::Let {
                            local: None,
                            initializer,
                        } => self.visit(initializer, Position::Read),
                        Statement::Expression(expression) => {
                            self.visit(expression, Position::Value)
                        }
                    }
                }
                if let Some(tail) = tail {
                    self.visit(*tail, position);
                }
            }
            ExpressionKind::Call {
                receiver,
                arguments,
                ..
            } => {
                self.values(*receiver);
                self.values(arguments.iter().map(|argument| argument.value));
            }
            ExpressionKind::CallValue {
                callee,
                arguments,
                kind,
            } => {
                let called = match kind {
                    thir::CallKind::Fn => Position::Read,
                    thir::CallKind::FnMut => Position::Change,
                    thir::CallKind::FnOnce => Position::Value,
                };
                self.visit(*callee, called);
                self.values(arguments.iter().map(|argument| argument.value));
            }
            ExpressionKind::Array(parts) | ExpressionKind::Tuple(parts) => {
                self.values(parts.iter().copied())
            }
            ExpressionKind::Struct { fields, .. } | ExpressionKind::Variant { fields, .. } => {
                self.values(fields.iter().map(|field| field.value));
                if let ExpressionKind::Struct {
                    base: Some(thir::StructBase::Value(base)),
                    ..
                } = body.expression(id).kind
                {
                    self.visit(base, Position::Value);
                }
            }
            ExpressionKind::Field { target, .. } => {
                let position = match position {
                    // a copy of a field only reads what it is a part of; any other takes from it
                    Position::Value if !(self.is_moved)(body.expression(id).r#type) => {
                        Position::Read
                    }
                    other => other,
                };
                self.visit(*target, position);
            }
            ExpressionKind::Reference { mutable, operand } => {
                let position = match mutable {
                    Mutable::Mut => Position::Change,
                    Mutable::Immut => Position::Read,
                };
                self.visit(*operand, position);
            }
            ExpressionKind::Dereference(operand) => {
                let position = match self.types.get(body.expression(*operand).r#type) {
                    Type::Reference { mutable, .. } => match position {
                        Position::Change if mutable.is_mut() => Position::Change,
                        _ => Position::Read,
                    },
                    _ => position,
                };
                self.visit(*operand, position);
            }
            ExpressionKind::Anchored { value, anchor } => {
                self.visit(*value, Position::Value);
                self.visit(*anchor, Position::Read);
            }
            ExpressionKind::Return(value) | ExpressionKind::Break { value, .. } => {
                self.values(*value)
            }
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.visit(*condition, Position::Value);
                self.visit(*then, position);
                if let Some(otherwise) = otherwise {
                    self.visit(*otherwise, position);
                }
            }
            ExpressionKind::Loop {
                body, otherwise, ..
            } => {
                self.visit(*body, Position::Value);
                if let Some(otherwise) = otherwise {
                    self.visit(*otherwise, position);
                }
            }
            ExpressionKind::Match { scrutinee, arms } => {
                let taken = arms.iter().any(|arm| self.takes(arm.pattern));
                let scrutinized = match taken {
                    true => Position::Value,
                    false => Position::Read,
                };
                self.visit(*scrutinee, scrutinized);
                for arm in arms.iter() {
                    self.values(arm.guard);
                    self.visit(arm.body, position);
                }
            }
            ExpressionKind::Is { value, pattern, .. } => {
                let scrutinized = match self.takes(*pattern) {
                    true => Position::Value,
                    false => Position::Read,
                };
                self.visit(*value, scrutinized);
            }
            ExpressionKind::Try { value, .. } => self.visit(*value, Position::Value),
        }
    }
}
