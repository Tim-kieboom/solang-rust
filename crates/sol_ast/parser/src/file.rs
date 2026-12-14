//! The concrete parser for one file: owns the arenas and implements the host traits the productions need, so
//! they (expressions, statements, items) run on it unchanged. `parse_file` is the driver.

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
        struct_literals: true,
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

/// The parser of one file. Its own productions are in `expression/primary.rs`; the rest are free functions in the modules.
pub struct FileParser<'source, 'sinks> {
    pub(crate) cursor: Cursor<'source, 'sinks, Fault>,
    pub(crate) depth: Depth,
    /// false in the head of an `if` / `for` / `match`, where `name {` starts the body
    pub(crate) struct_literals: bool,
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

    fn with_struct_literals<T>(&mut self, allowed: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.struct_literals, allowed);
        let result = f(self);
        self.struct_literals = before;
        result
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
            ("f() { x := (1, 2)\n }", "`.(a, b)`"),
            ("f() { x := List<int>.new()\n }", "static member of a generic type"),
        ] {
            let faults = faults_of(source);
            assert_eq!(faults.len(), 1, "{source}: {faults:?}");
            assert!(faults[0].contains(needle), "{source}: {faults:?}");
        }
    }

    #[test]
    fn array_and_tuple_literals_print_back() {
        let code = ok("f() {\n a := [1, 2, 3]\n b := .(1, \"a\")\n c := .{id: 1, name: n}\n d := [[1], []]\n e := []\n}");
        for line in [
            "a := [1, 2, 3]",
            "b := .(1, \"a\")",
            "c := .{id: 1, name: n}",
            "d := [[1], []]",
            "e := []",
        ] {
            assert!(code.contains(line), "{line}\n{code}");
        }
    }

    #[test]
    fn literals_take_any_expression_and_continue_as_operands() {
        let code = ok("f() {\n a := [1 + 2, g(x)][0]\n b := .(1, 2).len()\n c := [1, 2].copy\n}");
        assert!(code.contains("a := [1 + 2, g(x)][0]"), "{code}");
        assert!(code.contains(".(1, 2).len()"), "{code}");
        assert!(code.contains("c := [1, 2].copy"), "{code}");
    }

    #[test]
    fn list_literals_follow_the_newline_and_comma_rules() {
        ok("f() { a := [\n 1,\n 2,\n]\n }");
        ok("f() { a := .(\n 1,\n 2\n,)\n }");
        let faults = faults_of("f() { a := [1,\n 2\n]\n }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults_of("f() { a := [1 2] }")[0].contains("`,`"));
        assert!(!faults_of("f() { a := [1, 2 }").is_empty());
    }

    #[test]
    fn empty_and_odd_tuples_are_faults() {
        let faults = faults_of("f() { a := .() }");
        assert!(faults[0].contains("at least one value"), "{faults:?}");
        let faults = faults_of("f() { a := .x }");
        assert!(faults[0].contains("after `.`"), "{faults:?}");
        let faults = faults_of("f() { a := .{id} }");
        assert!(faults[0].contains("needs a value"), "{faults:?}");
        // a single value is fine
        ok("f() { a := .(1) }");
    }

    #[test]
    fn struct_literals_print_back() {
        let code = ok("f() {\n a := Data{text, value: 2, ..}\n b := Data{}\n c := Data{..}\n d := Data{x: 1}\n e := Data{\n x,\n y: g(1),\n }\n}");
        for line in [
            "a := Data{text, value: 2, ..}",
            "b := Data{}",
            "c := Data{..}",
            "d := Data{x: 1}",
            "e := Data{x, y: g(1)}",
        ] {
            assert!(code.contains(line), "{line}\n{code}");
        }
    }

    #[test]
    fn struct_literals_nest_and_are_operands() {
        let code = ok("f() {\n a := Outer{inner: Inner{x: 1}, list: [Item{n}]}\n b := Data{x}.value\n c := Data{x}.get(1)\n}");
        assert!(code.contains("Outer{inner: Inner{x: 1}, list: [Item{n}]}"), "{code}");
        assert!(code.contains("Data{x}.value"), "{code}");
        assert!(code.contains("Data{x}.get(1)"), "{code}");
    }

    #[test]
    fn rest_must_be_last_and_only_once() {
        let faults = faults_of("f() { a := Data{.., x} }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("last entry"), "{faults:?}");
        assert!(!faults_of("f() { a := Data{.., ..} }").is_empty());
    }

    #[test]
    fn struct_literals_are_not_read_in_the_head_of_if_for_and_match() {
        ok("f() { if ready { a := 1 } }");
        ok("f() { if a == b { c := 1 } else if d { e := 1 } }");
        ok("f() { for running { a := 1 } }");
        ok("f() { for el in items { a := el } }");
        ok("f() { for i, el in items { a := el } }");
        ok("f() { match value { _ => 1 } }");
        ok("f() { for x in a..b { c := x } }");
        // wrapped in brackets they are allowed again
        let code = ok("f() { if (Data{x}).ok { a := 1 }\n for el in [Data{x}] { a := el }\n match g(Data{x}) { _ => 1 } }");
        assert!(code.contains("Data{x}"), "{code}");
        // and a body that starts after such a head is free again
        let code = ok("f() { if ready { a := Data{x} } }");
        assert!(code.contains("a := Data{x}"), "{code}");
        let code = ok("f() { match v { _ => Data{x} } }");
        assert!(code.contains("_ => Data{x}"), "{code}");
    }

    #[test]
    fn a_struct_literal_must_open_on_the_same_line() {
        // `Data` is a value and the block is the next statement
        let code = ok("f() {\n a := Data\n {\n b := 1\n }\n }");
        assert!(code.contains("a := Data"), "{code}");
        assert!(!code.contains("Data{"), "{code}");
    }

    #[test]
    fn generic_arguments_print_back() {
        let code = ok("f() {\n a := parse<int>(\"1\")\n b := pair<int, str>(1, \"a\")\n c := Point<int>{x: 1, y: 2}\n d := map<str, List<int>>(x)\n e := obj.convert<u8>(1)\n f := Wrapper<int>{..}\n}");
        for line in [
            "a := parse<int>(\"1\")",
            "b := pair<int, str>(1, \"a\")",
            "c := Point<int>{x: 1, y: 2}",
            "d := map<str, List<int>>(x)",
            "e := obj.convert<u8>(1)",
            "f := Wrapper<int>{..}",
        ] {
            assert!(code.contains(line), "{line}\n{code}");
        }
    }

    #[test]
    fn spaced_angle_brackets_stay_comparisons() {
        let code = ok("f() { a := x < y\n b := x < y && y > (z)\n c := f(a < b, c > (d)) }");
        assert!(code.contains("a := x < y"), "{code}");
        assert!(code.contains("c := f(a < b, c > d)"), "{code}");
        assert!(!code.contains("c := f<"), "{code}");
    }

    #[test]
    fn generic_arguments_need_a_call_or_a_literal_after_them() {
        // `f<int>.x` reads as a generic type, whose static members are not supported yet
        let faults = faults_of("f() { a := List<int>.new() }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        // `<>` is never empty
        assert!(!faults_of("f() { a := f<>(1) }").is_empty());
        let faults = faults_of("f() { a := obj.f<int>\n }");
        assert!(faults.iter().all(|f| !f.is_empty()));
    }

    #[test]
    fn a_generic_struct_literal_works_in_a_head_only_in_brackets() {
        ok("f() { for el in [Wrapper<int>{x}] { a := el } }");
    }

    #[test]
    fn casts_work_on_generic_types() {
        let code = ok("f() { a := List<int>.(x)\n b := Map<str, int>.()\n }");
        assert!(code.contains("a := List<int>.(x)"), "{code}");
        assert!(code.contains("b := Map<str, int>.()"), "{code}");
    }

    #[test]
    fn shift_assignments_desugar_like_the_others() {
        let code = ok("f() { mut a := 1\n a <<= 2\n a >>= 1\n }");
        assert!(code.contains("a = a << 2"), "{code}");
        assert!(code.contains("a = a >> 1"), "{code}");
    }

    #[test]
    fn tuple_fields_are_named_by_position() {
        let code = ok("f() { a := t.0\n b := t.1.name\n c := pairs[0].0\n d := g().2\n }");
        for line in ["a := t.0", "b := t.1.name", "c := pairs[0].0", "d := g().2"] {
            assert!(code.contains(line), "{line}\n{code}");
        }
        let faults = faults_of("f() { a := t.0.1 }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("(t.0).1"), "{faults:?}");
        ok("f() { a := (t.0).1 }");
    }

    #[test]
    fn number_literals_in_every_base() {
        let code = ok("f() { a := 0xFF\n b := 0b1010\n c := 0o17\n d := 1_000\n e := 2e3\n g := 1.5e-2 }");
        assert!(code.contains("a := 255"), "{code}");
        assert!(code.contains("b := 10"), "{code}");
        assert!(code.contains("c := 15"), "{code}");
        assert!(code.contains("d := 1000"), "{code}");
        assert!(code.contains("e := 2000"), "{code}");
        assert!(code.contains("g := 0.015"), "{code}");
    }

    #[test]
    fn the_printer_keeps_loop_modifiers_and_parameter_defaults() {
        let code = ok("f(a int, b int = 2) {\n for running { x := 1 }\n for mut el in items { x := el }\n for i, mut el in items { x := el }\n}");
        assert!(code.contains("f(a int, b int = 2)"), "{code}");
        assert!(code.contains("for running {"), "{code}");
        assert!(code.contains("for mut el in items {"), "{code}");
        assert!(code.contains("for i, mut el in items {"), "{code}");
    }

    #[test]
    fn an_empty_named_tuple_is_a_fault_like_an_empty_tuple() {
        let faults = faults_of("f() { a := .{} }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("at least one field"), "{faults:?}");
    }

    #[test]
    fn a_struct_literal_in_a_head_asks_for_parentheses_and_keeps_the_statement() {
        let parsed = parse("f() { if a == Data{y} { b := 1 }\n c := 2 }");
        assert_eq!(parsed.faults.len(), 1, "{:?}", parsed.faults);
        assert!(parsed.faults[0].contains("needs parentheses"), "{:?}", parsed.faults);
        assert!(parsed.code.contains("b := 1"), "{}", parsed.code);
        assert!(parsed.code.contains("c := 2"), "{}", parsed.code);
        // the ordinary heads are untouched
        ok("f() { if a == b { c := 1 } else { d := 2 } }");
        ok("f() { for x in y { c := 1 } }");
        ok("f() { match x { _ => 1 } }");
    }

    #[test]
    fn a_lexer_fault_is_not_reported_a_second_time_by_the_parser() {
        let faults = faults_of("f() { a := 0x\n }");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("after `0x`"), "{faults:?}");
    }

    #[test]
    fn match_arms_can_jump() {
        let code = ok("f() {\n for el in items {\n match el {\n 0 => break,\n 1 => continue,\n 2 => return,\n 3 => return 1 + 2,\n _ => g(el),\n }\n }\n}");
        for line in ["0 => break,", "1 => continue,", "2 => return,", "3 => return 1 + 2,"] {
            assert!(code.contains(line), "{line}\n{code}");
        }
    }

    #[test]
    fn a_jump_arm_ends_at_the_line_and_cannot_take_a_value() {
        // a bare `return` does not swallow the next arm
        let code = ok("f() { match x {\n 0 => return\n 1 => 2\n } }");
        assert!(code.contains("0 => return"), "{code}");
        assert!(code.contains("1 => 2"), "{code}");
        let faults = faults_of("f() { match x { 0 => break 1, _ => 2 } }");
        assert!(faults[0].contains("cannot take a value") || faults[0].contains("value"), "{faults:?}");
        // a jump is not an operand
        assert!(!faults_of("f() { x := 1 + return }").is_empty());
    }

    #[test]
    fn a_cast_definition_can_build_a_struct() {
        let code = ok("Data::{\n This.(text str) => This{text, ..}\n This.() => This{text: str.EMPTY, ..}\n}");
        assert!(code.contains("This{text, ..}"), "{code}");
        assert!(code.contains("This{text: str.EMPTY, ..}"), "{code}");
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
        let parsed = parse("a() { x := List<int>.new() }\nb() {}\nc(q) {}\nd() {}");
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
