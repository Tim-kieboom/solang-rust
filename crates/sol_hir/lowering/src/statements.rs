use std::collections::HashMap;

use ast::{AssignOperator, FunctionKind, StatementKind as Syntax, TypeNode, TypeNodeKind};
use collect::DefId;
use hir::{Block, BodyId, ExpressionId, ExpressionKind, Statement, StatementKind};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{LowerFaultKind, function::Lowerer};

impl Lowerer<'_, '_> {
    /// A body as a block of its own scope.
    pub(crate) fn body_block(&mut self, id: ast::BodyId) -> ExpressionId {
        self.scoped(|lowerer| lowerer.block_of(id, None))
    }

    /// The statements of a body, then its value: the last expression when it has no `;`.
    pub(crate) fn block_of(
        &mut self,
        id: ast::BodyId,
        label: Option<hir::LabelId>,
    ) -> ExpressionId {
        let krate = self.cx.krate;
        let Ok(body) = krate.bodies().get(id) else {
            self.cx.fault(
                LowerFaultKind::Internal("a body id that is not in the arena".into()),
                Span::new_error(),
            );
            return self.emit(ExpressionKind::Error, Span::new_error());
        };

        let mut ids: &[ast::StatementId] = &body.statements;
        let mut tail = None;
        if let Some((last, rest)) = ids.split_last()
            && let Ok(statement) = krate.statements().get(*last)
            && let Syntax::Expression {
                value,
                ends_semicolon: false,
            } = &statement.kind
        {
            tail = Some(*value);
            ids = rest;
        }

        let imports = self.enter_imports(id);
        self.hoist_types(id, &body.statements);
        let hoisted = self.hoist(&body.statements);
        let statements: Vec<_> = ids
            .iter()
            .filter_map(|statement| self.statement(*statement, id, &hoisted))
            .collect();
        let tail = tail.map(|value| self.expression(value));

        self.cx.resolver.leave_block(imports);

        self.emit(
            ExpressionKind::Block(Block {
                label,
                statements: Arr::from_vec(statements),
                tail,
            }),
            body.span,
        )
    }

    /// Brings the imports of a block into its lookups, and reports what is wrong with them (GRAMMAR 4.5).
    fn enter_imports(&mut self, block: ast::BodyId) -> usize {
        let map = self.cx.map;
        let imports = map.block_imports(block);
        if imports.is_empty() {
            return 0;
        }

        let (faults, bound) = self.cx.resolver.check_block_imports(&self.viewer, imports);
        for fault in faults {
            self.cx
                .fault(LowerFaultKind::Resolve(fault.kind), fault.span);
        }
        // before the block is entered, so that only what may not be hidden is in the way
        for name in bound {
            self.bind_import(&name.str, name.span);
        }
        self.cx.resolver.enter_block(imports)
    }

    /// Declares the types of a block before anything of it is lowered (GRAMMAR 4.5).
    fn hoist_types(&mut self, block: ast::BodyId, statements: &[ast::StatementId]) {
        let krate = self.cx.krate;
        for id in statements {
            let Ok(statement) = krate.statements().get(*id) else {
                continue;
            };
            let name = match &statement.kind {
                Syntax::Struct(declaration) => &declaration.name,
                Syntax::Enum(declaration) => &declaration.name,
                Syntax::TypeAlias(declaration) => &declaration.name,
                _ => continue,
            };
            let def = self.definition_at(&name.str, statement.span);
            // one of two with one name is all that can be found by it; the other is reported
            let Some(def) = def.or_else(|| self.cx.map.local(block, name.as_str())) else {
                continue;
            };
            self.bind_type(&name.str, def, name.span);
        }
    }

    fn definition_at(&self, name: &SharedStr, span: Span) -> Option<DefId> {
        self.cx.find_definition(self.viewer.file, span, name)
    }

    /// Lowers a type, method or impl of a body, which is an item like those of a package.
    fn local_item(&mut self, id: ast::StatementId) -> Option<StatementKind> {
        let visible = self.visible();
        let around = std::mem::replace(&mut self.cx.ambient, visible);
        let def = self.cx.lower_item(self.viewer, id);
        self.cx.ambient = around;

        let def = def?;
        self.cx.hir.mark_local(def);
        Some(StatementKind::Item(def))
    }

