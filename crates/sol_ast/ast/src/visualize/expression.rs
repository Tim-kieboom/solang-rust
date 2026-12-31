use crate::{
    Body, Capture, Expression, ExpressionId, ExpressionKind, ForKind, If, IfBranch, IsKind, Match,
    MatchPattern, MatchPatternKind, SpawnKind, TaskKind, VariablePattern, VariantMode,
    visualize::{Visualize, Visualizer},
};

impl Visualize<Visualizer<'_>> for Expression {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match &self.kind {
            // `()`
            ExpressionKind::None => v.write("()"),
            ExpressionKind::Literal(literal) => literal.visualize(v),
            ExpressionKind::Format(pieces) => {
                v.write("f\"");
                for piece in pieces.iter() {
                    match piece {
                        crate::FormatPiece::Text(text) => {
                            let quoted = format!("{:?}", &**text);
                            let inside = &quoted[1..quoted.len() - 1];
                            v.write(&inside.replace('{', "{{").replace('}', "}}"));
                        }
                        crate::FormatPiece::Value { value, spec } => {
                            v.write("{");
                            v.expression(*value);
                            if let Some(spec) = spec {
                                v.write(":");
                                v.format_spec(spec);
                            }
                            v.write("}");
                        }
                    }
                }
                v.write("\"");
            }
            ExpressionKind::Binding(pattern) => pattern.visualize(v),
            ExpressionKind::Body(id) => v.body(*id),
            ExpressionKind::Unary { left, operator } => {
                v.write(operator.kind.as_str());
                v.operand(*left);
            }
            ExpressionKind::Binary {
                left,
                operator,
                right,
            } => {
                v.operand(*left);
                v.write(" ");
                v.write(operator.kind.as_str());
                v.write(" ");
                v.operand(*right);
            }
            ExpressionKind::Call {
                name,
                generics,
                args,
                callee,
            } => {
                if let Some(callee) = callee {
                    v.operand(*callee);
                    v.write(".");
                }
                v.write(name.as_str());
                v.type_arguments(generics);
                v.write("(");
                v.arguments(args);
                v.write(")");
            }
            ExpressionKind::CallValue { callee, args } => {
                v.write("(");
                v.expression(*callee);
                v.write(")(");
                v.arguments(args);
                v.write(")");
            }
            ExpressionKind::For(node) => node.visualize(v),
            ExpressionKind::If(node) => node.visualize(v),
            ExpressionKind::Match(node) => node.visualize(v),
            ExpressionKind::Break { label, value } => {
                v.write("break");
                if let Some(label) = label {
                    v.write(" ");
                    label.visualize(v);
                }
                if let Some(value) = value {
                    v.write(" ");
                    v.expression(*value);
                }
            }
            ExpressionKind::Continue { label } => {
                v.write("continue");
                if let Some(label) = label {
                    v.write(" ");
                    label.visualize(v);
                }
            }
            ExpressionKind::Labeled { label, body } => {
                label.visualize(v);
                v.write(": ");
                v.body(*body);
            }
            ExpressionKind::Return(value) => {
                v.write("return");
                if let Some(value) = value {
                    v.write(" ");
                    v.expression(*value);
                }
            }

            ExpressionKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    v.operand(*start);
                }
                v.write(kind.symbol());
                if let Some(end) = end {
                    v.operand(*end);
                }
            }
            ExpressionKind::Index { target, index } => {
                v.operand(*target);
                v.write("[");
                v.expression(*index);
                v.write("]");
            }
            ExpressionKind::Field { target, name } => {
                v.operand(*target);
                v.write(".");
                v.write(name.as_str());
            }
            ExpressionKind::Try(value) => {
                v.operand(*value);
                v.write("?");
            }
            ExpressionKind::SolBlock(body) => {
                v.write("sol ");
                v.body(*body);
            }
            ExpressionKind::Const(inner) => {
                v.write("const ");
                v.expression(*inner);
            }
            ExpressionKind::Unsafe(body) => {
                v.write("unsafe ");
                v.body(*body);
            }
            ExpressionKind::Await(value) => {
                v.operand(*value);
                v.write(".await");
            }
            ExpressionKind::Task { kind, body } => {
                v.write(match kind {
                    TaskKind::Blocking => "task.blocking ",
                    TaskKind::Scoped => "task ",
                });
                v.body(*body);
            }
            ExpressionKind::Spawn { kind, body } => {
                v.write(match kind {
                    SpawnKind::Parallel => "spawn.parallel ",
                    SpawnKind::Concurrent => "spawn ",
                });
                v.body(*body);
            }
            ExpressionKind::Variant { name, args } => {
                v.write(".");
                v.write(name.as_str());
                if let Some(args) = args {
                    v.write("(");
                    v.arguments(args);
                    v.write(")");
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
                v.operand(*value);
                v.write(match mode {
                    VariantMode::Map => "->",
                    VariantMode::Match => ".",
                });
                v.write(name.as_str());
                v.variant_block(binding.as_ref(), *body);
            }
            ExpressionKind::VariantElse { value, body, .. } => {
                v.operand(*value);
                v.write(".else");
                v.variant_block(None, *body);
            }
            ExpressionKind::Is {
                value,
                pattern,
                kind,
            } => {
                v.operand(*value);
                v.write(match kind {
                    IsKind::IsNot => " is not ",
                    IsKind::Is => " is ",
                });
                pattern.visualize(v);
            }
            ExpressionKind::Generator(generator) => {
                v.write("[");
                v.generator(generator);
                v.write("]");
            }
            ExpressionKind::GeneratorCast { ty, generator } => {
                v.cast_type(ty);
                v.write(".[");
                v.generator(generator);
                v.write("]");
            }
            ExpressionKind::Closure {
                weak,
                params,
                body,
                asyncness,
                capture,
            } => {
                if asyncness.is_async() {
                    v.write("async ");
                }
                if *capture == Capture::Move {
                    v.write("move ");
                }
                v.write("Fn");
                v.closure_block(weak, params.as_deref(), *body);
            }
            ExpressionKind::TypeInfo(path) => {
                v.operand(*path);
                v.write(".type");
            }
            ExpressionKind::Copy(value) => {
                v.operand(*value);
                v.write(".copy");
            }

            ExpressionKind::ArrayCast { ty, items } => {
                v.cast_type(ty);
                v.write(".[");
                v.expression_list(items);
                v.write("]");
            }
            ExpressionKind::CastFunction(ty) => {
                v.cast_type(ty);
                v.write(".");
            }
            ExpressionKind::Cast { ty, value } => {
                v.cast_type(ty);
                v.write(".(");
                if let Some(value) = value {
                    v.expression(*value);
                }
                v.write(")");
            }

            ExpressionKind::Ref { left, mutable } => {
                v.write("&");
                if mutable.is_mut() {
                    v.write("mut ");
                }
                v.prefix_operand(*left);
            }
            ExpressionKind::Deref(left) => {
                v.write("*");
                v.prefix_operand(*left);
            }
            ExpressionKind::Array(items) => {
                v.write("[");
                v.expression_list(items);
                v.write("]");
            }
            ExpressionKind::Tuple(items) => {
                v.write("(");
                v.expression_list(items);
                if items.len() == 1 {
                    v.write(",");
                }
                v.write(")");
            }
            ExpressionKind::NamedTuple(fields) => {
                v.write("(");
                for (index, field) in fields.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    v.write(field.name.as_str());
                    v.write(":");
                    if let Some(value) = field.value {
                        v.write(" ");
                        v.expression(value);
                    }
                }
                v.write(")");
            }
        }
    }
}

