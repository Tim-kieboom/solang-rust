//! One body. Lowering stops early in two cases, both carried by [`Stop`].

use std::collections::{HashMap, HashSet};

use ast::BinaryOperatorKind;
use collect::DefId;
use mir::{
    BlockId, Constant, ConstantKind, FunctionRef, Mir, Operand, Owner, Place, Rvalue, Statement,
    StatementKind, Terminator, TerminatorKind,
};
use thir::{
    ExpressionId, ExpressionKind, LocalId, OperatorResolution, Signature, Thir, Type, TypeId,
};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType, Literal};

use crate::{call::Passed, flow::LoopTarget};

/// Why lowering of an expression did not go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// the body cannot be lowered, which leaves it out
    Unsupported,
    /// the body has an error, whose fault is already reported
    Failed,
    /// control left: the block is terminated and what would follow is never run
    Diverged,
}

pub(crate) type Lowered<T> = Result<T, Stop>;

pub(crate) fn lower(
    thir: &Thir,
    mir: &mut Mir,
    signature: &Signature,
    source: &thir::Body,
) -> Result<Option<mir::Body>, Span> {
    if signature.return_type == TypeId::ERROR {
        return Ok(None);
    }
    let Some(value) = source.value() else {
        return Ok(None);
    };
    let mut body = mir::Body::new(signature.return_type, source.expression(value).span);
    body.set_result_written(source.result_written());
    let mut this = None;
    if let Some(taken) = &signature.this {
        let span = source.expression(value).span;
        this = Some(body.alloc_parameter(mir::Local {
            name: Some(Ident::new(&mut SharedStrFactory::default(), "this", span)),
            mutable: taken.mutable,
            r#type: taken.r#type,
            span,
        }));
    }
    let mut locals = HashMap::new();
    for local in source.parameters() {
        let Ok(declared) = declaration(source, *local) else {
            return Ok(None);
        };
        locals.insert(*local, body.alloc_parameter(declared));
    }
    let entry = body.alloc_block();

    let mut builder = Builder {
        thir,
        mir,
        source,
        body,
        locals,
        views: HashMap::new(),
        this,
        defaults: Vec::new(),
        block: entry,
        loops: Vec::new(),
        failed_at: None,
        scopes: Vec::new(),
        droppable: HashSet::new(),
        cleanups: HashMap::new(),
        resume: None,
    };
    let result = Place::local(builder.body.return_local());
    let span = source.expression(value).span;
    let parameters = builder.own_parameters(signature);
    builder.scopes.push(parameters);
    let lowered = builder.scoped(span, |builder| builder.write_into(result, value));
    if lowered.is_ok() {
        builder.leave_scopes(0, span);
    }
    match lowered {
        Ok(()) => builder.terminate(TerminatorKind::Return, source.expression(value).span),
        Err(Stop::Diverged) => {}
        Err(Stop::Failed) => return Ok(None),
        Err(Stop::Unsupported) => {
            let body = source.expression(value).span;
            return Err(builder.failed_at.unwrap_or(body));
        }
    }
    Ok(Some(builder.body))
}

fn declaration(source: &thir::Body, id: LocalId) -> Lowered<mir::Local> {
    let local = source.local(id);
    if local.r#type == TypeId::ERROR {
        return Err(Stop::Failed);
    }
    Ok(mir::Local {
        name: Some(local.name.clone()),
        mutable: local.mutable,
        r#type: local.r#type,
        span: local.name.span,
    })
}

pub(crate) struct Builder<'a> {
    pub(crate) thir: &'a Thir,
    pub(crate) mir: &'a mut Mir,
    pub(crate) source: &'a thir::Body,
    pub(crate) body: mir::Body,
    locals: HashMap<LocalId, mir::LocalId>,
    /// what the names of an arm are while its guard runs: the parts of the matched value themselves
    pub(crate) views: HashMap<LocalId, Place>,
    /// the parameter that `this` is, in a method
    pub(crate) this: Option<mir::LocalId>,
    /// the defaults that are being written out, by their function or struct and position
    pub(crate) defaults: Vec<(DefId, usize)>,
    /// the block that what comes next is added to
    pub(crate) block: BlockId,
    /// the loops around the expression, the innermost last
    pub(crate) loops: Vec<LoopTarget>,
    /// the innermost expression that could not be lowered
    failed_at: Option<Span>,
    /// the locals that live until the end of each scope around the expression, the innermost last; the
    /// parameters are in the outermost one
    pub(crate) scopes: Vec<Vec<mir::LocalId>>,
    /// those of them that are dropped where their scope ends
    droppable: HashSet<mir::LocalId>,
    /// where a panic goes that has these locals to drop, the last one first
    cleanups: HashMap<Vec<mir::LocalId>, BlockId>,
    /// the end of every cleanup
    resume: Option<BlockId>,
}