    /// Whether `receiver` names a type that `block` declares, which is what a method or impl in it is for.
    fn is_local_receiver(&mut self, block: ast::BodyId, receiver: &TypeNode, span: Span) -> bool {
        // a member type is local when its owner is
        let receiver = match &receiver.kind {
            TypeNodeKind::Member { owner, .. } => owner,
            _ => receiver,
        };
        let name = match &receiver.kind {
            TypeNodeKind::Custom(name) | TypeNodeKind::Generic { name, .. } => Some(name),
            _ => None,
        };
        let local = name
            .map(|name| name.split_once('.').map_or(&**name, |(owner, _)| owner))
            .is_some_and(|name| self.cx.map.local(block, name).is_some());
        if !local {
            self.cx.fault(LowerFaultKind::NonLocalImpl, span);
        }
        local
    }

    /// Declares the functions of a block before its statements are lowered, so all of it can call them
    /// (GRAMMAR 4.5).
    fn hoist(&mut self, statements: &[ast::StatementId]) -> HashMap<ast::StatementId, BodyId> {
        let krate = self.cx.krate;
        let mut hoisted = HashMap::new();
        for id in statements {
            let Ok(statement) = krate.statements().get(*id) else {
                continue;
            };
            let Syntax::Function(function) = &statement.kind else {
                continue;
            };
            let Ok(function) = krate.functions().get(*function) else {
                continue;
            };

            let signature = &function.signature;
            if !matches!(signature.kind, FunctionKind::Normal) {
                continue;
            }

            let body = self.next_body_id();
            let name = &signature.name;
            self.bind_function(&name.str, body, name.span);
            hoisted.insert(*id, body);
        }
        hoisted
    }

    fn statement(
        &mut self,
        id: ast::StatementId,
        block: ast::BodyId,
        hoisted: &HashMap<ast::StatementId, BodyId>,
    ) -> Option<Statement> {
        let krate = self.cx.krate;
        let statement = krate.statements().get(id).ok()?;
        let span = statement.span;

        let kind = match &statement.kind {
            Syntax::Import | Syntax::BodyImport(_) => return None,
            Syntax::Expression { value, .. } => StatementKind::Expression(self.expression(*value)),
            Syntax::Declare(declare) => {
                // the value is read before the names it declares exist: `x := x + 1` reads the old `x`
                let initializer = self.expression(declare.right);
                let r#type = declare.pattern.ty.as_ref().map(|ty| self.lower_type(ty));
                let pattern = self.declare_pattern(&declare.pattern, span);
                if declare.pattern.modifier == ast::TypeModifier::Comptime
                    && let ast::DeclareKind::Variable(name) = &declare.pattern.kind
                {
                    let zero = self.is_literal_zero(declare.right);
                    self.mark_constant(&name.str, zero);
                }
                StatementKind::Let {
                    pattern,
                    r#type,
                    initializer,
                }
            }
            Syntax::Assign {
                left,
                operator,
                right,
            } => {
                let left = self.expression(*left);
                let right = self.expression(*right);
                let kind = match operator.binary_operator() {
                    None => {
                        debug_assert_eq!(*operator, AssignOperator::Assign);
                        ExpressionKind::Assign { left, right }
                    }
                    Some(operator) => ExpressionKind::AssignOperator {
                        operator,
                        left,
                        right,
                    },
                };
                StatementKind::Expression(self.emit(kind, span))
            }
            Syntax::Return { value } => {
                let value = value.map(|value| self.expression(value));
                StatementKind::Expression(self.emit(ExpressionKind::Return(value), span))
            }
            Syntax::Function(function) if hoisted.contains_key(&id) => {
                let function = krate.functions().get(*function).ok()?;
                let body = hoisted[&id];
                self.lower_nested(body, &function.signature, function.body, span);
                StatementKind::Function(body)
            }
            Syntax::Struct(_)
            | Syntax::MemberType { .. }
            | Syntax::Enum(_)
            | Syntax::TypeAlias(_) => self.local_item(id)?,
            Syntax::Impl(declaration) => {
                if !self.is_local_receiver(block, &declaration.receiver, span) {
                    return None;
                }
                self.local_item(id)?
            }
            Syntax::Function(function) => {
                let function = krate.functions().get(*function).ok()?;
                if let FunctionKind::Method { ty, .. } | FunctionKind::Cast { ty } =
                    &function.signature.kind
                {
                    if !self.is_local_receiver(block, ty, function.signature.span) {
                        return None;
                    }
                    self.local_item(id)?
                } else {
                    self.cx.fault(
                        LowerFaultKind::Internal(
                            "a function in a body that was not hoisted".into(),
                        ),
                        span,
                    );
                    return None;
                }
            }
            Syntax::Trait(_) | Syntax::ExternBlock(_) => {
                self.cx.fault(
                    LowerFaultKind::Internal("an item the parser refuses in a body".into()),
                    span,
                );
                return None;
            }
        };
        Some(Statement::new(kind, span))
    }
}