impl Visualizer<'_> {
    /// `<int, str>`, nothing when there are none
    pub(super) fn type_arguments(&mut self, generics: &[crate::TypeNode]) {
        if generics.is_empty() {
            return;
        }

        self.write("<");
        for (index, ty) in generics.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.ty(ty);
        }
        self.write(">");
    }

    /// `a, b, c`
    /// The type of a cast: a type that does not start with a name is written in angle brackets (GRAMMAR 2.4).
    fn cast_type(&mut self, ty: &crate::TypeNode) {
        use crate::TypeNodeKind;
        let bare = matches!(
            ty.kind,
            TypeNodeKind::Custom(_)
                | TypeNodeKind::Internal(_)
                | TypeNodeKind::Generic { .. }
                | TypeNodeKind::Array { .. }
                | TypeNodeKind::View { .. }
        );
        if bare {
            self.ty(ty);
            return;
        }

        self.write("<");
        self.ty(ty);
        self.write(">");
    }

    /// `a, name: b`
    fn arguments(&mut self, args: &[crate::Argument]) {
        for (index, arg) in args.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            if let Some(name) = &arg.name {
                self.write_fmt(format_args!("{name}: "));
            }
            self.expression(arg.value);
        }
    }

    /// The `{..}` of a variant chain block, with its explicit payload name (`{x => ..}`) when it has one.
    fn variant_block(&mut self, binding: Option<&vocab::Ident>, body: crate::BodyId) {
        let statements: Vec<_> = match self.krate.bodies.get(body) {
            Ok(body) => body.statements.iter().copied().collect(),
            Err(_) => return self.unprinted(&format!("missing {body:?}")),
        };

        self.braces(|v| {
            if let Some(binding) = binding {
                v.write(binding.as_str());
                v.write(" =>");
                v.newline();
            }

            v.print_statements(statements.into_iter());
        });
    }

    /// `for i, el in xs => body`, or `for xs`.
    fn generator(&mut self, generator: &crate::Generator) {
        self.write("for ");
        if let Some(element) = &generator.element {
            if let Some(index) = &generator.index {
                super::statement::pattern_item(self, index);
                self.write(", ");
            }
            super::statement::pattern_item(self, element);
            self.write(" in ");
        }

        self.expression(generator.source);
        if let Some(body) = generator.body {
            self.write(" => ");
            self.expression(body);
        }
    }

    /// The `{..}` of a closure: `{it.f()}` without parameters, `{a, b => ..}` with them, `{=> ..}` with none.
    fn closure_block(
        &mut self,
        weak: &[vocab::Ident],
        params: Option<&[crate::DeclarePattern]>,
        body: crate::BodyId,
    ) {
        let statements: Vec<_> = match self.krate.bodies.get(body) {
            Ok(body) => body.statements.iter().copied().collect(),
            Err(_) => return self.unprinted(&format!("missing {body:?}")),
        };

        self.braces(|v| {
            if let Some(params) = params {
                for (index, name) in weak.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    v.write("weak ");
                    v.write(name.as_str());
                }
                for (index, param) in params.iter().enumerate() {
                    if index != 0 || !weak.is_empty() {
                        v.write(", ");
                    }
                    super::statement::pattern_item(v, param);
                }
                v.write(if params.is_empty() && weak.is_empty() {
                    "=>"
                } else {
                    " =>"
                });
                v.newline();
            }

            v.print_statements(statements.into_iter());
        });
    }

    fn expression_list(&mut self, items: &[ExpressionId]) {
        for (index, item) in items.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.expression(*item);
        }
    }
}

