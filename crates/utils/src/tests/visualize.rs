use crate::visualize::{COMMENT_COLUMN, Writer};

#[test]
fn text_is_written_as_given() {
    let mut writer = Writer::new();
    writer.write("main()");
    writer.write_fmt(format_args!(" {}", 1));

    assert_eq!(writer.finish(), "main() 1");
}

#[test]
fn a_new_line_starts_at_the_current_depth() {
    let mut writer = Writer::new();
    writer.write("a");
    writer.indented(|writer| {
        writer.newline();
        writer.write("b");
        writer.indented(|writer| {
            writer.newline();
            writer.write("c");
        });
    });
    writer.newline();
    writer.write("d");

    assert_eq!(writer.finish(), "a\n    b\n        c\nd");
}

#[test]
fn braces_put_their_content_on_separate_lines() {
    let mut writer = Writer::new();
    writer.write("fn ");
    writer.braces(|writer| writer.write("body"));

    assert_eq!(writer.finish(), "fn {\n    body\n}");
}

#[test]
fn the_depth_is_restored_after_an_indented_block() {
    let mut writer = Writer::new();
    writer.indented(|_| {});
    writer.newline();

    assert_eq!(writer.finish(), "\n");
}

#[test]
fn a_comment_starts_at_the_comment_column() {
    let mut writer = Writer::new();
    writer.write("main()");
    writer.comment("#1 app.main :3");

    let text = writer.finish();
    assert_eq!(text.find("//"), Some(COMMENT_COLUMN));
    assert!(text.ends_with("// #1 app.main :3"));
}

#[test]
fn comments_of_different_lines_line_up() {
    let mut writer = Writer::new();
    writer.write("a()");
    writer.comment("first");
    writer.newline();
    writer.write("struct Longer(");
    writer.comment("second");

    let text = writer.finish();
    let columns: Vec<usize> = text.lines().map(|line| line.find("//").unwrap()).collect();
    assert_eq!(columns[0], columns[1]);
}

#[test]
fn a_comment_after_long_code_keeps_two_spaces() {
    let mut writer = Writer::new();
    writer.write(&"x".repeat(COMMENT_COLUMN + 10));
    writer.comment("note");

    let text = writer.finish();
    assert!(text.ends_with("xx  // note"), "{text}");
}

#[test]
fn indentation_counts_towards_the_comment_column() {
    let mut writer = Writer::new();
    writer.write("a");
    writer.indented(|writer| {
        writer.newline();
        writer.write("b");
        writer.comment("nested");
    });

    let text = writer.finish();
    let columns: Vec<usize> = text.lines().filter_map(|line| line.find("//")).collect();
    assert_eq!(columns, [COMMENT_COLUMN]);
}

#[test]
fn a_newline_at_depth_zero_adds_no_indentation() {
    let mut writer = Writer::new();
    writer.write("a");
    writer.newline();

    assert_eq!(writer.finish(), "a\n");
}
