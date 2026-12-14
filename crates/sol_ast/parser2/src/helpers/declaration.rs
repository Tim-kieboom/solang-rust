//! `struct`, `union` and `enum` (GRAMMAR 2.6 - 2.8), with their optional method block (`)::{ ... }`).
//!
//! Each parser returns the declaration statement followed by the methods of its block.

use ast::{
    EnumDeclaration, EnumVariant, FaultKind, Spanned, StatementId, StatementKind,
    StructDeclaration, StructField, TraitDeclaration, TraitMethod, TupleField, TypeNode,
    UnionDeclaration, UnionVariant, VariantKind, Visibility,
};
use std::sync::Arc;

use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, Progress, Scope, StatementHost, expect_ident, expect_symbol, expression,
    fault_here, finish_statement, function_modifier, generics_definition,
    helpers::function::{signature_rest, span_since},
    helpers::statement::{arrow_body, block},
    list, method_block_body, recover_item, ty, visibility, visibility_restriction,
};

/// `[vis] struct Name [<generics>] ( fields ) [:: { methods }]`, at `pub` or `struct`.
pub fn struct_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `struct`
    let name = expect_ident(parser.cursor())?;
    let generics = generics_definition(parser)?;
    let fields = list(parser, Symbol::RoundOpen, Symbol::RoundClose, struct_field)?;

    // methods of a generic struct are methods of `Name<T, U>`
    let receiver = if generics.is_empty() {
        TypeNode::Custom(name.str.clone())
    } else {
        TypeNode::Generic {
            name: name.str.clone(),
            args: Arr::from_vec(
                generics
                    .iter()
                    .map(|generic| TypeNode::Custom(generic.name.str.clone()))
                    .collect(),
            ),
        }
    };

    let kind = StatementKind::Struct(StructDeclaration {
        visibility,
        name,
        generics: Arr::from_vec(generics),
        fields: Arr::from_vec(fields),
    });
    finish_declaration(parser, start, kind, &receiver)
}

/// `[vis] [mut(crate) | mut(super)] name type [= default]`
fn struct_field<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StructField> {
    let visibility = visibility(parser.cursor())?;
    let write_visibility = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
        match visibility_restriction(parser.cursor())? {
            Some(restriction) => restriction,
            None => {
                return Err(fault_here(
                    parser.cursor(),
                    FaultKind::ExpectedWriteVisibility,
                ));
            }
        }
    } else {
        Visibility::Private
    };

    let name = expect_ident(parser.cursor())?;
    let ty = ty(parser)?;
    let default = if parser.cursor().eat_symbol(Symbol::Assign) {
        Some(expression(parser)?)
    } else {
        None
    };

    Ok(StructField {
        visibility,
        write_visibility,
        name,
        ty,
        default,
    })
}

/// `[vis] union Name ( variants ) [:: { methods }]`, at `pub` or `union`.
pub fn union_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `union`
    let name = expect_ident(parser.cursor())?;
    let variants = list(parser, Symbol::RoundOpen, Symbol::RoundClose, union_variant)?;

    let receiver = TypeNode::Custom(name.str.clone());
    let kind = StatementKind::Union(UnionDeclaration {
        visibility,
        name,
        variants: Arr::from_vec(variants),
    });
    finish_declaration(parser, start, kind, &receiver)
}

/// `Name`, `Name(types)` or `Name{field type, ...}`
fn union_variant<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<UnionVariant> {
    let name = expect_ident(parser.cursor())?;
    let cursor = parser.cursor();
    let kind = if cursor.endline_before() {
        VariantKind::Unit
    } else if cursor.at_symbol(Symbol::RoundOpen) {
        let types = list(parser, Symbol::RoundOpen, Symbol::RoundClose, ty)?;
        VariantKind::Tuple(Arr::from_vec(types))
    } else if cursor.at_symbol(Symbol::CurlyOpen) {
        let fields = list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
            let name: Ident = expect_ident(parser.cursor())?;
            let ty = ty(parser)?;
            Ok(TupleField { name, ty })
        })?;
        VariantKind::Named(Arr::from_vec(fields))
    } else {
        VariantKind::Unit
    };

    Ok(UnionVariant { name, kind })
}