impl Visualize<Visualizer<'_>> for crate::For {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        if let Some(label) = &self.label {
            label.visualize(v);
            v.write(": ");
        }

        v.write("for ");
        match &self.kind {
            ForKind::Loop => (),
            ForKind::While(value) => {
                v.expression(*value);
                v.write(" ");
            }
            ForKind::Foreach {
                index,
                element,
                collection,
            } => {
                if let Some(index) = index {
                    v.write(modifier_prefix(index.modifier));
                    index.visualize(v);
                    v.write(", ");
                }

                v.write(modifier_prefix(element.modifier));
                element.visualize(v);
                v.write(" in ");
                v.expression(*collection);
                v.write(" ");
            }
        }

        if let Some(limit) = &self.limit {
            v.write("limit ");
            v.expression(limit.rounds);
            v.write(" ");
        }
        v.body(self.body);
        if let Some(limit) = &self.limit {
            v.write(" else ");
            v.body(limit.otherwise);
        }
    }
}

/// `mut ` / `const ` in front of a binding, nothing for the default.
fn modifier_prefix(modifier: crate::TypeModifier) -> &'static str {
    match modifier {
        crate::TypeModifier::Mut => "mut ",
        crate::TypeModifier::Comptime => "const ",
        crate::TypeModifier::Immut => "",
    }
}

