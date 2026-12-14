//! Shared test harness: a minimal "parser" that is only a cursor and a depth guard.

use ast::{Expression, ExpressionId, ExpressionKind, Fault, FaultKind, Spanned, VariablePattern};
use tokenizer::{
    Cursor,
    token::{Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{
    collections::{id_arena::IdArena, shared_str::SharedStrFactory},
    span::{FileId, Span},
};

use crate::{AbortResult, Depth, ExpressionHost, HasCursor, Report, call_args, expression};

pub struct Host<'src, 'a> {
    pub cur: Cursor<'src, 'a, Fault>,
    pub depth: Depth,
    pub exprs: IdArena<ExpressionId, Expression>,
}

impl<'src, 'a> ExpressionHost<'src, 'a> for Host<'src, 'a> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId {
        self.exprs.alloc(expression)
    }

    fn span_of(&mut self, id: ExpressionId) -> Span {
        self.exprs.force_get(id).span
    }

    /// Minimal leaves, enough to exercise the machinery: numbers, `true`/`false`, names, `name(args)`,
    /// `(expr)`, `()`.
    fn primary(&mut self) -> AbortResult<ExpressionId> {
        let token = self.cur.token().clone();
        let kind = match &token.kind {
            TokenKind::Literal(literal) => {
                self.cur.bump();
                ExpressionKind::Literal(literal.clone())
            }
            TokenKind::Keyword(Keyword::True) => {
                self.cur.bump();
                ExpressionKind::Literal(Literal::Bool(true))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.cur.bump();
                ExpressionKind::Literal(Literal::Bool(false))
            }
            TokenKind::Ident(name) => {
                self.cur.bump();
                if self.cur.at_symbol(Symbol::RoundOpen) && !self.cur.endline_before() {
                    let args = call_args(self)?;
                    ExpressionKind::Call {
                        name: name.clone(),
                        args,
                        callee: None,
                    }
                } else {
                    ExpressionKind::Binding(VariablePattern::Variable(name.clone()))
                }
            }
            TokenKind::Symbol(Symbol::RoundOpen) => {
                self.cur.bump();
                if self.cur.eat_symbol(Symbol::RoundClose) {
                    ExpressionKind::None
                } else {
                    let inner = expression(self)?;
                    crate::expect_symbol(&mut self.cur, Symbol::RoundClose)?;
                    return Ok(inner);
                }
            }
            _ => {
                let kind = FaultKind::Custom("expected an expression".into());
                return Err(self.cur.faults_mut().error(kind, token.span));
            }
        };

        Ok(self.exprs.alloc(Spanned::new(kind, token.span)))
    }
}

/// S-expression text of an expression, so a test can assert a whole tree in one line:
/// `(+ a (* b c))`, `(.. a b)`, `(call f x y)`, `(call m recv x)`.
pub fn show(exprs: &IdArena<ExpressionId, Expression>, id: ExpressionId) -> String {
    let s = |id| show(exprs, id);
    let opt = |id: Option<ExpressionId>| id.map(s).unwrap_or_else(|| "_".to_string());
    match &exprs.force_get(id).kind {
        ExpressionKind::None => "()".into(),
        ExpressionKind::Literal(Literal::Uint(v)) => v.to_string(),
        ExpressionKind::Literal(Literal::Int(v)) => v.to_string(),
        ExpressionKind::Literal(Literal::Float(v)) => format!("{v:?}"),
        ExpressionKind::Literal(Literal::Bool(v)) => v.to_string(),
        ExpressionKind::Literal(_) => "lit".into(),
        ExpressionKind::Binding(VariablePattern::Variable(name)) => name.as_str().to_string(),
        ExpressionKind::Binding(VariablePattern::Discard) => "_".into(),
        ExpressionKind::Unary { left, operator } => {
            let name = match operator.kind {
                ast::UnaryOperatorKind::Negative => "neg",
                ast::UnaryOperatorKind::Not => "not",
            };
            format!("({name} {})", s(*left))
        }
        ExpressionKind::Binary {
            left,
            operator,
            right,
        } => format!("({} {} {})", operator.kind.as_str(), s(*left), s(*right)),
        ExpressionKind::Ref { left, mutable } => {
            format!("({} {})", if *mutable { "refmut" } else { "ref" }, s(*left))
        }
        ExpressionKind::Deref(inner) => format!("(deref {})", s(*inner)),
        ExpressionKind::Range {
            start,
            end,
            inclusive,
        } => format!(
            "({} {} {})",
            if *inclusive { "..=" } else { ".." },
            opt(*start),
            opt(*end)
        ),
        ExpressionKind::Index { target, index } => format!("(idx {} {})", s(*target), s(*index)),
        ExpressionKind::Field { target, name } => format!("(. {} {})", s(*target), name.as_str()),
        ExpressionKind::Try(inner) => format!("(? {})", s(*inner)),
        ExpressionKind::Copy(inner) => format!("(copy {})", s(*inner)),
        ExpressionKind::Call { name, args, callee } => {
            let mut parts = vec!["call".to_string(), name.as_str().to_string()];
            if let Some(callee) = callee {
                parts.push(s(*callee));
            }
            for arg in args.iter() {
                let value = s(arg.value);
                match &arg.name {
                    Some(name) => parts.push(format!("{}:{value}", name.as_str())),
                    None => parts.push(value),
                }
            }
            format!("({})", parts.join(" "))
        }
        other => format!("{other:?}"),
    }
}

impl<'src, 'a> HasCursor<'src, 'a> for Host<'src, 'a> {
    fn cursor(&mut self) -> &mut Cursor<'src, 'a, Fault> {
        &mut self.cur
    }

    fn depth(&mut self) -> &mut Depth {
        &mut self.depth
    }
}

/// Result of [`run`]: what the production returned, the faults it recorded, the tokens it left.
pub struct Run<R> {
    pub result: R,
    pub faults: Vec<Fault>,
    pub left: String,
}

pub fn run<R>(src: &str, f: impl FnOnce(&mut Host) -> R) -> Run<R> {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let (result, left) = {
        let cur = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        let mut host = Host {
            cur,
            depth: Depth::new(),
            exprs: IdArena::new(),
        };
        let result = f(&mut host);
        let mut left = vec![];
        while !host.cur.at_endfile() {
            left.push(host.cur.bump().kind.to_string());
        }
        (result, left.join(" "))
    };

    Run {
        result,
        faults,
        left,
    }
}
