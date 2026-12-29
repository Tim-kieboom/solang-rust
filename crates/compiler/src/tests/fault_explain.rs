//! `sol explain`: every fault name is explained, and every example is what it says it is.

use std::collections::BTreeSet;

use faults::DisplayErrorMode;

use crate::{Compiler, DriverFaultTag, Explanation, MemoryFileSystem, Mode, explain, explanations};

/// Names no fault is shown with: the compiler's own bookkeeping, and kinds that only wrap another, whose
/// name is the one shown.
const NEVER_SHOWN: &[&str] = &["Internal", "Token", "Resolve"];

/// Declared by the parser and reported by nothing yet (docs/TODO.md).
const NOT_RAISED: &[&str] = &[
    "DuplicateElseBranch",
    "DuplicateLifetime",
    "DuplicateThisParameter",
    "ExpectedAssignSymbol",
    "ExpectedFieldValue",
    "InvalidAssignSymbol",
    "InvalidExpressionStart",
    "InvalidForIdent",
    "InvalidOperator",
    "InvalidUnaryOperator",
    "KeywordNotAllowedInExpression",
    "MethodNotAtTopLevel",
    "ThisParameterWithoutMethod",
    "UnexpectedEndOfFileInExpression",
];

/// Said of code that is right and not built yet: an example may give these besides its own.
const NOT_BUILT: &[&str] = &["NotYetSupported", "NotYetLowered"];

/// The faults of `Sol.toml`, which the compiler never reads: the command `sol` raises them, and its tests check
/// that each is explained.
const OF_THE_MANIFEST: &[&str] = &[
    "MissingManifest",
    "InvalidManifest",
    "UnknownManifestKey",
    "UnsupportedManifestKey",
    "BadCrateName",
    "KindMismatch",
    "UnsupportedEdition",
];

fn all_names() -> BTreeSet<String> {
    fn of(tags: &[impl std::fmt::Display]) -> impl Iterator<Item = String> {
        tags.iter().map(ToString::to_string)
    }

    of(DriverFaultTag::ALL)
        .chain(of(tokenizer::error::TokenFaultTag::ALL))
        .chain(of(parser::FaultTag::ALL))
        .chain(of(collect::CollectFaultTag::ALL))
        .chain(of(resolve::ResolveFaultTag::ALL))
        .chain(of(lowering::LowerFaultTag::ALL))
        .chain(of(typeck::TypeFaultTag::ALL))
        .chain(of(builder::BuildFaultTag::ALL))
        .chain(of(layout::LayoutFaultTag::ALL))
        .chain(of(borrowck::MoveFaultTag::ALL))
        .chain(of(mono::MonoFaultTag::ALL))
        .chain(of(crate::ConstFaultTag::ALL))
        .filter(|name| !NEVER_SHOWN.contains(&name.as_str()))
        .filter(|name| !NOT_RAISED.contains(&name.as_str()))
        .chain(OF_THE_MANIFEST.iter().map(ToString::to_string))
        .collect()
}

/// The names of the faults of an example. `// file: name` starts a file of `src`; without one it is `lib.sol`.
pub(super) fn names_of(example: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    let mut files = vec![("lib.sol", String::new())];
    for line in example.lines() {
        match line.strip_prefix("// file: ") {
            Some(name) => files.push((name, String::new())),
            None => {
                let text = &mut files.last_mut().expect("a file").1;
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    if files.len() > 1 && files[0].1.is_empty() {
        files.remove(0);
    }
    for (name, text) in &files {
        file_system.file(format!("<crate>/src/{name}"), text);
    }

    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    let compiled = compiler.compile_crate_with("app", "<crate>", &file_system);

    let sources = compiler.ast_context().sources();
    let mut names: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| fault.display(sources, DisplayErrorMode::NONE))
        .chain(
            compiled
                .err()
                .map(|fault| fault.display(sources, DisplayErrorMode::NONE)),
        )
        .map(|shown| {
            shown
                .split_once('[')
                .and_then(|(_, rest)| rest.split_once(']'))
                .map_or_else(|| shown.clone(), |(name, _)| name.to_owned())
        })
        .collect();
    names.dedup();
    names
}

#[test]
fn every_fault_name_is_explained_and_nothing_else() {
    let explained: BTreeSet<_> = explanations()
        .map(|explanation| explanation.name.to_owned())
        .collect();
    let names = all_names();

    let missing: Vec<_> = names.difference(&explained).collect();
    let unknown: Vec<_> = explained.difference(&names).collect();
    assert!(missing.is_empty(), "not explained: {missing:?}");
    assert!(unknown.is_empty(), "no such fault: {unknown:?}");
    assert_eq!(explanations().count(), explained.len(), "a name is twice");
}

#[test]
fn every_example_gives_what_it_says() {
    let mut wrong = vec![];
    for Explanation {
        name,
        meaning,
        err,
        ok,
    } in explanations()
    {
        assert!(!meaning.is_empty(), "{name} says nothing");
        assert_eq!(err.is_some(), ok.is_some(), "{name} has one example");
        if let Some(err) = err {
            let mut found = names_of(err);
            found.retain(|it| it == name || !NOT_BUILT.contains(&it.as_str()));
            if found.is_empty() || found.iter().any(|it| it != name) {
                wrong.push(format!("{name} err: {found:?}"));
            }
        }
        if let Some(ok) = ok {
            let mut found = names_of(ok);
            found.retain(|it| !NOT_BUILT.contains(&it.as_str()));
            if !found.is_empty() {
                wrong.push(format!("{name} ok: {found:?}"));
            }
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_name_is_looked_up_as_it_is_written() {
    let found = explain("UseAfterMove").expect("explained");

    assert!(found.meaning.contains("moved"), "{}", found.meaning);
    assert_eq!(explain("useaftermove"), None);
    assert_eq!(explain("Nothing"), None);
}
