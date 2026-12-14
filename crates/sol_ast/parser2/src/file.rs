//! The concrete parser for one file: owns the arenas and implements the host traits the helpers need, so the
//! helpers (expressions, statements, items) run on it unchanged. `parse_file` is the driver.

use ast::{
    Body, BodyId, CrateId, Expression, ExpressionId, ExpressionKind, Fault, File, Function,
    FunctionId, GlobalContext, Statement, StatementId,
};
use tokenizer::Cursor;
use utils::{
    collections::{array::Arr, id_arena::IdArena, shared_str::SharedStrFactory},
    span::{FileId, Span},
};

use crate::{AbortResult, Depth, ExpressionHost, HasCursor, StatementHost, item_list};

/// Parses one file into the arenas of crate `crate_id` and returns its items.
///
/// Parsing never stops at the first fault: every fault (lexer and parser) is appended to the faults of the
/// crate, and the items that did parse are returned. `Err` only when `crate_id` does not exist.
pub fn parse_file(
    source: &[u8],
    file: FileId,
    crate_id: CrateId,
    context: &mut GlobalContext,
    factory: &mut SharedStrFactory,
) -> ast::Result<File> {
    // the fields are borrowed separately: the cursor writes faults while the parser fills the arenas
    let ast::Crate {
        expressions,
        statements,
        functions,
        bodies,
        faults,
        ..
    } = context.get_crate_mut(crate_id)?;

    let mut parser = FileParser {
        cursor: Cursor::new(source, file, factory, faults),
        depth: Depth::new(),
        expressions,
        statements,
        functions,
        bodies,
    };

    let items = item_list(&mut parser);
    Ok(File {
        id: file,
        imports: Arr::from_vec(items.imports),
        items: Arr::from_vec(items.statements),
    })
}

/// The parser of one file. Its productions are in `primary.rs` and in the helpers.
pub struct FileParser<'source, 'sinks> {
    pub(crate) cursor: Cursor<'source, 'sinks, Fault>,
    pub(crate) depth: Depth,
    pub(crate) expressions: &'sinks mut IdArena<ExpressionId, Expression>,
    pub(crate) statements: &'sinks mut IdArena<StatementId, Statement>,
    pub(crate) functions: &'sinks mut IdArena<FunctionId, Function>,
    pub(crate) bodies: &'sinks mut IdArena<BodyId, Body>,
}

impl<'source, 'sinks> FileParser<'source, 'sinks> {
    /// The span from `start` to the end of the last consumed token.
    pub(crate) fn span_from(&self, start: Span) -> Span {
        match self.cursor.prev_span() {
            Some(end) => start.combine(end),
            None => start,
        }
    }

    pub(crate) fn alloc_kind(&mut self, kind: ExpressionKind, span: Span) -> ExpressionId {
        self.expressions.alloc(Expression::new(kind, span))
    }
}

impl<'source, 'sinks> HasCursor<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn cursor(&mut self) -> &mut Cursor<'source, 'sinks, Fault> {
        &mut self.cursor
    }

    fn depth(&mut self) -> &mut Depth {
        &mut self.depth
    }
}

impl<'source, 'sinks> ExpressionHost<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId {
        self.expressions.alloc(expression)
    }

    fn span_of(&mut self, id: ExpressionId) -> Span {
        self.expressions.force_get(id).span
    }

    fn primary(&mut self) -> AbortResult<ExpressionId> {
        self.primary_expression()
    }
}

