//! Types (GRAMMAR section 3). One production per rule, all recursive entry points go through `nested`.

use ast::{ArrayKind, FaultKind, TupleField, TypeNode};
use tokenizer::token::{Ident, Literal, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::collections::array::Arr;

use crate::{
    Abort, AbortResult, HasCursor, Report,
    helpers::expect::{expect_symbol, fault_here},
    list,
};

/// Whether `kind` can start a type. Used by productions where a type is optional (`a int := 1`).
pub fn starts_type(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::InternalType(_)
            | TokenKind::Symbol(
                Symbol::And
                    | Symbol::LogicalAnd
                    | Symbol::Mul
                    | Symbol::Pow
                    | Symbol::RoundOpen
                    | Symbol::SquareOpen
            )
    )
}

/// Parses one type. Records one fault and returns `Abort` when there is none.
///
/// Spacing inside type arguments is free (`Map< str, int >`): in type position there is no comparison.
/// The closing `>>` of nested arguments is split by the cursor.
pub fn ty<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<TypeNode> {
    parser.nested(parse_type)
}

fn parse_type<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<TypeNode> {
    match parser.cursor().kind().clone() {
        TokenKind::InternalType(internal) => {
            parser.cursor().bump();
            Ok(TypeNode::Internal(internal))
        }
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            named(parser, ident)
        }
        TokenKind::Symbol(Symbol::And) => {
            parser.cursor().bump();
            Ok(reference(parser, false)?)
        }
        // `&&T` lexes as one token: a reference to a reference
        TokenKind::Symbol(Symbol::LogicalAnd) => {
            parser.cursor().bump();
            let inner = reference(parser, false)?;
            Ok(TypeNode::Ref {
                mutable: false,
                inner: Box::new(inner),
            })
        }
        TokenKind::Symbol(Symbol::Mul) => {
            parser.cursor().bump();
            Ok(TypeNode::Pointer(Box::new(ty(parser)?)))
        }
        // `**T` lexes as one token: a pointer to a pointer
        TokenKind::Symbol(Symbol::Pow) => {
            parser.cursor().bump();
            let inner = TypeNode::Pointer(Box::new(ty(parser)?));
            Ok(TypeNode::Pointer(Box::new(inner)))
        }
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::SquareOpen) => array(parser),
        _ => {
            let span = parser.cursor().span();
            Err(parser
                .cursor()
                .faults_mut()
                .error(FaultKind::ExpectedType, span))
        }
    }
}

/// After `&`: `[mut] T`.
fn reference<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
    _unused: bool,
) -> AbortResult<TypeNode> {
    let mutable = parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut));
    let inner = Box::new(ty(parser)?);
    Ok(TypeNode::Ref { mutable, inner })
}

/// After the name: `Name` or `Name<args>`.
fn named<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P, name: Ident) -> AbortResult<TypeNode> {
    if !parser.cursor().at_symbol(Symbol::Lesser) {
        return Ok(TypeNode::Custom(name.str));
    }

    let args = type_arguments(parser)?;
    Ok(TypeNode::Generic { name: name.str, args })
}

/// `<type, type, ...>`, at the `<`. At least one type.
pub fn type_arguments<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<Arr<TypeNode>> {
    let args_span = parser.cursor().span();
    let args = list(parser, Symbol::Lesser, Symbol::Greater, ty)?;
    if args.is_empty() {
        let kind = FaultKind::EmptyTypeArguments;
        return Err(parser.cursor().faults_mut().error(kind, args_span));
    }

    Ok(Arr::from_vec(args))
}

enum TupleItem {
    Plain(TypeNode),
    Named(TupleField),
}

