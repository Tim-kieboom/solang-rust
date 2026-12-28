//! `#[lang(..)]`: how `std` says which of its items the compiler needs.

use typeck::TypeFaultTag;

use crate::{Compiler, Mode, lang::Lang};

use super::operators::faults;

#[test]
fn std_marks_every_item_the_compiler_needs_once() {
    let mut compiler = Compiler::new(Mode::Normal);
    let krate = compiler.load_standard().expect("loads");

    let mut marked: Vec<_> = compiler.crate_datas()[krate]
        .hir()
        .items()
        .filter_map(crate::lang::kind_of)
        .collect();
    let mut needed: Vec<_> = Lang::names().collect();
    marked.sort_unstable();
    needed.sort_unstable();

    assert_eq!(marked, needed);
}

#[test]
fn only_std_marks_a_lang_item() {
    assert_eq!(
        faults("app", "#[lang(Option)]\nenum Maybe (Yes, No)"),
        [TypeFaultTag::LangItemOutsideStd]
    );
}