/// `[vis] enum Name [as type] ( Variant [= value], ... ) [:: { methods }]`, at `pub` or `enum`.
pub fn enum_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `enum`
    let name = expect_ident(parser.cursor())?;
    let representation = if parser.cursor().eat(&TokenKind::Keyword(Keyword::As)) {
        Some(ty(parser)?)
    } else {
        None
    };

    let variants = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let name = expect_ident(parser.cursor())?;
        let value = if parser.cursor().eat_symbol(Symbol::Assign) {
            Some(expression(parser)?)
        } else {
            None
        };
        Ok(EnumVariant { name, value })
    })?;

    let receiver = TypeNode::Custom(name.str.clone());
    let kind = StatementKind::Enum(EnumDeclaration {
        visibility,
        name,
        representation,
        variants: Arr::from_vec(variants),
    });
    finish_declaration(parser, start, kind, &receiver)
}

/// The optional `::{ methods }`, the end of the item, and the statements: the declaration first.
fn finish_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
    kind: StatementKind,
    receiver: &TypeNode,
) -> AbortResult<Vec<StatementId>> {
    let cursor = parser.cursor();
    let methods = if !cursor.endline_before() && cursor.eat_symbol(Symbol::ColonColon) {
        method_block_body(parser, receiver)?
    } else {
        vec![]
    };

    finish_statement(parser.cursor())?;
    let span = match parser.cursor().prev_span() {
        Some(end) => start.combine(end),
        None => start,
    };

    let declaration = parser.alloc_statement(Spanned::new(kind, span));
    let mut statements = vec![declaration];
    statements.extend(methods);
    Ok(statements)
}

/// `[vis] trait Name { methods }`, at `pub` or `trait`. A method is a signature, optionally with a default
/// body; each one ends at a newline or `;`. A method that fails is skipped, the others are kept.
pub fn trait_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `trait`
    let name = expect_ident(parser.cursor())?;
    let receiver = TypeNode::Custom(name.str.clone());
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;

    let mut methods = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let position = cursor.position();
        match trait_method(parser, &receiver) {
            Ok(method) => methods.push(method),
            Err(Abort) => recover_item(parser.cursor(), Scope::Block, position, |_| true),
        }

        progress.ensure(parser.cursor());
    }

    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    let declaration = TraitDeclaration {
        visibility,
        name,
        methods: Arr::from_vec(methods),
    };
    Ok(vec![parser.alloc_statement(Spanned::new(
        StatementKind::Trait(declaration),
        span,
    ))])
}

