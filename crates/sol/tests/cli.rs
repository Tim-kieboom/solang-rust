mod common;

use common::{folder, sol};

#[test]
fn a_fault_is_explained() {
    let ran = sol(&folder("explain"), &["explain", "UseAfterMove"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert!(ran.output.starts_with("UseAfterMove\n"), "{}", ran.output);
}

#[test]
fn an_unknown_name_suggests_one() {
    let ran = sol(&folder("explain_unknown"), &["explain", "useaftermove"]);

    assert_eq!(ran.status, Some(1));
    assert!(ran.errors.contains("`UseAfterMove`"), "{}", ran.errors);
}

#[test]
fn a_wrong_command_line_is_status_2() {
    let folder = folder("wrong_line");
    for arguments in [
        &["explain"][..],
        &["frobnicate"],
        &[],
        &["new", "a", "--lib", "--bin"],
        &["check", "--color", "sometimes"],
    ] {
        assert_eq!(sol(&folder, arguments).status, Some(2), "{arguments:?}");
    }
    assert_eq!(sol(&folder, &["--help"]).status, Some(0));
}