/// `(int, str)` or `(id int, name str)`. All items are named or none is.
fn tuple<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<TypeNode> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, tuple_item)?;
    if items.is_empty() {
        // there is no spelling `()`, the unit type is `none`
        let kind = FaultKind::UnitIsNotAType;
        return Err(parser.cursor().faults_mut().error(kind, open_span));
    }

    let named_count = items
        .iter()
        .filter(|item| matches!(item, TupleItem::Named(_)))
        .count();
    if named_count != 0 && named_count != items.len() {
        let kind = FaultKind::MixedTupleTypeNames;
        return Err(parser.cursor().faults_mut().error(kind, open_span));
    }

    if named_count == 0 {
        let types = items.into_iter().filter_map(|item| match item {
            TupleItem::Plain(ty) => Some(ty),
            TupleItem::Named(_) => None,
        });
        return Ok(TypeNode::Tuple(Arr::from_vec(types.collect())));
    }

    let fields = items.into_iter().filter_map(|item| match item {
        TupleItem::Named(field) => Some(field),
        TupleItem::Plain(_) => None,
    });
    Ok(TypeNode::NamedTuple(Arr::from_vec(fields.collect())))
}

/// `type` or `IDENT type`: an identifier directly followed by something that starts a type is a name.
fn tuple_item<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<TupleItem> {
    let cursor = parser.cursor();
    let is_named = matches!(cursor.kind(), TokenKind::Ident(_)) && starts_type(&cursor.nth(1).kind);
    if !is_named {
        return Ok(TupleItem::Plain(ty(parser)?));
    }

    let TokenKind::Ident(name) = parser.cursor().bump().kind else {
        return Err(Abort);
    };
    let ty = ty(parser)?;
    Ok(TupleItem::Named(TupleField { name, ty }))
}