impl Visualize<Visualizer<'_>> for VariablePattern {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match self {
            VariablePattern::Variable(name) => v.write(name.as_str()),
            VariablePattern::Discard => v.write("_"),
        }
    }
}

impl Visualize<Visualizer<'_>> for If {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write("if ");
        v.expression(self.condition);
        v.write(" ");
        v.body(self.then);

        match &self.branch {
            None => (),
            Some(IfBranch::If(next)) => {
                v.write(" else ");
                next.visualize(v);
            }
            Some(IfBranch::Else(body)) => {
                v.write(" else ");
                v.body(*body);
            }
        }
    }
}

impl Visualize<Visualizer<'_>> for Match {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write("match ");
        v.expression(self.subject);
        if self.arms.is_empty() {
            v.write(" {}");
            return;
        }

        v.write(" ");
        v.braces(|v| {
            for (index, arm) in self.arms.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }

                arm.pattern.visualize(v);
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
}

impl Visualize<Visualizer<'_>> for MatchPattern {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match &self.kind {
            MatchPatternKind::Wildcard => v.write("_"),
            MatchPatternKind::Binding(name) => v.write(name.as_str()),
            MatchPatternKind::Literal(literal) => literal.visualize(v),
            MatchPatternKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    start.visualize(v);
                }
                v.write(kind.symbol());
                if let Some(end) = end {
                    end.visualize(v);
                }
            }
            MatchPatternKind::Tuple(items) => {
                v.write("(");
                for (index, item) in items.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    item.visualize(v);
                }
                v.write(")");
            }
            MatchPatternKind::Slice(items) => {
                v.write("[");
                for (index, item) in items.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    match item {
                        crate::SlicePattern::Item(pattern) => pattern.visualize(v),
                        crate::SlicePattern::Rest(name) => {
                            v.write("..");
                            if let Some(name) = name {
                                v.write(name.as_str());
                            }
                        }
                    }
                }
                v.write("]");
            }
            MatchPatternKind::MutBinding(name) => {
                v.write("mut ");
                v.write(name.as_str());
            }
            MatchPatternKind::At { name, pattern } => {
                v.write(name.as_str());
                v.write(" @ ");
                pattern.visualize(v);
            }
            MatchPatternKind::Ref { mutable, pattern } => {
                v.write(if mutable.is_mut() { "&mut " } else { "&" });
                pattern.visualize(v);
            }
            MatchPatternKind::Path {
                leading_dot,
                segments,
                fields,
            } => {
                if *leading_dot {
                    v.write(".");
                }
                for (index, segment) in segments.iter().enumerate() {
                    if index != 0 {
                        v.write(".");
                    }
                    v.write(segment.as_str());
                }
                if let Some(fields) = fields {
                    pattern_fields(v, fields);
                }
            }
            MatchPatternKind::NamedTuple(fields) => pattern_fields(v, fields),
            MatchPatternKind::Or(items) => {
                for (index, item) in items.iter().enumerate() {
                    if index != 0 {
                        v.write(" | ");
                    }
                    item.visualize(v);
                }
            }
        }
    }
}