/// `[vis] [mod] name [<generics>] ( [this,] params ) [type] [where ..] [body]`
fn trait_method<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<TraitMethod> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let name = expect_ident(parser.cursor())?;
    let mut signature = signature_rest(parser, visibility, modifier, name, Some(receiver.clone()))?;

    let cursor = parser.cursor();
    let body = if cursor.at_symbol(Symbol::CurlyOpen) {
        Some(block(parser)?)
    } else if cursor.at_symbol(Symbol::Arrow) {
        Some(arrow_body(parser)?)
    } else {
        None
    };

    finish_statement(parser.cursor())?;
    signature.span = span_since(parser, start);
    Ok(TraitMethod {
        signature: Arc::new(signature),
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::testing::{Run, run};

    struct Outcome {
        shown: Vec<String>,
        failed: bool,
        faults: Vec<String>,
        left: String,
    }

    /// Parses the declaration the source starts with (`struct`, `union` or `enum`, after optional `pub`).
    fn parse(source: &str) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            let declare = if source.contains("struct ") {
                struct_declaration(parser)
            } else if source.contains("union ") {
                union_declaration(parser)
            } else if source.contains("trait ") {
                trait_declaration(parser)
            } else {
                enum_declaration(parser)
            };
            declare.map(|ids| {
                ids.iter()
                    .map(|id| parser.show_statement(*id))
                    .collect::<Vec<_>>()
            })
        });
        Outcome {
            failed: result.is_err(),
            shown: result.unwrap_or_default(),
            faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
            left,
        }
    }

    fn ok(source: &str) -> Vec<String> {
        let outcome = parse(source);
        assert!(
            !outcome.failed && outcome.faults.is_empty(),
            "{source}: {:?}",
            outcome.faults
        );
        assert_eq!(outcome.left, "", "{source}");
        outcome.shown
    }

    fn fails(source: &str, needle: &str) {
        let outcome = parse(source);
        assert!(outcome.failed, "{source}: {:?}", outcome.shown);
        assert!(
            outcome.faults.iter().any(|fault| fault.contains(needle)),
            "{source}: {:?}",
            outcome.faults
        );
    }

    #[test]
    fn structs() {
        assert_eq!(ok("struct S()"), ["(struct S )"]);
        assert_eq!(ok("struct S(a int)"), ["(struct S a:int)"]);
        assert_eq!(ok("struct S(a int, b str)"), ["(struct S a:int b:str)"]);
        assert_eq!(ok("struct S(a int, b str,)"), ["(struct S a:int b:str)"]);
        assert_eq!(ok("pub struct S(a int)"), ["(struct pub S a:int)"]);
        assert_eq!(
            ok("pub(crate) struct S(a int)"),
            ["(struct pub(crate) S a:int)"]
        );
        assert_eq!(
            ok("struct S(\n a int,\n b str,\n)"),
            ["(struct S a:int b:str)"]
        );
        assert_eq!(
            ok("struct S(a List<int>, b &str, c (int, int))"),
            ["(struct S a:List<int> b:&str c:(int,int))"]
        );
    }

    #[test]
    fn struct_fields() {
        assert_eq!(
            ok(
                "struct Data(\n text str,\n mut(crate) value int = 1,\n pub condition bool = true,\n)"
            ),
            ["(struct Data text:str mut(crate) value:int=1 pub condition:bool=true)"]
        );
        assert_eq!(ok("struct S(pub a int)"), ["(struct S pub a:int)"]);
        assert_eq!(
            ok("struct S(pub(crate) a int)"),
            ["(struct S pub(crate) a:int)"]
        );
        assert_eq!(
            ok("struct S(mut(super) a int)"),
            ["(struct S mut(super) a:int)"]
        );
        assert_eq!(
            ok("struct S(pub(crate) mut(super) a int)"),
            ["(struct S pub(crate) mut(super) a:int)"]
        );
        assert_eq!(ok("struct S(a int = 1 + 2)"), ["(struct S a:int=(+ 1 2))"]);
    }

    #[test]
    fn struct_generics() {
        assert_eq!(ok("struct S<T>(a T)"), ["(struct S<T> a:T)"]);
        assert_eq!(
            ok("struct S<T, U: Clone + Debug>(a T, b U)"),
            ["(struct S<T,U:Clone+Debug> a:T b:U)"]
        );
    }

    #[test]
    fn struct_methods() {
        let shown =
            ok("struct Data(value int)::{\n value(&this) int => 1\n set(&mut this, v int) { }\n}");
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[0], "(struct Data value:int)");
        assert_eq!(shown[1], "(fn mut Data::value(&this) int {(expr 1)})");
        assert_eq!(shown[2], "(fn mut Data::set(&mut this, v:int) none {})");

        // the methods of a generic struct belong to `Name<T>`
        let shown = ok("struct List<T>(a T)::{ first(&this) T => 1 }");
        assert_eq!(shown[1], "(fn mut List<T>::first(&this) T {(expr 1)})");

        let shown = ok("struct S(a int)::{ }");
        assert_eq!(shown.len(), 1);
    }

    #[test]
    fn struct_errors() {
        fails("struct", "expected ident");
        fails("struct S", "expected");
        fails("struct (a int)", "expected ident");
        fails("struct S(a int", "expected");
        fails("struct S<>(a int)", "empty");
        fails("struct S(a int)::", "expected");
        fails("struct S(a int) b", "newline or `;`");
    }

    #[test]
    fn struct_field_errors_skip_the_field_only() {
        let outcome = parse("struct S(a, b int, c str)");
        assert_eq!(outcome.shown, ["(struct S b:int c:str)"]);
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);

        let outcome = parse("struct S(mut a int, b int)");
        assert_eq!(outcome.shown, ["(struct S b:int)"]);
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("`(crate)` or `(super)`"));
    }

    #[test]
    fn a_newline_before_the_closer_needs_a_trailing_comma() {
        let outcome = parse("struct S(a int\n)");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert_eq!(outcome.shown, ["(struct S a:int)"]);
    }

    #[test]
    fn unions() {
        assert_eq!(
            ok("union Shape(Empty, Circle(int,), Rect{w int, h int,})"),
            ["(union Shape Empty Circle(int) Rect{w:int,h:int})"]
        );
        assert_eq!(
            ok("union Shape(Empty, Circle(int), Rect{w int, h int})"),
            ["(union Shape Empty Circle(int) Rect{w:int,h:int})"]
        );
        assert_eq!(
            ok("union Shape(\n Circle(int),\n Rect{\n w int,\n h int,\n },\n)"),
            ["(union Shape Circle(int) Rect{w:int,h:int})"]
        );
        assert_eq!(ok("pub union U(A)"), ["(union pub U A)"]);
        assert_eq!(ok("union U()"), ["(union U )"]);
        assert_eq!(
            ok("union U(A(int, str), B())"),
            ["(union U A(int,str) B())"]
        );
        assert_eq!(
            ok("union Option(None, Some(List<int>))"),
            ["(union Option None Some(List<int>))"]
        );
    }

    #[test]
    fn union_methods() {
        let shown = ok("union Shape(Empty, Circle(int))::{\n area(&this) int => 0\n}");
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[1], "(fn mut Shape::area(&this) int {(expr 0)})");
    }

    #[test]
    fn union_errors() {
        // the example of the grammar: newline before `)` without a trailing comma
        let outcome = parse("union Shape(Circle(int\n))");
        assert!(!outcome.faults.is_empty());
        fails("union", "expected ident");
        fails("union U", "expected");
        fails("union U(A", "expected");
        fails("union U(A(int)", "expected");
    }

    #[test]
    fn a_bad_variant_is_skipped_and_the_rest_kept() {
        let outcome = parse("union U(A, 1, B(int))");
        assert_eq!(outcome.shown, ["(union U A B(int))"]);
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);

        // the broken field is skipped, the variant keeps the rest
        let outcome = parse("union U(R{a}, C)");
        assert_eq!(outcome.shown, ["(union U R{} C)"]);
        assert_eq!(outcome.faults.len(), 1);

        // an unclosed variant ends at the enclosing `)`: the variant is dropped, the union survives
        let outcome = parse("union U(R{w int)");
        assert_eq!(outcome.shown, ["(union U )"]);
        assert!(!outcome.faults.is_empty());

        // a broken method is skipped, the struct and the other methods survive
        let outcome = parse("struct S(a int)::{ f( }");
        assert_eq!(outcome.shown, ["(struct S a:int)"]);
        assert!(!outcome.faults.is_empty());
    }

    #[test]
    fn enums() {
        assert_eq!(
            ok("enum Color(Red, Green, Blue)"),
            ["(enum Color Red Green Blue)"]
        );
        assert_eq!(
            ok("enum Color as u8 (Red = 1, Green, Blue = 4)"),
            ["(enum Color as u8 Red=1 Green Blue=4)"]
        );
        assert_eq!(ok("pub enum E(A,)"), ["(enum pub E A)"]);
        assert_eq!(ok("enum E()"), ["(enum E )"]);
        assert_eq!(ok("enum E(\n A = 1,\n B = 2,\n)"), ["(enum E A=1 B=2)"]);
        assert_eq!(
            ok("enum E as i32 (A = 1 + 2)"),
            ["(enum E as i32 A=(+ 1 2))"]
        );
        assert_eq!(ok("enum E as i32 (A = -1)"), ["(enum E as i32 A=-1)"]);
    }

    #[test]
    fn enum_methods() {
        let shown = ok("enum Color(Red, Green)::{\n name(&this) str => 1\n}");
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[1], "(fn mut Color::name(&this) str {(expr 1)})");
    }

    #[test]
    fn enum_errors() {
        fails("enum", "expected ident");
        fails("enum E", "expected");
        fails("enum E as", "expected type");
        fails("enum E as u8", "expected");
        fails("enum E(A", "expected");
        let outcome = parse("enum E(A = , B)");
        assert_eq!(outcome.shown, ["(enum E B)"]);
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    }

    #[test]
    fn traits() {
        assert_eq!(ok("trait T {}"), ["(trait T [])"]);
        assert_eq!(ok("trait T { }"), ["(trait T [])"]);
        assert_eq!(ok("pub trait T { }"), ["(trait pub T [])"]);
        assert_eq!(
            ok("trait Shape {\n area(&this) int\n name(&this) str\n}"),
            ["(trait Shape [area(&this) int; name(&this) str])"]
        );
        assert_eq!(
            ok("trait T { make() T; clone(&this) T }"),
            ["(trait T [make() T; clone(&this) T])"]
        );
        assert_eq!(
            ok("trait T { scale(&this, by int, other int = 2) int }"),
            ["(trait T [scale(&this, by:int, other:int) int])"]
        );
    }

    #[test]
    fn trait_methods_can_have_default_bodies() {
        assert_eq!(
            ok("trait T {\n area(&this) int => 0\n name(&this) str { 1 }\n kind(&this) int\n}"),
            ["(trait T [area(&this) int {(expr 0)}; name(&this) str {(expr 1)}; kind(&this) int])"]
        );
    }

    #[test]
    fn trait_methods_can_be_generic() {
        assert_eq!(
            ok("trait T { map<U>(&this, f U) U }"),
            ["(trait T [map(&this, f:U) U])"]
        );
        assert_eq!(
            ok("trait T { map<U>(&this, f U) U where U: Clone }"),
            ["(trait T [map(&this, f:U) U])"]
        );
    }

    #[test]
    fn trait_errors() {
        fails("trait", "expected ident");
        fails("trait T", "expected");
        fails("trait T {", "expected");
        fails("trait T { a(&this) int", "expected");
        fails("trait T { } x", "newline or `;`");
        fails("trait { }", "expected ident");
    }

    #[test]
    fn a_bad_trait_method_is_skipped_and_the_rest_kept() {
        let outcome = parse("trait T {\n a(&this) int\n 1 + 2\n b(&this) int\n}");
        assert_eq!(outcome.shown, ["(trait T [a(&this) int; b(&this) int])"]);
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert_eq!(outcome.left, "");

        // two signatures on one line need a `;`
        let outcome = parse("trait T { a(&this) int b(&this) int }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    }

    #[test]
    fn every_prefix_terminates() {
        let sources = [
            "pub(crate) struct Data<T: A>(\n text str,\n pub mut(crate) value int = 1,\n)::{ value(&this) int => 1 }\n",
            "pub union Shape(Empty, Circle(int,), Rect{w int, h int,})::{ area(&this) => 1 }\n",
            "pub enum Color as u8 (Red = 1, Green)::{ name(&this) => 1 }\n",
            "pub trait Shape {\n area(&this) int => 0\n name<T>(&this, a T) str where T: A\n}\n",
        ];
        for source in sources {
            for end in 0..=source.len() {
                let _ = parse(&source[..end]);
            }
        }
    }
}
