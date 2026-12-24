//! One body. Lowering stops early in two cases, both carried by [`Stop`].

use std::collections::HashMap;

use ast::BinaryOperatorKind;
use mir::{
    BlockId, Constant, ConstantKind, Mir, Operand, Place, Rvalue, Statement, Terminator,
    TerminatorKind, Unwind,
};
use thir::{ExpressionId, ExpressionKind, Item, LocalId, Signature, Thir, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::{InternalType, Literal};

use crate::flow::LoopTarget;

/// Why lowering of an expression did not go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// the body cannot be lowered, which leaves it out
    Unsupported,
    /// control left: the block is terminated and what would follow is never run
    Diverged,
}

pub(crate) type Lowered<T> = Result<T, Stop>;

pub(crate) fn lower(
    thir: &Thir,
    mir: &mut Mir,
    signature: &Signature,
    source: &thir::Body,
) -> Option<mir::Body> {
    // `this` comes with the methods (MIR step 5)
    if signature.this.is_some() || signature.return_type == TypeId::ERROR {
        return None;
    }
    let value = source.value()?;
    let mut body = mir::Body::new(signature.return_type);
    let mut locals = HashMap::new();
    for local in source.parameters() {
        let declared = declaration(source, *local).ok()?;
        locals.insert(*local, body.alloc_parameter(declared));
    }
    let entry = body.alloc_block();

    let mut builder = Builder {
        thir,
        mir,
        source,
        body,
        locals,
        block: entry,
        loops: Vec::new(),
    };
    let result = Place::local(builder.body.return_local());
    match builder.write_into(result, value) {
        Ok(()) => builder.terminate(TerminatorKind::Return, source.expression(value).span),
        Err(Stop::Diverged) => {}
        Err(Stop::Unsupported) => return None,
    }
    Some(builder.body)
}

fn declaration(source: &thir::Body, id: LocalId) -> Lowered<mir::Local> {
    let local = source.local(id);
    if local.r#type == TypeId::ERROR {
        return Err(Stop::Unsupported);
    }
    Ok(mir::Local {
        name: Some(local.name.clone()),
        mutable: local.mutable,
        r#type: local.r#type,
    })
}

pub(crate) struct Builder<'a> {
    pub(crate) thir: &'a Thir,
    pub(crate) mir: &'a mut Mir,
    pub(crate) source: &'a thir::Body,
    pub(crate) body: mir::Body,
    locals: HashMap<LocalId, mir::LocalId>,
    /// the block that what comes next is added to
    pub(crate) block: BlockId,
    /// the loops around the expression, the innermost last
    pub(crate) loops: Vec<LoopTarget>,
}

