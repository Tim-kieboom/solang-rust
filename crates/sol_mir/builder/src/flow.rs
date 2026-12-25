//! Control flow: `if`, the loop, the jumps and the short circuit of `&&` and `||`. A block that several ways
//! lead to is only made once one of them gets there.

use ast::BinaryOperatorKind;
use mir::{BlockId, Operand, Place, Rvalue, SwitchCase, TerminatorKind};
use thir::{ExpressionId, ExpressionKind, LoopId, Type};
use utils::{collections::array::Arr, span::Span};
use vocab::{InternalType, Literal};

use crate::body::{Builder, Lowered, Stop};

/// Where the jumps of a loop go.
pub(crate) struct LoopTarget {
    id: LoopId,
    header: BlockId,
    /// the block after the loop, once a `break` leads there
    exit: Option<BlockId>,
    /// where the `otherwise` of a limited loop starts, once something goes there
    overrun: Option<BlockId>,
    /// where the value of a `break` goes; `None` when the value of the loop is not used
    destination: Option<Place>,
    /// the scopes around the loop: those after them end when it is left or goes round
    depth: usize,
}

impl Builder<'_> {
    pub(crate) fn r#if(
        &mut self,
        destination: Option<Place>,
        condition: ExpressionId,
        then: ExpressionId,
        otherwise: Option<ExpressionId>,
        span: Span,
    ) -> Lowered<()> {
        let condition = self.operand(condition)?;
        let then_block = self.body.alloc_block();
        let otherwise_block = self.body.alloc_block();
        // nothing to do and no value to write when false: that way goes straight on
        let needs_otherwise = otherwise.is_some() || destination.is_some();
        let mut join = (!needs_otherwise).then_some(otherwise_block);
        self.branch_on(condition, then_block, otherwise_block, span);

        self.block = then_block;
        let result = self.lower(destination.clone(), then);
        self.join(&mut join, result, span)?;

        if needs_otherwise {
            self.block = otherwise_block;
            let result = match (otherwise, destination) {
                (Some(otherwise), destination) => self.lower(destination, otherwise),
                (None, Some(destination)) => {
                    self.assign_unit(destination, span);
                    Ok(())
                }
                (None, None) => Ok(()),
            };
            self.join(&mut join, result, span)?;
        }
        self.go_on_in(join)
    }

    /// `left && right` and `left || right`: `right` is only evaluated when `left` does not decide.
    pub(crate) fn short_circuit(
        &mut self,
        operator: BinaryOperatorKind,
        destination: Place,
        left: ExpressionId,
        right: ExpressionId,
        span: Span,
    ) -> Lowered<()> {
        let left = self.operand(left)?;
        let rest = self.body.alloc_block();
        let decided = self.body.alloc_block();
        // the value of the whole when `left` decides it
        let value = operator == BinaryOperatorKind::LogicalOr;
        if value {
            self.branch_on(left, decided, rest, span);
        } else {
            self.branch_on(left, rest, decided, span);
        }
        let mut join = None;

        self.block = rest;
        let result = self.write_into(destination.clone(), right);
        self.join(&mut join, result, span)?;

        self.block = decided;
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));
        let value = self.literal(Literal::Bool(value), bool);
        self.assign(destination, Rvalue::Use(value), span);
        self.join(&mut join, Ok(()), span)?;
        self.go_on_in(join)
    }

    pub(crate) fn r#loop(
        &mut self,
        destination: Option<Place>,
        id: LoopId,
        body: ExpressionId,
        otherwise: Option<ExpressionId>,
        span: Span,
    ) -> Lowered<()> {
        let header = self.body.alloc_block();
        self.terminate(TerminatorKind::Goto(header), span);
        self.block = header;
        self.loops.push(LoopTarget {
            id,
            header,
            exit: None,
            overrun: None,
            destination: destination.clone(),
            depth: self.scopes.len(),
        });
        let result = self.effect(body);
        let target = self.loops.pop().ok_or(Stop::Unsupported)?;
        match result {
            Ok(()) => self.terminate(TerminatorKind::Goto(header), span),
            Err(Stop::Diverged) => {}
            Err(stop) => return Err(stop),
        }
        let mut exit = target.exit;
        if let (Some(otherwise), Some(overrun)) = (otherwise, target.overrun) {
            self.block = overrun;
            // as after the loop, what it gives goes where the loop's value does
            match self.lower(destination, otherwise) {
                Ok(()) => {
                    let after = *exit.get_or_insert_with(|| self.body.alloc_block());
                    self.terminate(TerminatorKind::Goto(after), span);
                }
                Err(Stop::Diverged) => {}
                Err(stop) => return Err(stop),
            }
        }
        self.go_on_in(exit)
    }

    /// Lowers a `return`, `break`, `continue` or overrun. None of them gives a value, so this is why lowering stops.
    pub(crate) fn jump(&mut self, id: ExpressionId) -> Stop {
        match self.leave(id) {
            Ok(()) => Stop::Diverged,
            Err(stop) => stop,
        }
    }

    fn leave(&mut self, id: ExpressionId) -> Lowered<()> {
        let source = self.source;
        let span = self.checked(id)?.span;
        match source.expression(id).kind {
            // a `return` in a default would leave the function that omits it
            ExpressionKind::Return(_) if !self.defaults.is_empty() => {
                return Err(Stop::Unsupported);
            }
            ExpressionKind::Return(value) => {
                let result = Place::local(self.body.return_local());
                match value {
                    Some(value) => self.write_into(result, value)?,
                    None => self.assign_unit(result, span),
                }
                self.leave_scopes(0, span);
                self.terminate(TerminatorKind::Return, span);
            }
            ExpressionKind::Break { target, value } => {
                let destination = self.loop_target(target)?.destination.clone();
                match (value, destination) {
                    (Some(value), destination) => self.lower(destination, value)?,
                    (None, Some(destination)) => self.assign_unit(destination, span),
                    (None, None) => {}
                }
                let exit = self.exit_of(target)?;
                let depth = self.loop_target(target)?.depth;
                self.leave_scopes(depth, span);
                self.terminate(TerminatorKind::Goto(exit), span);
            }
            ExpressionKind::Overrun { target } => {
                let overrun = match self.loop_target(target)?.overrun {
                    Some(overrun) => overrun,
                    None => {
                        let overrun = self.body.alloc_block();
                        self.loop_target(target)?.overrun = Some(overrun);
                        overrun
                    }
                };
                let depth = self.loop_target(target)?.depth;
                self.leave_scopes(depth, span);
                self.terminate(TerminatorKind::Goto(overrun), span);
            }
            ExpressionKind::Continue { target } => {
                let target = self.loop_target(target)?;
                let (header, depth) = (target.header, target.depth);
                self.leave_scopes(depth, span);
                self.terminate(TerminatorKind::Goto(header), span);
            }
            _ => return Err(Stop::Unsupported),
        }
        Ok(())
    }

    fn loop_target(&mut self, id: LoopId) -> Lowered<&mut LoopTarget> {
        self.loops
            .iter_mut()
            .rev()
            .find(|target| target.id == id)
            .ok_or(Stop::Unsupported)
    }

    /// The block after the loop `id`, made when it is first needed.
    fn exit_of(&mut self, id: LoopId) -> Lowered<BlockId> {
        if let Some(exit) = self.loop_target(id)?.exit {
            return Ok(exit);
        }
        let exit = self.body.alloc_block();
        self.loop_target(id)?.exit = Some(exit);
        Ok(exit)
    }

    pub(crate) fn assign_unit(&mut self, destination: Place, span: Span) {
        let unit = self.unit();
        self.assign(destination, Rvalue::Use(unit), span);
    }

    /// Writes the value of `id` to `destination`, or only evaluates it when there is none.
    pub(crate) fn lower(&mut self, destination: Option<Place>, id: ExpressionId) -> Lowered<()> {
        match destination {
            Some(destination) => self.write_into(destination, id),
            None => self.effect(id),
        }
    }

    pub(crate) fn branch_on(
        &mut self,
        condition: Operand,
        then: BlockId,
        otherwise: BlockId,
        span: Span,
    ) {
        let r#type = self.mir.intern(Type::Primitive(InternalType::Bool));
        let cases = Arr::from_array([SwitchCase {
            value: Literal::Bool(false),
            target: otherwise,
        }]);
        self.terminate(
            TerminatorKind::Switch {
                value: condition,
                r#type,
                cases,
                otherwise: then,
            },
            span,
        );
    }

    /// Ends one of the ways into `join`: it goes there, unless it left on its own.
    pub(crate) fn join(
        &mut self,
        join: &mut Option<BlockId>,
        result: Lowered<()>,
        span: Span,
    ) -> Lowered<()> {
        match result {
            Ok(()) => {
                let join = *join.get_or_insert_with(|| self.body.alloc_block());
                self.terminate(TerminatorKind::Goto(join), span);
                Ok(())
            }
            Err(Stop::Diverged) => Ok(()),
            Err(stop) => Err(stop),
        }
    }

    /// Goes on in `block`, or stops when no way leads there.
    pub(crate) fn go_on_in(&mut self, block: Option<BlockId>) -> Lowered<()> {
        self.block = block.ok_or(Stop::Diverged)?;
        Ok(())
    }
}
