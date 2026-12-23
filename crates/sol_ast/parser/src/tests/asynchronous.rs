//! `async` functions, `.await`, `task { }`, `spawn { }` and async closures (GRAMMAR 5.22).

use super::file::{faults_of, ok};

/// The printed code parses again to the same printed code.
fn stable(source: &str) -> String {
    let code = ok(source);
    assert_eq!(ok(&code), code, "{source:?} does not round-trip");
    code
}

#[test]
fn an_async_function_keeps_its_modifier() {
    assert!(stable("pub async main() Res<none, str> { Ok }").starts_with("pub async main()"));
    assert!(stable("async upload(a int) int => a").starts_with("async upload(a int)"));
    assert!(stable("pub(crate) async fetch() {}").starts_with("pub(crate) async fetch()"));
}

#[test]
fn an_async_method_in_a_block() {
    let code = stable("Store::{\n pub(crate) async upload(this, n int) int => n\n}");
    assert!(code.contains("async Store::upload"), "{code}");
}

#[test]
fn await_is_a_postfix_member() {
    assert!(stable("f() { x := fetch(1).await }").contains("fetch(1).await"));
    assert!(stable("f() { x := a.b().await.c }").contains(".await.c"));
    assert!(stable("f() { x := fetch()\n .await? }").contains(".await?"));
}

#[test]
fn task_and_spawn_blocks() {
    for (source, head) in [
        ("f() { x := task { a.await } }", "task {"),
        ("f() { x := task.blocking { a.await } }", "task.blocking {"),
        ("f() { x := spawn { 1 } }", "spawn {"),
        ("f() { x := spawn.parallel { 1 } }", "spawn.parallel {"),
    ] {
        let code = stable(source);
        assert!(code.contains(head), "{source}: {code}");
    }
}

#[test]
fn a_task_block_followed_by_a_variant_chain() {
    let code = stable("f() { x := task { a.await }.Err{ panic(it) }? }");
    assert!(code.contains("}.Err{"), "{code}");
}

#[test]
fn async_and_move_closures() {
    for (source, head) in [
        ("f() { g(async Fn{req => h(req).await}) }", "async Fn{"),
        ("f() { g(async move Fn{=> 1}) }", "async move Fn{"),
        ("f() { g(move Fn{x => x}) }", "move Fn{"),
    ] {
        let code = stable(source);
        assert!(code.contains(head), "{source}: {code}");
    }
}

#[test]
fn an_async_closure_statement_is_an_expression() {
    stable("f() {\n async Fn{ 1 }\n}");
}

#[test]
fn a_dangling_await_or_async_is_a_fault() {
    for source in [
        "f() { x := a.await( }",
        "f() { x := async }",
        "f() { x := task }",
        "f() { x := spawn.nothing { 1 } }",
    ] {
        assert!(!faults_of(source).is_empty(), "{source}");
    }
}

#[test]
fn async_and_task_names_stay_reserved() {
    assert!(!faults_of("f() { async := 1 }").is_empty());
    assert!(!faults_of("f() { task := 1 }").is_empty());
}
