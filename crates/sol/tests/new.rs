mod common;

use common::{assert_fault, folder, sol, write};

fn read(folder: &std::path::Path, path: &str) -> String {
    std::fs::read_to_string(folder.join(path)).expect(path)
}

#[test]
fn a_new_project_passes_the_check() {
    for (test, arguments, root) in [
        ("new_bin", &["new", "myApp"][..], "src/main.sol"),
        ("new_lib", &["new", "myApp", "--lib"], "src/lib.sol"),
    ] {
        let folder = folder(test);
        let ran = sol(&folder, arguments);
        assert_eq!(ran.status, Some(0), "{}", ran.errors);

        let project = folder.join("myApp");
        assert!(project.join(root).is_file());
        assert_eq!(read(&project, ".gitignore"), "/target\n");
        let checked = sol(&project, &["check"]);
        assert_eq!(checked.status, Some(0), "{}", checked.errors);
    }
}

#[test]
fn a_folder_that_holds_something_is_left_alone() {
    let folder = folder("new_taken");
    write(&folder, "myApp/notes.txt", "mine");

    let ran = sol(&folder, &["new", "myApp"]);

    assert_eq!(ran.status, Some(1));
    assert!(!folder.join("myApp/Sol.toml").exists());
}

#[test]
fn a_folder_no_crate_can_be_called_after_needs_a_name() {
    let folder = folder("new_dashed");

    assert_fault(&sol(&folder, &["new", "my-app"]), "BadCrateName");
    assert!(!folder.join("my-app").exists());

    let ran = sol(&folder, &["new", "my-app", "--name", "myApp"]);
    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert!(read(&folder, "my-app/Sol.toml").contains("name = \"myApp\""));
}

#[test]
fn init_leaves_a_file_that_is_there_alone() {
    let folder = folder("initHere");
    write(
        &folder,
        "src/main.sol",
        "pub main() { println(\"mine\") }\n",
    );

    let ran = sol(&folder, &["init"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert!(read(&folder, "Sol.toml").contains("name = \"initHere\""));
    assert!(read(&folder, "src/main.sol").contains("mine"));
    assert_eq!(sol(&folder, &["check"]).status, Some(0));
}

#[test]
fn init_fails_when_there_is_a_manifest() {
    let folder = folder("initTwice");
    write(&folder, "Sol.toml", "mine");

    let ran = sol(&folder, &["init"]);

    assert_eq!(ran.status, Some(1));
    assert_eq!(read(&folder, "Sol.toml"), "mine");
    assert!(!folder.join("src").exists());
}
