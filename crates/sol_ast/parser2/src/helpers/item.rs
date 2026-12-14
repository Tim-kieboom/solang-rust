//! Items at the top level of a file (GRAMMAR 2): the dispatch, the item list, and what is not supported yet.

use ast::{FaultKind, Import, StatementId};
use tokenizer::token::keyword::Keyword;

use super::declaration::{enum_declaration, struct_declaration, union_declaration};
use super::function::{FunctionScope, function, method, method_block};
use super::import::import;
use super::statement::{DeclareScope, declare};
use crate::{
    Abort, AbortResult, Progress, Scope, StatementHost, StatementStart, fault_here, recover_item,
    statement_start,
};
use tokenizer::Cursor;

/// Records "`what` is not supported yet" at the current token and returns the `Abort`. Nothing is consumed;
/// the recovery of the caller skips the construct.
pub fn unsupported(cursor: &mut Cursor<'_, '_, ast::Fault>, what: &str) -> Abort {
    fault_here(cursor, ast::FaultKind::Unsupported(what.into()))
}

/// What an item adds to the file: statements (functions, globals), or imports (which are not statements).
#[derive(Debug, Clone, Default)]
pub struct Items {
    pub statements: Vec<StatementId>,
    pub imports: Vec<Import>,
}

/// One item. A method block gives several statements, an `import` gives one import per path.
pub fn item<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Items> {
    let statements = |statements: Vec<StatementId>| Items {
        statements,
        imports: vec![],
    };

    match statement_start(parser.cursor()) {
        StatementStart::Function => Ok(statements(vec![function(parser, FunctionScope::File)?])),
        StatementStart::Method => Ok(statements(vec![method(parser)?])),
        StatementStart::MethodBlock => Ok(statements(method_block(parser)?)),
        StatementStart::Declare => Ok(statements(vec![declare(parser, DeclareScope::Global)?])),
        StatementStart::Keyword(Keyword::Import) => Ok(Items {
            statements: vec![],
            imports: import(parser)?,
        }),
        StatementStart::Cast => Err(unsupported(parser.cursor(), "a type cast")),
        StatementStart::Keyword(Keyword::Struct) => Ok(statements(struct_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Union) => Ok(statements(union_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Enum) => Ok(statements(enum_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Trait) => Err(unsupported(parser.cursor(), "`trait`")),
        StatementStart::Keyword(_) | StatementStart::Expression => {
            Err(fault_here(parser.cursor(), FaultKind::ExpectedItem))
        }
    }
}

/// Items up to the end of the file. An item that fails is recovered from (the next line starts the next
/// item), so one fault does not hide the next item and the list always ends.
pub fn item_list<'source, 'sinks, P: StatementHost<'source, 'sinks>>(parser: &mut P) -> Items {
    let mut all = Items::default();
    let mut progress = Progress::new(parser.cursor());
    while !parser.cursor().at_endfile() {
        let start = parser.cursor().position();
        match item(parser) {
            Ok(items) => {
                all.statements.extend(items.statements);
                all.imports.extend(items.imports);
            }
            // every line start at the top level begins an item
            Err(Abort) => recover_item(parser.cursor(), Scope::File, start, |_| true),
        }

        progress.ensure(parser.cursor());
    }

    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasCursor;
    use crate::helpers::testing::{Run, run};

    struct Outcome {
        shown: Vec<String>,
        faults: Vec<String>,
        left: String,
    }

    /// Parses a whole file with [`item_list`].
    fn parse_file(source: &str) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            let ids = item_list(parser).statements;
            ids.iter()
                .map(|id| parser.show_statement(*id))
                .collect::<Vec<_>>()
        });
        Outcome {
            shown: result,
            faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
            left,
        }
    }

    fn ok_file(source: &str) -> Vec<String> {
        let outcome = parse_file(source);
        assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
        assert_eq!(outcome.left, "", "{source}");
        outcome.shown
    }

    #[test]
    fn a_file_of_items() {
        let items = ok_file(
            "add(a int, b int) int => a + b\n\
             const MAX u8 := 10\n\
             pub const NAME := 1\n\
             Data::value(&this) int => 1\n\
             Data::{\n set(&mut this, v int) { }\n reset(&mut this) { }\n}\n\
             main() { x := add(1, 2) }\n",
        );

        assert_eq!(items.len(), 7);
        assert_eq!(items[0], "(fn mut add(a:int, b:int) int {(expr (+ a b))})");
        assert_eq!(items[1], "(declare const MAX:u8 10)");
        assert_eq!(items[2], "(declare pub const NAME 1)");
        assert_eq!(items[3], "(fn mut Data::value(&this) int {(expr 1)})");
        assert_eq!(items[4], "(fn mut Data::set(&mut this, v:int) none {})");
        assert_eq!(items[5], "(fn mut Data::reset(&mut this) none {})");
        assert_eq!(
            items[6],
            "(fn mut main() none {(declare x (call add 1 2))})"
        );
    }

    #[test]
    fn empty_files_and_blank_lines() {
        assert!(ok_file("").is_empty());
        assert!(ok_file("\n\n  \n// comment\n").is_empty());
        assert_eq!(ok_file("\n\nf() {}\n\n\ng() {}\n\n").len(), 2);
    }

    #[test]
    fn several_items_on_one_line_need_a_semicolon() {
        assert_eq!(ok_file("f() {}; g() {}").len(), 2);
        let outcome = parse_file("f() {} g() {}");
        assert_eq!(outcome.faults.len(), 1);
    }

    #[test]
    fn globals_that_are_not_const_are_faults() {
        let outcome = parse_file("mut g := 1\nf() {}");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("cannot be `mut`"));
        assert_eq!(outcome.shown, ["(fn mut f() none {})"]);

        let outcome = parse_file("g := 1\nf() {}");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("must be `const`"));
        assert_eq!(outcome.shown, ["(fn mut f() none {})"]);
    }

    #[test]
    fn unsupported_items_are_one_fault_and_the_next_item_still_parses() {
        for (source, what) in [
            ("trait T { }", "`trait`"),
            ("Data::This.(x int) => 1", "cast"),
        ] {
            let outcome = parse_file(&format!("{source}\nf() {{}}"));
            assert_eq!(outcome.faults.len(), 1, "{source}: {:?}", outcome.faults);
            assert!(
                outcome.faults[0].contains(what),
                "{source}: {:?}",
                outcome.faults
            );
            assert!(outcome.faults[0].contains("not supported yet"), "{source}");
            assert_eq!(outcome.shown, ["(fn mut f() none {})"], "{source}");
            assert_eq!(outcome.left, "");
        }
    }

    #[test]
    fn a_statement_at_the_top_level_is_a_fault() {
        for source in ["a + b", "return 1", "x = 1", "if x { }"] {
            let outcome = parse_file(&format!("{source}\nf() {{}}"));
            assert_eq!(outcome.faults.len(), 1, "{source}: {:?}", outcome.faults);
            assert!(
                outcome.faults[0].contains("expected an item"),
                "{source}: {:?}",
                outcome.faults
            );
            assert_eq!(outcome.shown, ["(fn mut f() none {})"], "{source}");
        }
    }

    #[test]
    fn a_fault_inside_an_item_does_not_hide_the_next_item() {
        let outcome =
            parse_file("add(a int) int => a b\nsub() {}\nmul(a int,, b int) {}\ndiv() {}");
        // `add`: junk after the body. `mul`: an empty parameter slot, `mul` itself is kept
        assert_eq!(outcome.faults.len(), 2, "{:?}", outcome.faults);
        assert_eq!(
            outcome.shown,
            [
                "(fn mut sub() none {})",
                "(fn mut mul(a:int, b:int) none {})",
                "(fn mut div() none {})"
            ]
        );
        assert_eq!(outcome.left, "");
    }

    #[test]
    fn faults_in_a_body_do_not_hide_the_following_items() {
        let outcome = parse_file("f() {\n a := \n b := 1 2\n}\ng() {}");
        assert!(outcome.faults.len() >= 1);
        assert!(
            outcome.shown.contains(&"(fn mut g() none {})".to_string()),
            "{:?}",
            outcome.shown
        );
    }

    #[test]
    fn item_lists_always_end() {
        for source in [
            "} ) ] ( {",
            "a\nb\nc",
            ")))\n}}}",
            "(((",
            ";;;;",
            "pub pub pub",
            "struct struct",
            "struct S(",
            "struct S(a int",
            "struct S<",
            "union U(A(",
            "union U(R{a",
            "enum E as (",
            "enum E(A =",
            "struct S(a int)::{",
            "f(",
            "f() {",
            "Data::{",
            "Data::{ a(",
            "const",
            "const x",
            "const x :=",
            "x := := 1",
            "f<",
            "f<T>(",
        ] {
            let outcome = parse_file(source);
            assert_eq!(outcome.left, "", "{source}");
        }
    }

    #[test]
    fn every_prefix_of_a_file_terminates() {
        let source = "pub(crate) const add<T: A>(a T = 1) T where T: B { x := 1\n return a }\nconst MAX u8 := 10\nData::{\n value(&this) int => 1\n}\nstruct S(a int)\n";
        for end in 0..=source.len() {
            let _ = parse_file(&source[..end]);
        }
    }

    #[test]
    fn unsupported_records_one_fault_and_consumes_nothing() {
        let Run { faults, left, .. } = run("struct S", |parser| {
            let _ = unsupported(parser.cursor(), "`struct`");
        });
        assert_eq!(faults.len(), 1);
        assert_eq!(left, "struct S");
    }
}
