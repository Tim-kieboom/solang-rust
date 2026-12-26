use crate::similar::closest;

#[test]
fn a_slip_finds_the_name_that_was_meant() {
    let names = ["scale", "count", "width", "length"];
    for (written, meant) in [
        ("sclae", "scale"),
        ("cuont", "count"),
        ("widht", "width"),
        ("lenght", "length"),
        ("coun", "count"),
    ] {
        assert_eq!(closest(written, names), Some(meant), "{written}");
    }
}

#[test]
fn another_name_is_not_offered() {
    assert_eq!(closest("zebra", ["scale", "count"]), None);
    assert_eq!(closest("b", ["a"]), None);
    // a variable is often named after its type: that is not the name that was meant
    assert_eq!(closest("report", ["Report"]), None);
}