impl<'source, 'sinks> StatementHost<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId {
        self.statements.alloc(statement)
    }

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId {
        self.bodies.alloc_new(|id| Body {
            id,
            span,
            statements: Arr::from_vec(statements),
        })
    }

    fn alloc_function(&mut self, function: Function) -> FunctionId {
        self.functions.alloc(function)
    }

    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind {
        self.expressions.force_get(id).kind.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ast::visualize::file_to_code;

    struct Parsed {
        code: String,
        faults: Vec<String>,
        items: usize,
    }

    fn parse(source: &str) -> Parsed {
        let mut context = GlobalContext::new();
        let crate_id = context.root();
        let mut factory = SharedStrFactory::new();
        let file = parse_file(
            source.as_bytes(),
            FileId::ERROR,
            crate_id,
            &mut context,
            &mut factory,
        )
        .unwrap_or_else(|fault| panic!("{source:?}: {fault:?}"));

        let krate = context.root_crate();
        Parsed {
            code: file_to_code(krate, &file),
            faults: krate
                .faults
                .iter()
                .map(|fault| fault.kind.to_string())
                .collect(),
            items: file.items.len(),
        }
    }

    /// No faults; the printed code of the file.
    fn ok(source: &str) -> String {
        let parsed = parse(source);
        assert!(parsed.faults.is_empty(), "{source:?}: {:?}", parsed.faults);
        parsed.code
    }

    fn faults_of(source: &str) -> Vec<String> {
        parse(source).faults
    }

    #[test]
    fn a_small_program_round_trips() {
        let code = ok("add(a int, b int) int => a + b\n\
             main() {\n x := if a > 1 { 2 } else { 3 }\n for i, el in list { x += el }\n}");
        assert_eq!(
            code,
            "add(a int, b int) int {\n    a + b\n}\n\
             main() none {\n    x := if a > 1 {\n        2\n    } else {\n        3\n    }\n    \
             for i, el in list {\n        x = x + el\n    }\n}"
        );
    }

    #[test]
    fn imports_go_to_the_file_not_to_the_items() {
        let mut context = GlobalContext::new();
        let crate_id = context.root();
        let mut factory = SharedStrFactory::new();
        let source = b"import crate.a\nimport (\n .net\n crate.b.{c, d}\n)\nf() {}";
        let file = parse_file(source, FileId::ERROR, crate_id, &mut context, &mut factory).unwrap();
        assert_eq!(file.imports.len(), 3);
        assert_eq!(file.items.len(), 1);
        assert!(context.root_crate().faults.is_empty());
    }

    #[test]
    fn the_file_keeps_its_id_and_has_no_imports() {
        let mut context = GlobalContext::new();
        let crate_id = context.root();
        let mut factory = SharedStrFactory::new();
        let file = parse_file(
            b"f() {}",
            FileId::ERROR,
            crate_id,
            &mut context,
            &mut factory,
        )
        .unwrap();
        assert_eq!(file.id, FileId::ERROR);
        assert_eq!(file.items.len(), 1);
        assert_eq!(file.imports.len(), 0);
    }

    #[test]
    fn an_unknown_crate_is_an_error() {
        let mut context = GlobalContext::new();
        let mut factory = SharedStrFactory::new();
        let result = parse_file(
            b"",
            FileId::ERROR,
            CrateId::ERROR,
            &mut context,
            &mut factory,
        );
        assert!(result.is_err());
    }

    #[test]
    fn empty_input_is_an_empty_file() {
        let parsed = parse("");
        assert_eq!(parsed.items, 0);
        assert!(parsed.faults.is_empty());
        assert_eq!(parse("\n // only a comment\n").items, 0);
    }

    #[test]
    fn leaves_become_expressions() {
        let body = |expression: &str| ok(&format!("f() => {expression}"));
        assert_eq!(body("1"), "f() none {\n    1\n}");
        assert_eq!(body("true"), "f() none {\n    true\n}");
        assert_eq!(body("(a + b) * c"), "f() none {\n    (a + b) * c\n}");
        assert_eq!(body("g(1, x: 2)"), "f() none {\n    g(1, x: 2)\n}");
        assert_eq!(body("this"), "f() none {\n    this\n}");
        assert_eq!(body("_"), "f() none {\n    _\n}");
        assert_eq!(
            body("{ a\n b }"),
            "f() none {\n    {\n        a\n        b\n    }\n}"
        );
    }

    #[test]
    fn if_else_chains() {
        ok("f() { if a { } }");
        ok("f() { if a { } else { } }");
        ok("f() { if a { } else if b { } else if c { } else { } }");
        ok("f() { x := if a { 1 } else { 2 }\n }");
        assert!(!faults_of("f() { if { } }").is_empty());
        assert!(!faults_of("f() { if a b := 1 }").is_empty());
        assert!(!faults_of("f() { if a { } else }").is_empty());
    }

    #[test]
    fn for_loops() {
        ok("f() { for { a := 1 } }");
        ok("f() { for running { b += 1 } }");
        ok("f() { for el in array { a := el } }");
        ok("f() { for i, el in array { index := i } }");
        ok("f() { for mut el in array { el += 1 } }");
        ok("f() { for _ in array { n += 1 } }");
        ok("f() { for (a, b) in pairs { } }");
        ok("f() { for i in 0..10 { } }");
        ok("f() { for a < b { } }");
        assert!(!faults_of("f() { for el in { } }").is_empty());
    }

    #[test]
    fn a_while_condition_is_not_mistaken_for_a_foreach() {
        let code = ok("f() { for a == b { } }");
        assert!(code.contains("for a == b"), "{code}");
        let code = ok("f() { for a { } }");
        assert!(code.contains("for a") && !code.contains(" in "), "{code}");
    }

    #[test]
    fn limit_is_a_fault_but_the_loop_still_parses() {
        // the block is the head here, not an endless loop
        let parsed = parse("f() { for { x } limit 100 { }\n y := 1 }");
        assert_eq!(parsed.faults.len(), 1, "{:?}", parsed.faults);
        assert!(parsed.faults[0].contains("limit"));
        assert!(parsed.code.contains("y := 1"));
    }

    #[test]
    fn a_block_in_front_of_the_body_is_the_head() {
        let code = ok("f() { for { x } { } }");
        assert!(code.contains("for {"), "{code}");
        // no head: an endless loop; the body is the first block
        let code = ok("f() { for { a := 1 }\n b := 2 }");
        assert!(code.contains("b := 2"), "{code}");
    }

    #[test]
    fn unsupported_primaries_are_one_fault_each() {
        for (source, needle) in [
            ("f() { x := [1, 2]\n }", "array literal"),
            ("f() { x := .(1, 2)\n }", "tuple literal"),
            ("f() { x := (1, 2)\n }", "`.(a, b)`"),
            ("f() { x := g<int>(1)\n }", "generic arguments"),
        ] {
            let faults = faults_of(source);
            assert_eq!(faults.len(), 1, "{source}: {faults:?}");
            assert!(faults[0].contains(needle), "{source}: {faults:?}");
        }
    }

    #[test]
    fn type_declarations_are_items_followed_by_their_methods() {
        let mut context = GlobalContext::new();
        let crate_id = context.root();
        let mut factory = SharedStrFactory::new();
        let source = b"struct S(a int)::{ f(&this) => 1 }\nunion U(A, B(int))\nenum E as u8 (X = 1, Y)\ng() {}";
        let file = parse_file(source, FileId::ERROR, crate_id, &mut context, &mut factory).unwrap();
        assert!(
            context.root_crate().faults.is_empty(),
            "{:?}",
            context.root_crate().faults
        );
        // struct, its method, union, enum, g
        assert_eq!(file.items.len(), 5);
    }

    #[test]
    fn type_declarations_print_back() {
        let code = ok(
            "pub struct Data(\n text str,\n mut(crate) value int = 1,\n)\nunion U(\n A,\n B(int),\n C{x int},\n)\nenum E as u8 (\n X = 1,\n Y,\n)",
        );
        assert_eq!(
            code,
            "pub struct Data(\n    text str,\n    mut(crate) value int = 1,\n)\nunion U(\n    A,\n    B(int),\n    C{x int},\n)\nenum E as u8 (\n    X = 1,\n    Y,\n)"
        );
    }

    #[test]
    fn traits_print_back() {
        let code = ok("pub trait Shape {\n area(&this) int\n name(&this) str => 1\n}");
        assert_eq!(
            code,
            "pub trait Shape {\n    area(&this) int\n    name(&this) str {\n        1\n    }\n}"
        );
        assert_eq!(ok("trait T {}"), "trait T {}");
    }

    #[test]
    fn cast_uses() {
        let body = |expression: &str| ok(&format!("f() => {expression}"));
        assert_eq!(body("int.('a')"), "f() none {\n    int.('a')\n}");
        assert_eq!(body("int.()"), "f() none {\n    int.()\n}");
        assert_eq!(body("Data.(x + 1)"), "f() none {\n    Data.(x + 1)\n}");
        assert_eq!(
            body("u8.(a) + u8.(b)"),
            "f() none {\n    u8.(a) + u8.(b)\n}"
        );
        ok("f() { x := int.('a')\n y := float.()\n }");
        ok("f() { g(int.(x), 2) }");
        // a cast is an operand: postfix applies
        ok("f() => int.(x).copy");
    }

    #[test]
    fn a_cast_use_needs_the_dot_and_the_paren_to_touch() {
        // not a cast, and a tuple literal cannot follow an operand: faults, but no hang
        for source in ["f() => int .(x)", "f() => int. (x)"] {
            assert!(!faults_of(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn a_cast_takes_at_most_one_value() {
        let faults = faults_of("f() => int.(1, 2)");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("one value"));
    }

    #[test]
    fn cast_definitions_print_back() {
        let code = ok("Data::{\n This.(name str) => 1\n This.() => 2\n}\nu8::This.(c char) { 3 }");
        assert!(code.contains("Data.(name str) {"), "{code}");
        assert!(code.contains("Data.() {"), "{code}");
        assert!(code.contains("u8.(c char) {"), "{code}");
    }

    #[test]
    fn match_expressions() {
        let code = ok(
            "f() {\n x := match a {\n 1 | 2 => 10,\n n if n > 5 => { n * 2 }\n 5..=9 => 0\n _ => -1,\n }\n }",
        );
        assert!(code.contains("match a {"), "{code}");
        assert!(code.contains("1 | 2 => 10,"), "{code}");
        assert!(code.contains("n if n > 5 =>"), "{code}");
        assert!(code.contains("5..=9 => 0,"), "{code}");
        assert!(code.contains("_ => -1,"), "{code}");

        // a match is an expression statement, and a tail expression
        ok("f() => match a { _ => 1 }");
        ok("f() {\n match a { 1 => b(), _ => c() }\n }");
        ok("f() { match a { } }");
    }

    #[test]
    fn a_bad_match_arm_does_not_hide_later_statements() {
        let parsed = parse("f() {\n x := match a {\n 1 => 1\n ) => 2\n _ => 3\n }\n y := 1\n }");
        assert_eq!(parsed.faults.len(), 1, "{:?}", parsed.faults);
        assert!(parsed.code.contains("y := 1"), "{}", parsed.code);
        assert!(parsed.code.contains("_ => 3"), "{}", parsed.code);
    }

    #[test]
    fn faults_do_not_hide_later_items() {
        let parsed = parse("a() { x := [1] }\nb() {}\nc(q) {}\nd() {}");
        assert!(parsed.faults.len() >= 2, "{:?}", parsed.faults);
        assert!(parsed.code.contains("b() none"));
        assert!(parsed.code.contains("d() none"));
    }

    #[test]
    fn lexer_faults_and_parser_faults_land_in_the_crate() {
        // `#` is not a token: the lexer reports it, the parser still finishes the file
        let parsed = parse("f() { a := 1 }\ng() { b := # }");
        assert!(!parsed.faults.is_empty());
        assert!(parsed.code.contains("f() none"));
    }

    #[test]
    fn all_items_of_a_file_are_returned_in_order() {
        let parsed =
            parse("const MAX u8 := 10\nData::{\n a(&this) => 1\n b(&this) => 2\n}\nmain() {}\n");
        assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
        assert_eq!(parsed.items, 4);
    }

    #[test]
    fn deep_nesting_is_a_fault_not_a_stack_overflow() {
        let source = format!("f() => {}1{}", "(".repeat(5000), ")".repeat(5000));
        let faults = faults_of(&source);
        assert!(
            faults
                .iter()
                .any(|fault| fault.contains("nested too deeply")),
            "{faults:?}"
        );

        let source = format!("f() {}{}", "{ if a ".repeat(2000), "}".repeat(2000));
        let faults = faults_of(&source);
        assert!(!faults.is_empty());
    }

    #[test]
    fn every_prefix_of_a_program_terminates() {
        let source = "pub add<T: A>(a T, b int = 1) T where T: B {\n x := if a > 1 { 2 } else if b { 3 } else { 4 }\n \
             for i, el in list { x += el.len() }\n for { break }\n y := (a + b) * c[0]?\n return x\n}\n\
             const MAX u8 := 10\nData::{\n a(&this) => this.v\n}\nstruct S";
        for end in 0..=source.len() {
            if source.is_char_boundary(end) {
                let _ = parse(&source[..end]);
            }
        }
    }

    #[test]
    fn garbage_terminates() {
        for source in [
            "} ) ] ( {",
            "{{{{",
            "))))",
            "f(",
            "f() {",
            "if",
            "for",
            "a b c d",
            "::",
            "<>",
            "f<",
            ".. ..",
            "@@@",
        ] {
            let _ = parse(source);
        }
    }
}