/// `(a, name:, other: pattern, ..)`
fn pattern_fields(v: &mut Visualizer<'_>, fields: &crate::PatternFields) {
    v.write("(");
    let mut first = true;
    for field in fields.fields.iter() {
        if !first {
            v.write(", ");
        }
        first = false;
        if let Some(name) = &field.name {
            v.write(name.as_str());
            v.write(":");
            if field.pattern.is_some() {
                v.write(" ");
            }
        }
        if let Some(pattern) = &field.pattern {
            pattern.visualize(v);
        }
    }
    if fields.rest.is_present() {
        v.write(if first { ".." } else { ", .." });
    }
    v.write(")");
}

impl Visualize<Visualizer<'_>> for Body {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        if self.statements.is_empty() {
            v.write("{}");
            return;
        }

        v.braces(|v| v.print_statements(self.statements.iter().copied()));
    }
}

impl<'a> Visualizer<'a> {
    /// The operand of `&` or `*`: a prefix operator on a prefix operator needs no parentheses (`&&b`, `**p`).
    fn prefix_operand(&mut self, id: ExpressionId) {
        let is_prefix = self.krate.expressions.get(id).is_ok_and(|node| {
            matches!(
                node.kind,
                ExpressionKind::Unary { .. }
                    | ExpressionKind::Ref { .. }
                    | ExpressionKind::Deref(_)
            )
        });

        if is_prefix {
            self.expression(id);
        } else {
            self.operand(id);
        }
    }

    /// An operand of an operator or call. Nested operators get parentheses so the
    /// precedence the parser chose is visible in the output.
    pub(super) fn operand(&mut self, id: ExpressionId) {
        let needs_parens = self.krate.expressions.get(id).is_ok_and(|node| {
            matches!(
                node.kind,
                ExpressionKind::Binary { .. }
                    | ExpressionKind::Unary { .. }
                    | ExpressionKind::Is { .. }
                    | ExpressionKind::Ref { .. }
                    | ExpressionKind::Deref(_)
                    | ExpressionKind::Range { .. }
                    | ExpressionKind::Return(_)
                    | ExpressionKind::Break { .. }
            )
        });

        if needs_parens {
            self.write("(");
            self.expression(id);
            self.write(")");
        } else {
            self.expression(id);
        }
    }
}

impl Visualizer<'_> {
    fn format_spec(&mut self, spec: &crate::FormatSpec) {
        use crate::{Form, FormatAlign, FormatTrait, Sign, Zeros};
        if let Some(fill) = spec.fill {
            self.write(fill.encode_utf8(&mut [0; 4]));
        }
        self.write(match spec.align {
            Some(FormatAlign::Left) => "<",
            Some(FormatAlign::Center) => "^",
            Some(FormatAlign::Right) => ">",
            None => "",
        });
        if spec.sign == Sign::Always {
            self.write("+");
        }
        if spec.form == Form::Alternate {
            self.write("#");
        }
        if spec.zeros == Zeros::Pad {
            self.write("0");
        }
        if let Some(width) = &spec.width {
            self.format_count(width);
        }
        if let Some(precision) = &spec.precision {
            self.write(".");
            self.format_count(precision);
        }
        self.write(match spec.trait_of {
            FormatTrait::Display => "",
            FormatTrait::Debug => "?",
            FormatTrait::LowerHex => "x",
            FormatTrait::UpperHex => "X",
            FormatTrait::Octal => "o",
            FormatTrait::Binary => "b",
            FormatTrait::LowerExp => "e",
            FormatTrait::UpperExp => "E",
        });
    }

    fn format_count(&mut self, count: &crate::FormatCount) {
        match count {
            crate::FormatCount::Number(number) => self.write(&number.to_string()),
            crate::FormatCount::Value(value) => {
                self.write("{");
                self.expression(*value);
                self.write("}");
            }
        }
    }
}