/// `[3]T`, `[_]T`, `[]T`, `[&]T`, `[&mut]T`, `[dyn]T`
fn array<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<TypeNode> {
    parser.cursor().bump(); // `[`
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Symbol(Symbol::SquareClose) => ArrayKind::NoLen,
        TokenKind::Literal(Literal::Uint(len)) => {
            parser.cursor().bump();
            ArrayKind::Fixed(len)
        }
        TokenKind::Ident(ident) if &*ident.str == "_" => {
            parser.cursor().bump();
            ArrayKind::Inferred
        }
        TokenKind::Ident(ident) if &*ident.str == "dyn" => {
            parser.cursor().bump();
            ArrayKind::Dynamic
        }
        TokenKind::Symbol(Symbol::And) => {
            parser.cursor().bump();
            if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
                ArrayKind::MutRefSlice
            } else {
                ArrayKind::RefSlice
            }
        }
        _ => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedArrayLength));
        }
    };

    expect_symbol(parser.cursor(), Symbol::SquareClose)?;
    let element = Box::new(ty(parser)?);
    Ok(TypeNode::Array { kind, element })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::testing::{Run, run};

    /// Compact text for a type, so a test can assert the whole tree in one line.
    fn show(ty: &TypeNode) -> String {
        match ty {
            TypeNode::Custom(name) => name.to_string(),
            TypeNode::Internal(internal) => internal.as_str().to_string(),
            TypeNode::Generic { name, args } => {
                let args: Vec<_> = args.iter().map(show).collect();
                format!("{}<{}>", &**name, args.join(","))
            }
            TypeNode::Ref { mutable, inner } => {
                format!("&{}{}", if *mutable { "mut " } else { "" }, show(inner))
            }
            TypeNode::Pointer(inner) => format!("*{}", show(inner)),
            TypeNode::Tuple(items) => {
                let items: Vec<_> = items.iter().map(show).collect();
                format!("({})", items.join(","))
            }
            TypeNode::NamedTuple(fields) => {
                let fields: Vec<_> = fields
                    .iter()
                    .map(|f| format!("{}:{}", f.name.as_str(), show(&f.ty)))
                    .collect();
                format!("({})", fields.join(","))
            }
            TypeNode::Array { kind, element } => {
                let kind = match kind {
                    ArrayKind::Fixed(n) => n.to_string(),
                    ArrayKind::Inferred => "_".into(),
                    ArrayKind::NoLen => "".into(),
                    ArrayKind::RefSlice => "&".into(),
                    ArrayKind::MutRefSlice => "&mut".into(),
                    ArrayKind::Dynamic => "dyn".into(),
                };
                format!("[{kind}]{}", show(element))
            }
        }
    }

    /// Parses `src` as a type, expecting no fault and nothing left over.
    fn parse(src: &str) -> String {
        let Run {
            result,
            faults,
            left,
        } = run(src, |p| ty(p));
        assert!(
            faults.is_empty(),
            "{src}: {:?}",
            faults
                .iter()
                .map(|f| f.kind.to_string())
                .collect::<Vec<_>>()
        );
        assert_eq!(left, "", "{src}");
        result
            .map(|t| show(&t))
            .unwrap_or_else(|_| "<abort>".into())
    }

    /// Parses `src` as a type, expecting exactly one fault.
    fn fails(src: &str) -> Run<AbortResult<TypeNode>> {
        let run = run(src, |p| ty(p));
        assert!(run.result.is_err(), "{src}");
        assert_eq!(
            run.faults.len(),
            1,
            "{src}: {:?}",
            run.faults
                .iter()
                .map(|f| f.kind.to_string())
                .collect::<Vec<_>>()
        );
        run
    }

    #[test]
    fn primitives_and_names() {
        assert_eq!(parse("int"), "int");
        assert_eq!(parse("u8"), "u8");
        assert_eq!(parse("none"), "none");
        assert_eq!(parse("Data"), "Data");
        assert_eq!(parse("This"), "This");
    }

    #[test]
    fn generics() {
        assert_eq!(parse("List<int>"), "List<int>");
        assert_eq!(parse("Map<str, int>"), "Map<str,int>");
        assert_eq!(parse("Map< str , int >"), "Map<str,int>");
        assert_eq!(parse("Map<\n str,\n int,\n>"), "Map<str,int>");
        assert_eq!(parse("Pair<int, List<str>>"), "Pair<int,List<str>>");
        assert_eq!(parse("Map<str, List<int>>"), "Map<str,List<int>>");
        assert_eq!(parse("A<B<C<int>>>"), "A<B<C<int>>>");
        assert_eq!(parse("A<B<C<D<int>>>>"), "A<B<C<D<int>>>>");
        assert_eq!(parse("A<B<int>, C<str>>"), "A<B<int>,C<str>>");
    }

    #[test]
    fn nested_generics_split_the_shift_token_and_leave_the_next_token() {
        let Run {
            result,
            left,
            faults,
        } = run("List<List<int>> := 1", |p| ty(p));
        assert!(faults.is_empty());
        assert_eq!(
            result.map(|t| show(&t)).unwrap_or_default(),
            "List<List<int>>"
        );
        assert_eq!(left, ":= 1");
    }

    #[test]
    fn references_and_pointers() {
        assert_eq!(parse("&int"), "&int");
        assert_eq!(parse("&mut int"), "&mut int");
        assert_eq!(parse("&&int"), "&&int");
        assert_eq!(parse("& & mut int"), "&&mut int");
        assert_eq!(parse("&List<int>"), "&List<int>");
        assert_eq!(parse("*int"), "*int");
        assert_eq!(parse("**int"), "**int");
        assert_eq!(parse("*&int"), "*&int");
    }

    #[test]
    fn tuples() {
        assert_eq!(parse("(int)"), "(int)");
        assert_eq!(parse("(int, str)"), "(int,str)");
        assert_eq!(parse("(int, str,)"), "(int,str)");
        assert_eq!(parse("(int, (str, bool))"), "(int,(str,bool))");
        assert_eq!(parse("(List<int>, &str)"), "(List<int>,&str)");
        assert_eq!(parse("(\n int,\n str,\n)"), "(int,str)");
    }

    #[test]
    fn named_tuples() {
        assert_eq!(parse("(id int, name str)"), "(id:int,name:str)");
        assert_eq!(parse("(a &int, b List<int>)"), "(a:&int,b:List<int>)");
        assert_eq!(parse("(p (int, int), q [3]int)"), "(p:(int,int),q:[3]int)");
    }

    #[test]
    fn a_type_name_before_generics_is_not_a_field_name() {
        // `Foo<int>`: the ident is followed by `<`, which does not start a type
        assert_eq!(parse("(Foo<int>, Bar)"), "(Foo<int>,Bar)");
    }

    #[test]
    fn arrays() {
        assert_eq!(parse("[3]int"), "[3]int");
        assert_eq!(parse("[_]int"), "[_]int");
        assert_eq!(parse("[]int"), "[]int");
        assert_eq!(parse("[&]int"), "[&]int");
        assert_eq!(parse("[&mut]int"), "[&mut]int");
        assert_eq!(parse("[dyn]int"), "[dyn]int");
        assert_eq!(parse("[2][3]int"), "[2][3]int");
        assert_eq!(parse("[dyn]List<[3]int>"), "[dyn]List<[3]int>");
        assert_eq!(parse("&[&]int"), "&[&]int");
        assert_eq!(parse("[3] int"), "[3]int");
    }

    #[test]
    fn a_type_stops_where_the_type_ends() {
        let Run { left, .. } = run("int := 1", |p| ty(p));
        assert_eq!(left, ":= 1");
        let Run { left, .. } = run("[3]int := 1", |p| ty(p));
        assert_eq!(left, ":= 1");
        let Run { left, .. } = run("&mut List<int> { }", |p| ty(p));
        assert_eq!(left, "{ }");
    }

    #[test]
    fn no_type_is_one_fault_and_consumes_nothing() {
        let r = fails("1");
        assert_eq!(r.left, "1");
        let r = fails(":=");
        assert_eq!(r.left, ":=");
        let r = fails("");
        assert_eq!(r.left, "");
        assert!(matches!(r.faults[0].kind, FaultKind::ExpectedType));
    }

    #[test]
    fn a_trailing_comma_in_type_arguments_is_fine() {
        assert_eq!(parse("Map<str, >"), "Map<str>");
    }

    #[test]
    fn broken_types_are_one_fault() {
        fails("()");
        fails("List<>");
        fails("List<int");
        fails("(int, id str)"); // mixed named and unnamed
        fails("[3 := 1"); // unclosed
        fails("[x]int");
        fails("[3]"); // no element
        fails("&");
        fails("*");
    }

    #[test]
    fn a_bad_generic_argument_does_not_lose_the_rest() {
        // `1` is not a type; the list recovers at `>` and `List<..>` is then an empty-args fault: still one
        // fault for the bad argument plus the empty list is reported once
        let run = run("List<1> := 1", |p| ty(p));
        assert!(run.faults.len() >= 1);
        assert_eq!(run.left, ":= 1");
    }

    #[test]
    fn deep_nesting_is_a_fault_not_a_stack_overflow() {
        let src = format!("{}int", "&".repeat(10_000));
        let deep = run(&src, |p| ty(p));
        assert!(deep.result.is_err());
        assert_eq!(deep.faults.len(), 1);
        assert!(deep.faults[0].kind.to_string().contains("too deeply"));

        let src = format!("{}int{}", "List<".repeat(10_000), ">".repeat(10_000));
        let deep = crate::helpers::testing::run(&src, |p| ty(p));
        assert!(deep.result.is_err());
        assert!(
            deep.faults
                .iter()
                .any(|f| f.kind.to_string().contains("too deeply"))
        );
    }

    #[test]
    fn depth_is_restored_after_a_type() {
        let run = run("(int, [3]List<int>)", |p| {
            let result = ty(p);
            (result.is_ok(), p.depth().level())
        });
        assert_eq!(run.result, (true, 0));
    }

    #[test]
    fn starts_type_matches_what_a_type_can_begin_with() {
        let kinds = |src: &str| run(src, |p| starts_type(p.cursor().kind())).result;
        for src in ["int", "Data", "&x", "&&x", "*x", "**x", "(a)", "[3]int"] {
            assert!(kinds(src), "{src}");
        }
        for src in [":=", "1", "{", ")", ",", "mut", "."] {
            assert!(!kinds(src), "{src}");
        }
    }

    #[test]
    fn every_prefix_of_a_type_terminates() {
        let src = "Map<str, List<[3]&mut (id int, tags [dyn]Tag)>>";
        for end in 0..=src.len() {
            let _ = run(&src[..end], |p| ty(p));
        }
    }
}
