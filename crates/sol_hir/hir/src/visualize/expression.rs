use ast::{IsKind, RangeKind, SpawnKind, TaskKind, VariantMode};

use crate::{
    Argument, Block, CaptureMode, CaptureSource, Closure, ClosureKind, ExpressionId,
    ExpressionKind, Origin, Statement, StatementKind,
    visualize::{Visualizer, write_literal},
};

impl Visualizer<'_> {
    pub fn expression(&mut self, id: ExpressionId) {
        let body = self.current();
        let expression = body.expression(id);
        if let Origin::Desugar { kind, .. } = expression.origin {
            self.note.get_or_insert(kind);
        }

        match &expression.kind {
            ExpressionKind::Unit => self.write("()"),
            ExpressionKind::Discard => self.write("_"),
            ExpressionKind::Literal(literal) => write_literal(self, literal),
            ExpressionKind::Path(path) => self.path(path, &[]),
            ExpressionKind::Unary { operator, operand } => {
                self.write(operator.as_str());
                self.operand(*operand);
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                self.operand(*left);
                self.write(&format!(" {} ", operator.as_str()));
                self.operand(*right);
            }
            ExpressionKind::Assign { left, right } => {
                self.expression(*left);
                self.write(" = ");
                self.expression(*right);
            }
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
            } => {
                self.expression(*left);
                self.write(&format!(" {}= ", operator.as_str()));
                self.expression(*right);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.operand(*callee);
                self.write("(");
                self.arguments(arguments);
                self.write(")");
            }
            ExpressionKind::CallValue { callee, arguments } => {
                self.write("(");
                self.expression(*callee);
                self.write(")(");
                self.arguments(arguments);
                self.write(")");
            }
            ExpressionKind::MethodCall {
                receiver,
                name,
                generics,
                arguments,
            } => {
                self.operand(*receiver);
                self.write(".");
                self.write(name.as_str());
                if !generics.is_empty() {
                    self.write("<");
                    self.types(generics);
                    self.write(">");
                }
                self.write("(");
                self.arguments(arguments);
                self.write(")");
            }
            ExpressionKind::Field { target, name } => {
                self.operand(*target);
                self.write(".");
                self.write(name.as_str());
            }
            ExpressionKind::Index { target, index } => {
                self.operand(*target);
                self.write("[");
                self.expression(*index);
                self.write("]");
            }
            ExpressionKind::Block(block) => self.block(block),
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.if_expression(*condition, *then, *otherwise),
            ExpressionKind::Loop {
                label,
                body,
                otherwise,
            } => {
                self.label_prefix(*label);
                self.write("for ");
                self.braced(*body);
                if let Some(otherwise) = otherwise {
                    self.write(" else ");
                    self.braced(otherwise.body);
                }
            }
            ExpressionKind::Overrun(value) => {
                self.write("overrun");
                if let Some(value) = value {
                    self.write(" ");
                    self.expression(*value);
                }
            }
            ExpressionKind::Match { scrutinee, arms } => {
                self.write("match ");
                self.expression(*scrutinee);
                self.write(" ");
                self.braces(|v| {
                    for (index, arm) in arms.iter().enumerate() {
                        if index != 0 {
                            v.newline();
                        }
                        v.pattern(arm.pattern);
                        if let Some(guard) = arm.guard {
                            v.write(" if ");
                            v.expression(guard);
                        }
                        v.write(" => ");
                        v.expression(arm.body);
                        v.write(",");
                    }
                });
            }
            ExpressionKind::Break { label, value } => {
                self.write("break");
                if let Some(label) = label {
                    self.write(" '");
                    self.write_label(*label);
                }
                if let Some(value) = value {
                    self.write(" ");
                    self.expression(*value);
                }
            }
            ExpressionKind::Continue { label } => {
                self.write("continue");
                if let Some(label) = label {
                    self.write(" '");
                    self.write_label(*label);
                }
            }
            ExpressionKind::Return(value) => {
                self.write("return");
                if let Some(value) = value {
                    self.write(" ");
                    self.expression(*value);
                }
            }
            ExpressionKind::AddressOf { mutable, operand } => {
                self.write("&");
                if mutable.is_mut() {
                    self.write("mut ");
                }
                self.operand(*operand);
            }
            ExpressionKind::Dereference(operand) => {
                self.write("*");
                self.operand(*operand);
            }
            ExpressionKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    self.operand(*start);
                }
                self.write(kind.symbol());
                if let Some(end) = end {
                    self.operand(*end);
                }
            }
            ExpressionKind::InferredVariant { name, arguments } => {
                self.write(".");
                self.write(name.as_str());
                if let Some(arguments) = arguments {
                    self.write("(");
                    self.arguments(arguments);
                    self.write(")");
                }
            }
            ExpressionKind::VariantAccess {
                value,
                name,
                binding,
                body,
                mode,
                ..
            } => {
                self.operand(*value);
                self.write(match mode {
                    VariantMode::Map => "->",
                    VariantMode::Match => ".",
                });
                self.write(name.as_str());
                self.write("{ ");
                self.write_local(*binding);
                self.write(" => ");
                self.expression(*body);
                self.write(" }");
            }
            ExpressionKind::VariantElse { value, body, .. } => {
                self.operand(*value);
                self.write(".else{ ");
                self.expression(*body);
                self.write(" }");
            }
            ExpressionKind::Is {
                value,
                pattern,
                kind,
            } => {
                self.operand(*value);
                self.write(match kind {
                    IsKind::Is => " is ",
                    IsKind::IsNot => " is not ",
                });
                self.pattern(*pattern);
            }
            ExpressionKind::CastFunction(r#type) => {
                self.cast_type(r#type);
                self.write(".");
            }
            ExpressionKind::Cast { r#type, value } => {
                self.cast_type(r#type);
                self.write(".(");
                if let Some(value) = value {
                    self.expression(*value);
                }
                self.write(")");
            }
            ExpressionKind::Array(items) => {
                self.write("[");
                self.expressions(items);
                self.write("]");
            }
            ExpressionKind::ArrayCast { r#type, items } => {
                self.cast_type(r#type);
                self.write(".[");
                self.expressions(items);
                self.write("]");
            }
            ExpressionKind::FromGenerator { r#type, generator } => {
                self.cast_type(r#type);
                // the generator prints its own brackets
                self.write(".");
                self.expression(*generator);
            }
            ExpressionKind::Closure(closure) => self.closure(closure),
            ExpressionKind::Generator { source, item } => {
                self.write("[for ");
                self.expression(*source);
                if let Some(item) = item {
                    self.write(" => ");
                    self.expression(*item);
                }
                self.write("]");
            }
            ExpressionKind::Tuple(items) => {
                self.write("(");
                self.expressions(items);
                if items.len() == 1 {
                    self.write(",");
                }
                self.write(")");
            }
            ExpressionKind::NamedTuple(fields) => {
                self.write("(");
                for (index, field) in fields.iter().enumerate() {
                    if index != 0 {
                        self.write(", ");
                    }
                    self.write(field.name.as_str());
                    self.write(": ");
                    self.expression(field.value);
                }
                self.write(")");
            }
            ExpressionKind::Await(value) => {
                self.operand(*value);
                self.write(".await");
            }
            ExpressionKind::Task { kind, body } => {
                self.write(match kind {
                    TaskKind::Scoped => "task ",
                    TaskKind::Blocking => "task.blocking ",
                });
                self.braced(*body);
            }
            ExpressionKind::Spawn { kind, body } => {
                self.write(match kind {
                    SpawnKind::Concurrent => "spawn ",
                    SpawnKind::Parallel => "spawn.parallel ",
                });
                self.braced(*body);
            }
            ExpressionKind::SolBlock(body) => {
                self.write("sol ");
                self.braced(*body);
            }
            ExpressionKind::TypeInfo(r#type) => {
                self.cast_type(r#type);
                self.write(".type");
            }
            ExpressionKind::ConstForEach { local, list, body } => {
                self.write("const for ");
                match local {
                    Some(local) => self.write_local(*local),
                    None => self.write("_"),
                }
                self.write(" in ");
                self.expression(*list);
                self.write(" ");
                self.braced(*body);
            }
            ExpressionKind::ConstFor {
                local,
                start,
                end,
                kind,
                body,
            } => {
                self.write("const for ");
                match local {
                    Some(local) => self.write_local(*local),
                    None => self.write("_"),
                }
                self.write(" in ");
                self.expression(*start);
                self.write(match kind {
                    RangeKind::Inclusive => "..=",
                    _ => "..",
                });
                self.expression(*end);
                self.write(" ");
                self.expression(*body);
            }
            ExpressionKind::Unsafe(body) => {
                self.write("unsafe ");
                self.braced(*body);
            }
            ExpressionKind::Const(inner) => {
                self.write("const ");
                self.expression(*inner);
            }
            ExpressionKind::Error => self.write("<error>"),
        }
    }

    /// An operand of an operator: anything that is not a single token is parenthesised, so the printout shows
    /// the grouping the tree has.
    fn operand(&mut self, id: ExpressionId) {
        let plain = matches!(
            self.current().expression(id).kind,
            ExpressionKind::Unit
                | ExpressionKind::Discard
                | ExpressionKind::Literal(_)
                | ExpressionKind::Path(_)
                | ExpressionKind::Call { .. }
                | ExpressionKind::MethodCall { .. }
                | ExpressionKind::Field { .. }
                | ExpressionKind::Index { .. }
                | ExpressionKind::Tuple(_)
                | ExpressionKind::Array(_)
        );
        if plain {
            self.expression(id);
            return;
        }
        self.write("(");
        self.expression(id);
        self.write(")");
    }

    /// `a, name: b`
    fn arguments(&mut self, arguments: &[Argument]) {
        for (index, argument) in arguments.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            if let Some(name) = &argument.name {
                self.write(name.as_str());
                self.write(": ");
            }
            self.expression(argument.value);
        }
    }

    fn expressions(&mut self, items: &[ExpressionId]) {
        for (index, item) in items.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.expression(*item);
        }
    }

    /// The type of a cast: a type that does not start with a name is written in angle brackets (GRAMMAR 2.4).
    fn cast_type(&mut self, ty: &crate::Type) {
        use crate::TypeKind;
        let bare = matches!(
            ty.kind,
            TypeKind::Path(_)
                | TypeKind::Bound { .. }
                | TypeKind::Array { .. }
                | TypeKind::View { .. }
        );
        if bare {
            self.ty(ty);
            return;
        }
        self.write("<");
        self.ty(ty);
        self.write(">");
    }

    fn label_prefix(&mut self, label: Option<crate::LabelId>) {
        if let Some(label) = label {
            self.write("'");
            self.write_label(label);
            self.write(": ");
        }
    }

    /// An expression in the place of a block: a block prints as it is, anything else gets braces.
    fn braced(&mut self, id: ExpressionId) {
        if matches!(self.current().expression(id).kind, ExpressionKind::Block(_)) {
            self.expression(id);
            return;
        }
        self.braces(|v| v.expression(id));
    }

    fn if_expression(
        &mut self,
        condition: ExpressionId,
        then: ExpressionId,
        otherwise: Option<ExpressionId>,
    ) {
        self.write("if ");
        self.expression(condition);
        self.write(" ");
        self.braced(then);
        let Some(otherwise) = otherwise else {
            return;
        };
        self.write(" else ");
        match self.current().expression(otherwise).kind {
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            } => self.if_expression(condition, then, otherwise),
            _ => self.braced(otherwise),
        }
    }

    fn block(&mut self, block: &Block) {
        self.label_prefix(block.label);
        if block.statements.is_empty() && block.tail.is_none() {
            self.write("{}");
            return;
        }
        self.braces(|v| {
            let count = block.statements.len();
            for (index, statement) in block.statements.iter().enumerate() {
                v.statement_line(statement);
                if index + 1 < count || block.tail.is_some() {
                    v.newline();
                }
            }
            if let Some(tail) = block.tail {
                v.line(|v| v.expression(tail));
            }
        });
    }

    /// Prints one line of a block, then the comment of the sugar it holds.
    fn line(&mut self, inner: impl FnOnce(&mut Self)) {
        let outer = self.note.take();
        inner(self);
        self.flush_note();
        self.note = outer;
    }

    fn statement_line(&mut self, statement: &Statement) {
        self.line(|v| match &statement.kind {
            StatementKind::Let {
                pattern,
                r#type,
                initializer,
            } => {
                v.pattern(*pattern);
                if let Some(r#type) = r#type {
                    v.write(" ");
                    v.ty(r#type);
                }
                v.write(" := ");
                v.expression(*initializer);
            }
            StatementKind::Expression(expression) => v.expression(*expression),
            StatementKind::Function(id) => v.nested(*id),
            StatementKind::Item(def) => v.local_item(*def),
        });
    }

    fn closure(&mut self, closure: &Closure) {
        if closure.asyncness.is_async() {
            self.write("async ");
        }
        if closure
            .captures
            .iter()
            .any(|capture| capture.mode == CaptureMode::Move)
        {
            self.write("move ");
        }
        self.write(match closure.kind {
            ClosureKind::Closure => "Fn",
            ClosureKind::Generator => "generator",
        });
        self.write("{ ");

        let names = self.capture_names(closure);
        let weak: Vec<_> = closure
            .captures
            .iter()
            .zip(&names)
            .filter(|(capture, _)| capture.mode == CaptureMode::Weak)
            .map(|(_, name)| format!("weak {name}"))
            .collect();

        let Some(inner) = self.hir.body(closure.body) else {
            self.unprinted(&format!("missing body {}", closure.body.index()));
            self.write(" }");
            return;
        };

        let heads = weak;
        self.write(&heads.join(", "));
        for (index, local) in closure.parameters.iter().enumerate() {
            if index != 0 || !heads.is_empty() {
                self.write(", ");
            }
            self.write(inner.local(*local).name.as_str());
            if let Some(Some(written)) = closure.parameter_types.get(index) {
                self.write(" ");
                self.ty(written);
            }
        }
        let empty = heads.is_empty() && closure.parameters.is_empty();
        if !empty || closure.kind == ClosureKind::Closure {
            self.write(if empty { "=> " } else { " => " });
        }

        self.captures.push(names);
        let previous = self.body.replace(inner);
        self.expression(inner.value());
        self.body = previous;
        self.captures.pop();
        self.write(" }");
    }

    /// The names the closure captures, as the enclosing body calls them.
    fn capture_names(&self, closure: &Closure) -> Vec<String> {
        closure
            .captures
            .iter()
            .map(|capture| match capture.source {
                CaptureSource::Local(local) => self.current().local(local).name.as_str().to_owned(),
                CaptureSource::This => "this".to_owned(),
                CaptureSource::Capture(index) => self
                    .captures
                    .last()
                    .and_then(|names| names.get(index as usize))
                    .cloned()
                    .unwrap_or_else(|| format!("<capture {index}>")),
            })
            .collect()
    }
}
