//! Shared helpers for parser tests that look at whole statements.

use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::{
    BinaryOperatorKind, Crate, DeclareKind, ExpressionId, ExpressionKind, FaultKind, GlobalContext,
    PackageId, StatementKind, TypeModifier, TypeNode,
};
use tokenizer::token::Literal;

use crate::parse;

/// Comparable expression: only what statement tests need on the right-hand side.
#[derive(Debug, PartialEq)]
pub(crate) enum Expr {
    Lit(Literal),
    Var(String),
    Bin(BinaryOperatorKind, Box<Expr>, Box<Expr>),
    Call {
        name: String,
        /// `(label, value)` per argument, in source order
        args: Vec<(Option<String>, Expr)>,
    },
    /// a kind without a shape here (fails any comparison on purpose)
    Other(String),
}

pub(crate) fn int(value: u64) -> Expr {
    Expr::Lit(Literal::Uint(value))
}
pub(crate) fn var(name: &str) -> Expr {
    Expr::Var(name.to_string())
}
pub(crate) fn bin(op: BinaryOperatorKind, left: Expr, right: Expr) -> Expr {
    Expr::Bin(op, Box::new(left), Box::new(right))
}

/// Comparable statement.
#[derive(Debug, PartialEq)]
pub(crate) enum Stmt {
    Declare {
        /// `None` is the discard pattern `_`
        name: Option<String>,
        ty: Option<TypeNode>,
        modifier: TypeModifier,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    Return(Option<Expr>),
    Expression(Expr),
    Other(String),
}

pub(crate) struct Parsed {
    pub statements: Vec<Stmt>,
    pub faults: Vec<FaultKind>,
}

pub(crate) fn parse_source(src: &str) -> Parsed {
    let mut context = GlobalContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();

    let file = parse(
        src.as_bytes(),
        FileId::ERROR,
        PackageId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .unwrap_or_else(|fault| panic!("parse failed for {src:?}: {fault:?}"));

    let krate = context.root_crate();
    Parsed {
        statements: file
            .items
            .iter()
            .map(|id| stmt(krate, krate.statements.get(*id).unwrap()))
            .collect(),
        faults: krate.faults.iter().map(|f| f.kind.clone()).collect(),
    }
}

/// Parse `src`, require no faults and exactly one statement.
pub(crate) fn single(src: &str) -> Stmt {
    let mut parsed = parse_source(src);
    assert!(
        parsed.faults.is_empty(),
        "unexpected faults for {src:?}: {:?}",
        parsed.faults
    );
    assert_eq!(parsed.statements.len(), 1, "statement count for {src:?}");
    parsed.statements.remove(0)
}

pub(crate) fn assert_stmt(src: &str, expected: Stmt) {
    assert_eq!(single(src), expected, "source: {src:?}");
}

pub(crate) fn faults(src: &str) -> Vec<FaultKind> {
    let parsed = parse_source(src);
    assert!(!parsed.faults.is_empty(), "expected a fault for {src:?}");
    parsed.faults
}

fn stmt(krate: &Crate, statement: &ast::Statement) -> Stmt {
    match &statement.kind {
        StatementKind::Declare(declare) => Stmt::Declare {
            name: match &declare.pattern.kind {
                DeclareKind::Discard => None,
                DeclareKind::Variable(ident) => Some(ident.str.to_string()),
                DeclareKind::Tuple(_) => unreachable!("the old parser has no tuple patterns"),
            },
            ty: declare.pattern.ty.clone(),
            modifier: declare.pattern.modifier,
            value: expr(krate, declare.right),
        },
        StatementKind::Assign { left, right } => Stmt::Assign {
            target: expr(krate, *left),
            value: expr(krate, *right),
        },
        StatementKind::Return { value } => Stmt::Return(value.map(|id| expr(krate, id))),
        StatementKind::Expression { value, .. } => Stmt::Expression(expr(krate, *value)),
        other => Stmt::Other(format!("{other:?}")),
    }
}

fn expr(krate: &Crate, id: ExpressionId) -> Expr {
    match &krate.expressions.get(id).unwrap().kind {
        ExpressionKind::Literal(literal) => Expr::Lit(literal.clone()),
        ExpressionKind::Binding(ast::VariablePattern::Variable(name)) => {
            Expr::Var(name.str.to_string())
        }
        ExpressionKind::Binary {
            left,
            operator,
            right,
        } => Expr::Bin(
            operator.kind,
            Box::new(expr(krate, *left)),
            Box::new(expr(krate, *right)),
        ),
        ExpressionKind::Call {
            name,
            args,
            callee: None,
        } => Expr::Call {
            name: name.str.to_string(),
            args: args
                .iter()
                .map(|arg| {
                    (
                        arg.name.as_ref().map(|n| n.str.to_string()),
                        expr(krate, arg.value),
                    )
                })
                .collect(),
        },
        other => Expr::Other(format!("{other:?}")),
    }
}

/// Like [`parse_source`] but gives up after `limit`, for inputs that may loop forever.
/// A timed out parse leaves its thread running until the test process exits.
pub(crate) fn parse_source_within(src: &str, limit: std::time::Duration) -> Option<Parsed> {
    let (tx, rx) = std::sync::mpsc::channel();
    let src = src.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(parse_source(&src));
    });

    rx.recv_timeout(limit).ok()
}
