use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{
    DiskFileSystem, Entry, EntryKind, FileSystem, MemoryFileSystem, tests::TemporaryCrate,
};

fn memory() -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    file_system
        .file("root/b.sol", "second")
        .file("root/a.sol", "first")
        .file("root/net/client.sol", "nested")
        .folder("root/empty");
    file_system
}

/// The entries of `folder` as `(name, kind)`, sorted, so two file systems can be compared.
fn listing(file_system: &impl FileSystem, folder: &Path) -> Vec<(String, EntryKind)> {
    let mut entries: Vec<(String, EntryKind)> = file_system
        .list(folder)
        .expect("the folder is listed")
        .into_iter()
        .map(|entry| {
            let name = entry.path.file_name().expect("a name");
            (name.to_string_lossy().into_owned(), entry.kind)
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    entries
}

/// What every `FileSystem` must do, run against the disk and against memory with the same tree.
fn contract(file_system: &impl FileSystem, root: &Path) {
    assert_eq!(
        listing(file_system, root),
        [
            ("a.sol".to_string(), EntryKind::File),
            ("b.sol".to_string(), EntryKind::File),
            ("empty".to_string(), EntryKind::Folder),
            ("net".to_string(), EntryKind::Folder),
        ]
    );
    assert_eq!(
        listing(file_system, &root.join("net")),
        [("client.sol".to_string(), EntryKind::File)]
    );
    assert!(listing(file_system, &root.join("empty")).is_empty());

    for entry in file_system.list(root).expect("listed") {
        assert_eq!(entry.path.parent(), Some(root), "{:?}", entry.path);
    }

    assert_eq!(
        file_system.read(&root.join("a.sol")).expect("read"),
        b"first"
    );
    assert_eq!(
        file_system
            .read(&root.join("net/client.sol"))
            .expect("read"),
        b"nested"
    );

    assert!(file_system.is_folder(root));
    assert!(file_system.is_folder(&root.join("net")));
    assert!(!file_system.is_folder(&root.join("a.sol")));
    assert!(!file_system.is_folder(&root.join("missing")));

    let missing = root.join("missing.sol");
    assert_eq!(
        file_system.read(&missing).expect_err("missing").kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        file_system
            .list(&root.join("missing"))
            .expect_err("missing")
            .kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        file_system
            .canonicalize(&missing)
            .expect_err("missing")
            .kind(),
        ErrorKind::NotFound
    );
    assert!(file_system.list(&root.join("a.sol")).is_err());

    let canonical = file_system
        .canonicalize(&root.join("a.sol"))
        .expect("canonical");
    assert!(canonical.ends_with("a.sol"), "{canonical:?}");
}

#[test]
fn memory_follows_the_contract() {
    contract(&memory(), Path::new("root"));
}

#[test]
fn disk_follows_the_contract() {
    let krate = TemporaryCrate::new();
    krate
        .file("b.sol", "second")
        .file("a.sol", "first")
        .file("net/client.sol", "nested")
        .folder("empty");

    let root = krate.path().canonicalize().expect("canonical");
    contract(&DiskFileSystem, &root);
}

#[test]
fn adding_a_file_adds_the_folders_in_front_of_it() {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<prelude>/src/io/write.sol", "");

    assert!(file_system.is_folder(Path::new("<prelude>")));
    assert!(file_system.is_folder(Path::new("<prelude>/src")));
    assert!(file_system.is_folder(Path::new("<prelude>/src/io")));
    assert_eq!(
        listing(&file_system, Path::new("<prelude>/src")),
        [("io".to_string(), EntryKind::Folder)]
    );
}

#[test]
fn a_virtual_path_is_its_own_canonical_path() {
    let file_system = memory();
    assert_eq!(
        file_system
            .canonicalize(Path::new("root/net/client.sol"))
            .expect("exists"),
        PathBuf::from("root/net/client.sol")
    );
}

#[test]
fn a_link_is_listed_as_a_link_and_has_no_content() {
    let mut file_system = memory();
    file_system.link("root/alias.sol");

    let entries = file_system.list(Path::new("root")).expect("listed");
    assert!(entries.contains(&Entry {
        path: PathBuf::from("root/alias.sol"),
        kind: EntryKind::Link,
    }));
    assert!(file_system.read(Path::new("root/alias.sol")).is_err());
    assert!(file_system.list(Path::new("root/alias.sol")).is_err());
}

#[test]
fn an_unreadable_folder_exists_but_cannot_be_listed() {
    let mut file_system = memory();
    file_system.unreadable_folder("root/locked");

    assert!(file_system.is_folder(Path::new("root/locked")));
    assert_eq!(
        file_system
            .list(Path::new("root/locked"))
            .expect_err("locked")
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert!(
        file_system
            .list(Path::new("root"))
            .expect("the parent is listed")
            .iter()
            .any(|entry| entry.path == Path::new("root/locked") && entry.kind == EntryKind::Folder)
    );
}

#[test]
fn a_file_replaced_by_a_second_write_has_the_new_content() {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("a.sol", "old").file("a.sol", "new");
    assert_eq!(file_system.read(Path::new("a.sol")).expect("read"), b"new");
}

#[test]
fn a_folder_cannot_be_read_as_a_file() {
    let file_system = memory();
    assert!(file_system.read(Path::new("root/net")).is_err());
}

#[cfg(unix)]
#[test]
fn disk_lists_a_symlink_as_a_link_and_skips_other_entries() {
    use std::os::unix::fs::symlink;

    let krate = TemporaryCrate::new();
    krate.file("real.sol", "").file("target/inner.sol", "");
    symlink(
        krate.path().join("real.sol"),
        krate.path().join("file_link.sol"),
    )
    .expect("symlink");
    symlink(
        krate.path().join("target"),
        krate.path().join("folder_link"),
    )
    .expect("symlink");

    let entries = listing(&DiskFileSystem, krate.path());
    assert_eq!(
        entries,
        [
            ("file_link.sol".to_string(), EntryKind::Link),
            ("folder_link".to_string(), EntryKind::Link),
            ("real.sol".to_string(), EntryKind::File),
            ("target".to_string(), EntryKind::Folder),
        ]
    );
}

#[cfg(unix)]
#[test]
fn disk_does_not_call_a_link_to_a_folder_a_folder() {
    use std::os::unix::fs::symlink;

    let krate = TemporaryCrate::new();
    krate.file("real/inner.sol", "");
    symlink(krate.path().join("real"), krate.path().join("link")).expect("symlink");

    assert!(DiskFileSystem.is_folder(&krate.path().join("real")));
    assert!(!DiskFileSystem.is_folder(&krate.path().join("link")));
}