impl Builder<'_> {
    pub(crate) fn assign(&mut self, place: Place, value: Rvalue, span: Span) {
        let statement = Statement { place, value, span };
        self.body.block_mut(self.block).statements.push(statement);
    }

    pub(crate) fn terminate(&mut self, kind: TerminatorKind, span: Span) {
        self.body.block_mut(self.block).terminator = Some(Terminator { kind, span });
    }

    /// A local that the source has no name for.
    pub(crate) fn temporary(&mut self, r#type: TypeId) -> mir::LocalId {
        self.body.alloc_local(mir::Local {
            name: None,
            mutable: ast::Mutable::Immut,
            r#type,
        })
    }

    pub(crate) fn unit(&mut self) -> Operand {
        let r#type = self.mir.intern(Type::Primitive(InternalType::None));
        Operand::Constant(Constant {
            kind: ConstantKind::Unit,
            r#type,
        })
    }

    pub(crate) fn literal(&self, literal: Literal, r#type: TypeId) -> Operand {
        Operand::Constant(Constant {
            kind: ConstantKind::Literal(literal),
            r#type,
        })
    }

    /// The expression, when it and its type are fine.
    pub(crate) fn checked(&self, id: ExpressionId) -> Lowered<&thir::Expression> {
        let expression = self.source.expression(id);
        let failed =
            matches!(expression.kind, ExpressionKind::Error) || expression.r#type == TypeId::ERROR;
        if failed {
            return Err(Stop::Unsupported);
        }
        Ok(expression)
    }

    /// Writes the value of `id` to `place`.
    pub(crate) fn write_into(&mut self, place: Place, id: ExpressionId) -> Lowered<()> {
        let source = self.source;
        let expression = self.checked(id)?;
        let (span, r#type) = (expression.span, expression.r#type);
        match &source.expression(id).kind {
            ExpressionKind::Unary {
                operator, operand, ..
            } => {
                let value = self.unary(*operator, *operand, r#type, span)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Binary {
                operator:
                    operator @ (BinaryOperatorKind::LogicalAnd | BinaryOperatorKind::LogicalOr),
                left,
                right,
                ..
            } => self.short_circuit(*operator, place, *left, *right, span)?,
            ExpressionKind::Binary {
                operator,
                left,
                right,
                ..
            } => {
                let value = self.binary(*operator, *left, *right, span)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Call {
                function,
                receiver: None,
                arguments,
            } => self.call(*function, arguments, place, r#type, span)?,
            ExpressionKind::Block {
                statements,
                tail: Some(tail),
            } => {
                self.statements(statements)?;
                self.write_into(place, *tail)?;
            }
            ExpressionKind::Block { tail: None, .. }
            | ExpressionKind::Assign { .. }
            | ExpressionKind::AssignOperator { .. } => {
                self.effect(id)?;
                let unit = self.unit();
                self.assign(place, Rvalue::Use(unit), span);
            }
            ExpressionKind::Match { scrutinee, arms } => {
                self.r#match(Some(place), *scrutinee, arms, span)?
            }
            ExpressionKind::Unit | ExpressionKind::Literal(_) | ExpressionKind::Local(_) => {
                let operand = self.operand(id)?;
                self.assign(place, Rvalue::Use(operand), span);
            }
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.r#if(Some(place), *condition, *then, *otherwise, span)?,
            ExpressionKind::Loop { id, body } => self.r#loop(Some(place), *id, *body, span)?,
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. } => return Err(self.jump(id)),
            // structs are the next step
            _ => return Err(Stop::Unsupported),
        }
        Ok(())
    }

    /// The value of `id`, to be read.
    pub(crate) fn operand(&mut self, id: ExpressionId) -> Lowered<Operand> {
        let source = self.source;
        let expression = self.checked(id)?;
        let r#type = expression.r#type;
        let kind = match &source.expression(id).kind {
            ExpressionKind::Unit => ConstantKind::Unit,
            ExpressionKind::Literal(literal) => ConstantKind::Literal(literal.clone()),
            ExpressionKind::Local(local) => {
                return Ok(Operand::Copy(self.local_place(*local)?));
            }
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. } => return Err(self.jump(id)),
            _ => {
                if let Some(constant) = self.negated_literal(id) {
                    return Ok(Operand::Constant(constant));
                }
                let temporary = Place::local(self.temporary(r#type));
                self.write_into(temporary.clone(), id)?;
                return Ok(Operand::Copy(temporary));
            }
        };
        Ok(Operand::Constant(Constant { kind, r#type }))
    }

    /// The values of `ids`, evaluated left to right. One that is read from a local is copied first when
    /// what comes after it may write the local.
    pub(crate) fn operands(&mut self, ids: &[ExpressionId]) -> Lowered<Vec<Operand>> {
        let mut operands = Vec::with_capacity(ids.len());
        for (position, id) in ids.iter().enumerate() {
            let mut operand = self.operand(*id)?;
            let reads_local = matches!(self.source.expression(*id).kind, ExpressionKind::Local(_));
            if reads_local && ids[position + 1..].iter().any(|id| self.may_write(*id)) {
                let r#type = self.source.expression(*id).r#type;
                let temporary = Place::local(self.temporary(r#type));
                let span = self.source.expression(*id).span;
                self.assign(temporary.clone(), Rvalue::Use(operand), span);
                operand = Operand::Copy(temporary);
            }
            operands.push(operand);
        }
        Ok(operands)
    }

    /// Whether evaluating `id` may change a local that was there before it.
    pub(crate) fn may_write(&self, id: ExpressionId) -> bool {
        match &self.source.expression(id).kind {
            ExpressionKind::Unit | ExpressionKind::Literal(_) | ExpressionKind::Local(_) => false,
            ExpressionKind::Unary { operand, .. } => self.may_write(*operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.may_write(*left) || self.may_write(*right)
            }
            // a call writes a local of its caller only through a reference it is given
            ExpressionKind::Call {
                receiver: None,
                arguments,
                ..
            } => arguments
                .iter()
                .any(|argument| self.may_write(argument.value)),
            _ => true,
        }
    }

    /// Evaluates `id` without keeping its value.
    pub(crate) fn effect(&mut self, id: ExpressionId) -> Lowered<()> {
        let source = self.source;
        let span = self.checked(id)?.span;
        match &source.expression(id).kind {
            ExpressionKind::Assign { left, right } => {
                let place = self.place(*left)?;
                self.write_into(place, *right)?;
            }
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
                ..
            } => {
                let value = self.operand(*right)?;
                let place = self.place(*left)?;
                let r#type = source.expression(*left).r#type;
                let current = Operand::Copy(place.clone());
                let value = self.checked_binary(*operator, current, value, r#type, span)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Block { statements, tail } => {
                self.statements(statements)?;
                if let Some(tail) = tail {
                    self.effect(*tail)?;
                }
            }
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.r#if(None, *condition, *then, *otherwise, span)?,
            ExpressionKind::Loop { id, body } => self.r#loop(None, *id, *body, span)?,
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. } => return Err(self.jump(id)),
            ExpressionKind::Match { scrutinee, arms } => {
                self.r#match(None, *scrutinee, arms, span)?
            }
            // evaluated for its checks and calls
            _ => {
                self.operand(id)?;
            }
        }
        Ok(())
    }

    fn place(&mut self, id: ExpressionId) -> Lowered<Place> {
        match &self.checked(id)?.kind {
            ExpressionKind::Local(local) => self.local_place(*local),
            _ => Err(Stop::Unsupported),
        }
    }

    /// The MIR local of a name that is bound here.
    pub(crate) fn declare(&mut self, local: LocalId) -> Lowered<mir::LocalId> {
        let declared = declaration(self.source, local)?;
        let declared = self.body.alloc_local(declared);
        self.locals.insert(local, declared);
        Ok(declared)
    }

    fn local_place(&self, local: LocalId) -> Lowered<Place> {
        let declared = self.locals.get(&local).ok_or(Stop::Unsupported)?;
        Ok(Place::local(*declared))
    }

    fn statements(&mut self, statements: &[thir::Statement]) -> Lowered<()> {
        for statement in statements {
            match statement {
                thir::Statement::Let {
                    local: Some(local),
                    initializer,
                } => {
                    let declared = self.declare(*local)?;
                    self.write_into(Place::local(declared), *initializer)?;
                }
                thir::Statement::Let {
                    local: None,
                    initializer,
                } => self.effect(*initializer)?,
                thir::Statement::Expression(expression) => self.effect(*expression)?,
            }
        }
        Ok(())
    }

    fn call(
        &mut self,
        function: collect::DefId,
        arguments: &[thir::Argument],
        destination: Place,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<()> {
        // the parameters of another crate's function and defaults come later (MIR step 5)
        let Some(Item::Function(signature)) = self.thir.item(function) else {
            return Err(Stop::Unsupported);
        };
        let never = matches!(
            self.thir.types().get(r#type),
            Type::Primitive(InternalType::Never)
        );
        if arguments.len() != signature.parameters.len() {
            return Err(Stop::Unsupported);
        }

        let values: Vec<_> = arguments.iter().map(|argument| argument.value).collect();
        let mut operands: Vec<_> = arguments
            .iter()
            .map(|argument| argument.index)
            .zip(self.operands(&values)?)
            .collect();
        operands.sort_by_key(|(index, _)| *index);

        // a function that never returns has no block to go on in
        let next = (!never).then(|| self.body.alloc_block());
        self.terminate(
            TerminatorKind::Call {
                function,
                arguments: Arr::from_vec(
                    operands.into_iter().map(|(_, operand)| operand).collect(),
                ),
                destination,
                target: next,
                unwind: Unwind::Continue,
            },
            span,
        );
        self.block = next.ok_or(Stop::Diverged)?;
        Ok(())
    }
}