impl<'a> Builder<'a> {
    /// The parameters, `this` first, noting which of them the body drops.
    fn own_parameters(&mut self, signature: &Signature) -> Vec<mir::LocalId> {
        let parameters = self.body.parameters().to_vec();
        for &parameter in &parameters {
            let r#type = self.body.local(parameter).r#type;
            if self.source.is_dropped(r#type) {
                self.droppable.insert(parameter);
            }
        }
        debug_assert!(signature.this.is_none() || self.this == parameters.first().copied());
        parameters
    }

    /// Writes the value of another body, a default, to `destination`. It has its own locals, and sees
    /// none of the loops or names around it.
    pub(crate) fn inline(
        &mut self,
        source: &'a thir::Body,
        parameters: &[Operand],
        destination: Place,
        value: ExpressionId,
    ) -> Lowered<()> {
        let outer = std::mem::replace(&mut self.source, source);
        let locals = std::mem::take(&mut self.locals);
        let loops = std::mem::take(&mut self.loops);
        let this = self.this.take();
        let result = self
            .declare_values(parameters)
            .and_then(|()| self.write_into(destination, value));
        self.source = outer;
        self.locals = locals;
        self.loops = loops;
        self.this = this;
        result
    }

    /// A local for each parameter of the body being written, holding its value: the one the value is in
    /// already, unless the parameter is `mut` or there is none.
    fn declare_values(&mut self, values: &[Operand]) -> Lowered<()> {
        let source = self.source;
        for (local, value) in source.parameters().iter().zip(values) {
            let parameter = source.local(*local);
            match value {
                Operand::Copy(place) | Operand::Move(place)
                    if place.projections.is_empty() && !parameter.mutable.is_mut() =>
                {
                    self.locals.insert(*local, place.local);
                }
                _ => {
                    let declared = self.declare(*local)?;
                    let value = Rvalue::Use(value.clone());
                    self.assign(Place::local(declared), value, parameter.name.span);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn assign(&mut self, place: Place, value: Rvalue, span: Span) {
        self.push(StatementKind::Assign { place, value }, span);
    }

    /// Says where the place that the last statement writes is named.
    fn written_at(&mut self, span: Span) {
        if let Some(statement) = self.body.block_mut(self.block).statements.last_mut() {
            statement.written = span;
        }
    }

    fn push(&mut self, kind: StatementKind, span: Span) {
        let statement = Statement {
            kind,
            span,
            written: span,
        };
        self.body.block_mut(self.block).statements.push(statement);
    }

    /// Ends the block. A call or a check that panics drops what is alive here.
    pub(crate) fn terminate(&mut self, mut kind: TerminatorKind, span: Span) {
        if let TerminatorKind::Call { unwind, .. } | TerminatorKind::Assert { unwind, .. } =
            &mut kind
        {
            let alive = self.alive(self.scopes.len());
            *unwind = self.cleanup(&alive, span);
        }
        self.body.block_mut(self.block).terminator = Some(Terminator { kind, span });
    }

    /// Runs `lower` with a scope of its own. The locals made in it end with it, the last one first; after a
    /// jump out of it there is nothing left to end.
    pub(crate) fn scoped<T>(
        &mut self,
        span: Span,
        lower: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<T> {
        self.scopes.push(Vec::new());
        let result = lower(self);
        let locals = self.scopes.pop().unwrap_or_default();
        if result.is_ok() {
            self.end_storage(&locals, span);
        }
        result
    }

    /// Ends `locals`, the last one first: what they still hold is dropped.
    pub(crate) fn end_storage(&mut self, locals: &[mir::LocalId], span: Span) {
        self.end_storage_above(self.scopes.len(), locals, span);
    }

    /// [`Builder::end_storage`] of `locals`, which are above the first `depth` scopes.
    fn end_storage_above(&mut self, depth: usize, locals: &[mir::LocalId], span: Span) {
        for (position, &local) in locals.iter().enumerate().rev() {
            if self.droppable.contains(&local) {
                let r#type = self.body.local(local).r#type;
                // a panic in this drop leaves those that are still to come
                let mut alive = self.alive(depth);
                alive.extend(self.of_droppable(&locals[..position]));
                let unwind = self.cleanup(&alive, span);
                self.drop_value(Place::local(local), r#type, unwind, span);
            }
            if !self.body.parameters().contains(&local) {
                self.push(StatementKind::StorageDead(local), span);
            }
        }
    }

    /// The locals of the first `depth` scopes that are dropped, the first declared first.
    fn alive(&self, depth: usize) -> Vec<mir::LocalId> {
        self.scopes
            .iter()
            .take(depth)
            .flat_map(|locals| self.of_droppable(locals))
            .collect()
    }

    fn of_droppable<'b>(
        &'b self,
        locals: &'b [mir::LocalId],
    ) -> impl Iterator<Item = mir::LocalId> + 'b {
        locals
            .iter()
            .copied()
            .filter(|local| self.droppable.contains(local))
    }

    /// Where a panic goes while `alive` hold values. Which of them do at run time is for borrowck to say,
    /// as for every drop.
    fn cleanup(&mut self, alive: &[mir::LocalId], span: Span) -> mir::Unwind {
        if alive.is_empty() {
            return mir::Unwind::Continue;
        }
        if let Some(&block) = self.cleanups.get(alive) {
            return mir::Unwind::Cleanup(block);
        }
        let mut next = *self.resume.get_or_insert_with(|| {
            let block = self.body.alloc_block();
            self.body.block_mut(block).terminator = Some(Terminator {
                kind: TerminatorKind::Resume,
                span,
            });
            block
        });
        // the chains share their ends
        for length in 1..=alive.len() {
            let prefix = &alive[..length];
            if let Some(&block) = self.cleanups.get(prefix) {
                next = block;
                continue;
            }
            let block = self.body.alloc_block();
            let local = prefix[length - 1];
            let drop = TerminatorKind::Drop {
                place: Place::local(local),
                r#type: self.body.local(local).r#type,
                moved: Box::default(),
                target: next,
                // a panic in here is one during a panic, which ends the run
                unwind: mir::Unwind::Continue,
            };
            self.body.block_mut(block).terminator = Some(Terminator { kind: drop, span });
            self.cleanups.insert(prefix.to_vec(), block);
            next = block;
        }
        mir::Unwind::Cleanup(next)
    }

    pub(crate) fn drop_value(
        &mut self,
        place: Place,
        r#type: TypeId,
        unwind: mir::Unwind,
        span: Span,
    ) {
        let next = self.body.alloc_block();
        let drop = TerminatorKind::Drop {
            place,
            r#type,
            moved: Box::default(),
            target: next,
            unwind,
        };
        self.terminate(drop, span);
        self.block = next;
    }

    pub(crate) fn owner(&self, r#type: TypeId) -> Owner {
        match self.source.is_owning(r#type) {
            true => Owner::Drop,
            false => Owner::Plain,
        }
    }

    pub(crate) fn forget(&mut self, operand: Operand, span: Span) {
        self.push(StatementKind::Forget(operand), span);
    }

    /// Ends the locals of the scopes from `depth` on, for a jump out of them.
    pub(crate) fn leave_scopes(&mut self, depth: usize, span: Span) {
        let locals: Vec<_> = self.scopes.iter().skip(depth).flatten().copied().collect();
        self.end_storage_above(depth, &locals, span);
    }

    /// A new local, which lives to the end of the innermost scope.
    fn alloc_local(&mut self, local: mir::Local) -> mir::LocalId {
        let span = local.span;
        let dropped = self.source.is_dropped(local.r#type);
        let id = self.body.alloc_local(local);
        if dropped {
            self.droppable.insert(id);
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(id);
            self.push(StatementKind::StorageLive(id), span);
        }
        id
    }

    /// A local that the source has no name for.
    pub(crate) fn temporary(&mut self, r#type: TypeId, span: Span) -> mir::LocalId {
        self.alloc_local(mir::Local {
            name: None,
            mutable: ast::Mutable::Immut,
            r#type,
            span,
        })
    }

    pub(crate) fn unit(&mut self) -> Operand {
        let r#type = self.mir.intern(Type::Primitive(InternalType::None));
        self.unit_of(r#type)
    }

    /// `()`, of the type `none`.
    pub(crate) fn unit_of(&self, r#type: TypeId) -> Operand {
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
            return Err(Stop::Failed);
        }
        Ok(expression)
    }

    /// Keeps where `result` stopped, unless something inside said so already.
    fn note_failure<T>(&mut self, span: Span, result: Lowered<T>) -> Lowered<T> {
        if matches!(result, Err(Stop::Unsupported)) {
            self.failed_at.get_or_insert(span);
        }
        result
    }

    /// Writes the value of `id` to `place`.
    pub(crate) fn write_into(&mut self, place: Place, id: ExpressionId) -> Lowered<()> {
        let span = self.source.expression(id).span;
        let result = self.write_value(place, id);
        self.note_failure(span, result)
    }

    fn write_value(&mut self, place: Place, id: ExpressionId) -> Lowered<()> {
        let source = self.source;
        let expression = self.checked(id)?;
        let (span, r#type) = (expression.span, expression.r#type);
        match &source.expression(id).kind {
            ExpressionKind::Unary {
                operand,
                resolution: OperatorResolution::TraitMethod(method),
                ..
            } => self.operator_call(place, *method, &[*operand], Passed::ByValue, span)?,
            ExpressionKind::Binary {
                operator,
                left,
                right,
                resolution: OperatorResolution::TraitMethod(method),
            } => {
                let passed = Passed::of(*operator);
                self.operator_call(place, *method, &[*left, *right], passed, span)?
            }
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
                generics,
                receiver,
                arguments,
            } => {
                let function = FunctionRef {
                    function: *function,
                    generics: generics.iter().copied().collect(),
                    default: None,
                    callee: Default::default(),
                };
                self.call(function, *receiver, arguments, place, r#type, span)?
            }
            ExpressionKind::CallValue {
                kind,
                callee,
                arguments,
            } => self.call_value(*kind, *callee, arguments, place, r#type, span)?,
            ExpressionKind::Constant(constant) => self.read_constant(*constant, place, span),
            ExpressionKind::Struct {
                r#struct,
                fields,
                base,
            } => {
                let value = self.aggregate(*r#struct, fields, *base, r#type, span)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Reference { mutable, operand } => {
                let value = Rvalue::Reference {
                    mutable: *mutable,
                    place: self.place_of(*operand)?,
                };
                self.assign(place, value, span);
            }
            ExpressionKind::Forget(value) => {
                let value = self.operand(*value)?;
                self.forget(value, span);
                self.assign_unit(place, span);
            }
            ExpressionKind::Length(slice) => {
                let value = Rvalue::Length(self.operand(*slice)?);
                self.assign(place, value, span);
            }
            ExpressionKind::Unsize { operand, methods } => {
                let found = self.checked(*operand)?.r#type;
                let &Type::Reference { inner: from, .. } = self.thir.types().get(found) else {
                    return Err(Stop::Unsupported);
                };
                let value = Rvalue::Unsize {
                    operand: self.operand(*operand)?,
                    from,
                    r#type,
                    methods: methods.clone(),
                };
                self.assign(place, value, span);
            }
            ExpressionKind::SizeOf(of) => self.assign(place, Rvalue::SizeOf(*of), span),
            ExpressionKind::Anchored { value, anchor } => {
                let value = Rvalue::Anchored {
                    value: self.operand(*value)?,
                    anchor: self.operand(*anchor)?,
                };
                self.assign(place, value, span);
            }
            ExpressionKind::TryLimit { operand, low, high } => {
                self.try_limit(place, r#type, *operand, (*low, *high), span)?
            }
            ExpressionKind::TryCast { operand, below } => {
                self.try_cast(place, r#type, *operand, *below, span)?
            }
            ExpressionKind::Array(elements) => {
                let value = Rvalue::Array(Arr::from_vec(self.operands(elements)?));
                self.assign(place, value, span);
            }
            ExpressionKind::Tuple(parts) => {
                let value = Rvalue::Tuple(Arr::from_vec(self.operands(parts)?));
                self.assign(place, value, span);
            }
            ExpressionKind::Cast(operand) => {
                let found = self.checked(*operand)?.r#type;
                let value = match self.sliced_array(found, r#type) {
                    Some(array) => Rvalue::ArraySlice {
                        operand: self.operand(*operand)?,
                        array,
                    },
                    None => Rvalue::Cast {
                        operand: self.operand(*operand)?,
                        r#type,
                    },
                };
                self.assign(place, value, span);
            }
            ExpressionKind::Block {
                statements,
                tail: Some(tail),
            } => self.scoped(span, |builder| {
                builder.statements(statements)?;
                builder.write_into(place, *tail)
            })?,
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
            ExpressionKind::Variant {
                variant,
                name,
                fields,
            } => {
                let value = self.variant(*variant, name, fields)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Is {
                value,
                pattern,
                kind,
            } => self.is(place, *value, *pattern, *kind, span)?,
            ExpressionKind::Try {
                value,
                success,
                exits,
            } => self.r#try(place, r#type, *value, success, exits, span)?,
            ExpressionKind::Unit
            | ExpressionKind::Literal(_)
            | ExpressionKind::Variants(_)
            | ExpressionKind::Local(_)
            | ExpressionKind::This
            | ExpressionKind::Field { .. }
            | ExpressionKind::Dereference(_) => {
                let operand = self.operand(id)?;
                self.assign(place, Rvalue::Use(operand), span);
            }
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.r#if(Some(place), *condition, *then, *otherwise, span)?,
            ExpressionKind::Loop {
                id,
                body,
                otherwise,
            } => self.r#loop(Some(place), *id, *body, *otherwise, span)?,
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. }
            | ExpressionKind::Overrun { .. } => return Err(self.jump(id)),
            // what typeck does not type yet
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
            ExpressionKind::Variants(count) => ConstantKind::Variants(*count),
            ExpressionKind::Local(_)
            | ExpressionKind::This
            | ExpressionKind::Field { .. }
            | ExpressionKind::Dereference(_) => {
                let place = self.place_of(id)?;
                // what is read through a pointer is a bit copy (GRAMMAR 5.31)
                return Ok(match self.through_pointer(id) {
                    true => Operand::Copy(place),
                    false => self.read(place, r#type),
                });
            }
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. }
            | ExpressionKind::Overrun { .. } => return Err(self.jump(id)),
            _ => {
                if let Some(constant) = self.negated_literal(id) {
                    return Ok(Operand::Constant(constant));
                }
                let temporary =
                    Place::local(self.temporary(r#type, self.source.expression(id).span));
                self.write_into(temporary.clone(), id)?;
                return Ok(self.read(temporary, r#type));
            }
        };
        Ok(Operand::Constant(Constant { kind, r#type }))
    }

    /// Reading `place`, which holds a `r#type`: a move, unless the type is copied.
    pub(crate) fn read(&self, place: Place, r#type: TypeId) -> Operand {
        match self.source.is_moved(r#type) {
            true => Operand::Move(place),
            false => Operand::Copy(place),
        }
    }

    /// Whether the place of `id` is behind a `Ptr` or `PtrMut`.
    fn through_pointer(&self, id: ExpressionId) -> bool {
        match &self.source.expression(id).kind {
            ExpressionKind::Field { target, .. } => self.through_pointer(*target),
            ExpressionKind::Dereference(operand) => {
                let r#type = self.source.expression(*operand).r#type;
                !matches!(
                    self.thir.types().get(r#type),
                    Type::Reference { .. } | Type::Pointer(_)
                )
            }
            _ => false,
        }
    }

    /// The values of `ids`, evaluated left to right. One that is read from a place is copied first when
    /// what comes after it may write the place.
    pub(crate) fn operands(&mut self, ids: &[ExpressionId]) -> Lowered<Vec<Operand>> {
        let mut operands = Vec::with_capacity(ids.len());
        for (position, id) in ids.iter().enumerate() {
            operands.push(self.operand_before(*id, &ids[position + 1..])?);
        }
        Ok(operands)
    }

    /// The value of `id`, which what is evaluated after it, `later`, cannot change.
    pub(crate) fn operand_before(
        &mut self,
        id: ExpressionId,
        later: &[ExpressionId],
    ) -> Lowered<Operand> {
        let operand = self.operand(id)?;
        let source = self.source.expression(id);
        let reads_place = matches!(
            source.kind,
            ExpressionKind::Local(_)
                | ExpressionKind::This
                | ExpressionKind::Field { .. }
                | ExpressionKind::Dereference(_)
        );
        // what is behind a reference is read now, so that the reference is not in use while what comes
        // after reads what it borrows
        let behind = matches!(&operand, Operand::Copy(place) if place.projections.iter().any(|it| matches!(it, mir::Projection::Dereference | mir::Projection::Owned)))
            && later
                .iter()
                .any(|id| !matches!(self.source.expression(*id).kind, ExpressionKind::Literal(_)));
        if !reads_place || !(behind || later.iter().any(|id| self.may_write(*id))) {
            return Ok(operand);
        }
        let temporary = Place::local(self.temporary(source.r#type, source.span));
        self.assign(temporary.clone(), Rvalue::Use(operand), source.span);
        Ok(self.read(temporary, source.r#type))
    }

    /// `left = right`: the value first, then the place, then one write.
    fn assignment(&mut self, left: ExpressionId, right: ExpressionId, span: Span) -> Lowered<()> {
        let r#type = self.checked(left)?.r#type;
        let named = self.source.expression(left).span;
        // what a pointer points at may hold nothing yet, so writing there drops nothing
        if self.source.is_dropped(r#type) && !self.through_pointer(left) {
            // the value is found before the old one goes, which it may be made from
            let value = Place::local(self.temporary(r#type, self.source.expression(right).span));
            self.write_into(value.clone(), right)?;
            let place = self.place_of(left)?;
            let alive = self.alive(self.scopes.len());
            let unwind = self.cleanup(&alive, span);
            self.drop_value(place.clone(), r#type, unwind, span);
            let value = self.read(value, r#type);
            self.assign(place, Rvalue::Use(value), span);
            self.written_at(named);
            return Ok(());
        }
        // a value that one statement writes, into a place that takes none to find, needs no temporary
        if !self.may_write(left) && !self.writes_in_steps(right) {
            let place = self.place_of(left)?;
            self.write_into(place, right)?;
            self.written_at(named);
            return Ok(());
        }
        let value = self.operand_before(right, &[left])?;
        let place = self.place_of(left)?;
        self.assign(place, Rvalue::Use(value), span);
        self.written_at(named);
        Ok(())
    }

    /// Whether [`Builder::write_into`] writes the value of `id` from a call or from more than one block.
    fn writes_in_steps(&self, id: ExpressionId) -> bool {
        matches!(
            self.source.expression(id).kind,
            ExpressionKind::Call { .. }
                | ExpressionKind::Constant(_)
                | ExpressionKind::Variants(_)
                | ExpressionKind::If { .. }
                | ExpressionKind::Match { .. }
                | ExpressionKind::Loop { .. }
                | ExpressionKind::Is { .. }
                | ExpressionKind::Binary {
                    resolution: OperatorResolution::TraitMethod(_),
                    ..
                }
                | ExpressionKind::Unary {
                    resolution: OperatorResolution::TraitMethod(_),
                    ..
                }
                | ExpressionKind::Try { .. }
                | ExpressionKind::Block { .. }
                | ExpressionKind::Binary {
                    operator: BinaryOperatorKind::LogicalAnd | BinaryOperatorKind::LogicalOr,
                    ..
                }
        )
    }

    /// Whether evaluating `id` may change a local that was there before it.
    pub(crate) fn may_write(&self, id: ExpressionId) -> bool {
        match &self.source.expression(id).kind {
            ExpressionKind::Unit
            | ExpressionKind::Literal(_)
            | ExpressionKind::Local(_)
            | ExpressionKind::This
            | ExpressionKind::Constant(_)
            | ExpressionKind::Variants(_) => false,
            ExpressionKind::Unary { operand, .. } | ExpressionKind::Dereference(operand) => {
                self.may_write(*operand)
            }
            ExpressionKind::Field { target, .. } => self.may_write(*target),
            ExpressionKind::Reference { mutable, operand } => {
                mutable.is_mut() || self.may_write(*operand)
            }
            ExpressionKind::Binary { left, right, .. } => {
                self.may_write(*left) || self.may_write(*right)
            }
            // a call writes a local of its caller only through a reference it is given
            ExpressionKind::Call {
                receiver,
                arguments,
                ..
            } => receiver
                .iter()
                .copied()
                .chain(arguments.iter().map(|argument| argument.value))
                .any(|value| self.may_write(value) || self.may_hold_mutable_reference(value)),
            _ => true,
        }
    }

    fn may_hold_mutable_reference(&self, id: ExpressionId) -> bool {
        match self.thir.types().get(self.source.expression(id).r#type) {
            Type::Primitive(_) | Type::Limited { .. } => false,
            Type::Reference { mutable, .. } => mutable.is_mut(),
            _ => true,
        }
    }

    /// Evaluates `id` without keeping its value.
    pub(crate) fn effect(&mut self, id: ExpressionId) -> Lowered<()> {
        let span = self.source.expression(id).span;
        let result = self.run_effect(id);
        self.note_failure(span, result)
    }

    fn run_effect(&mut self, id: ExpressionId) -> Lowered<()> {
        let source = self.source;
        let span = self.checked(id)?.span;
        match &source.expression(id).kind {
            ExpressionKind::Assign { left, right } => self.assignment(*left, *right, span)?,
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
                resolution:
                    resolution @ (OperatorResolution::TraitMethod(_)
                    | OperatorResolution::AssignThrough(_)),
            } => self.operator_assign(*operator, *resolution, *left, *right, span)?,
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
                ..
            } => {
                let value = self.operand_before(*right, &[*left])?;
                let place = self.place_of(*left)?;
                let r#type = source.expression(*left).r#type;
                let current = Operand::Copy(place.clone());
                let value = self.checked_binary(*operator, current, value, r#type, span)?;
                self.assign(place, value, span);
            }
            ExpressionKind::Block { statements, tail } => self.scoped(span, |builder| {
                builder.statements(statements)?;
                if let Some(tail) = tail {
                    builder.effect(*tail)?;
                }
                Ok(())
            })?,
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.r#if(None, *condition, *then, *otherwise, span)?,
            ExpressionKind::Loop {
                id,
                body,
                otherwise,
            } => self.r#loop(None, *id, *body, *otherwise, span)?,
            ExpressionKind::Return(_)
            | ExpressionKind::Break { .. }
            | ExpressionKind::Continue { .. }
            | ExpressionKind::Overrun { .. } => return Err(self.jump(id)),
            ExpressionKind::Match { scrutinee, arms } => {
                self.r#match(None, *scrutinee, arms, span)?
            }
            // evaluated for its checks and calls
            _ => {
                let value = self.operand(id)?;
                let r#type = source.expression(id).r#type;
                let named = matches!(
                    source.expression(id).kind,
                    ExpressionKind::Local(_) | ExpressionKind::This | ExpressionKind::Field { .. }
                );
                // what is moved away from its place and kept nowhere is dropped at the end of the statement
                if named && matches!(value, Operand::Move(_)) && source.is_dropped(r#type) {
                    let temporary = Place::local(self.temporary(r#type, span));
                    self.assign(temporary, Rvalue::Use(value), span);
                }
            }
        }
        Ok(())
    }

    /// The MIR local of a name that is bound here.
    pub(crate) fn declare(&mut self, local: LocalId) -> Lowered<mir::LocalId> {
        let declared = declaration(self.source, local)?;
        let declared = self.alloc_local(declared);
        self.locals.insert(local, declared);
        Ok(declared)
    }

    pub(crate) fn local_place(&self, local: LocalId) -> Lowered<Place> {
        if let Some(view) = self.views.get(&local) {
            return Ok(view.clone());
        }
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
                    // the name lives as long as the block, what its value needs only as long as this
                    let declared = self.declare(*local)?;
                    let span = self.source.expression(*initializer).span;
                    self.scoped(span, |builder| {
                        builder.write_into(Place::local(declared), *initializer)
                    })?;
                }
                thir::Statement::Let {
                    local: None,
                    initializer: expression,
                }
                | thir::Statement::Expression(expression) => {
                    let span = self.source.expression(*expression).span;
                    self.scoped(span, |builder| builder.effect(*expression))?;
                }
            }
        }
        Ok(())
    }
}
