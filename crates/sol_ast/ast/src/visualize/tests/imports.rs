use super::*;

#[test]
fn imports_print_before_items_one_per_line() {
    let mut b = Builder::new();
    let first = b.package_import(ImportRoot::Crate, &["net"]);
    let ext = b.ident("ext");
    let second = b.package_import(ImportRoot::External(ext), &["a", "b"]);
    let one = b.uint(1);
    let item = b.expr_stmt(one, false);
    let file = b.file(vec![first, second], vec![item]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net\nimport ext.a.b\n1"
    );
}

#[test]
fn import_items_glob_local_and_alias() {
    let mut b = Builder::new();
    let (a, c, d) = (b.ident("a"), b.ident("c"), b.ident("d"));
    let items = b.import(
        ImportRoot::Crate,
        &["net"],
        ImportTarget::Items {
            this: true,
            items: Arr::from_vec(vec![
                ImportItem {
                    name: a,
                    alias: None,
                },
                ImportItem {
                    name: c,
                    alias: Some(d),
                },
            ]),
        },
    );
    let glob = b.import(ImportRoot::Crate, &["net"], ImportTarget::Glob);
    let local = b.package_import(ImportRoot::Local { up: 0 }, &["net"]);
    let mut aliased = b.package_import(ImportRoot::Crate, &["net"]);
    aliased.alias = Some(b.ident("n"));
    let file = b.file(vec![items, glob, local, aliased], vec![]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net.{this, a, c as d}\nimport crate.net.*\nimport .net\nimport crate.net as n\n"
    );
}

#[test]
fn a_visibility_prints_in_front_of_the_import() {
    let mut b = Builder::new();
    let mut imports = vec![];
    for visibility in [
        Visibility::Private,
        Visibility::Pub,
        Visibility::PubCrate,
        Visibility::PubThis,
    ] {
        let mut import = b.package_import(ImportRoot::Crate, &["net"]);
        import.visibility = visibility;
        imports.push(import);
    }

    let mut glob = b.import(ImportRoot::Crate, &["net"], ImportTarget::Glob);
    glob.visibility = Visibility::Pub;
    imports.push(glob);

    let mut aliased = b.package_import(ImportRoot::Local { up: 0 }, &["net"]);
    aliased.visibility = Visibility::PubCrate;
    aliased.alias = Some(b.ident("n"));
    imports.push(aliased);

    let file = b.file(imports, vec![]);
    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net\npub import crate.net\npub(crate) import crate.net\npub(this) import crate.net\npub import crate.net.*\npub(crate) import .net as n\n"
    );
}

#[test]
fn import_statement_in_items_is_not_printed_twice() {
    let mut b = Builder::new();
    let import = b.package_import(ImportRoot::Crate, &["net"]);
    let marker = b.stmt(StatementKind::Import);
    let file = b.file(vec![import], vec![marker]);

    assert_eq!(file_to_code(&b.krate, &file), "import crate.net\n");
}

#[test]
fn crate_to_code_labels_the_package_and_file() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let item = b.expr_stmt(one, false);
    let file = b.file(vec![], vec![item]);
    let package = b.krate.packages.iter().next().expect("default package").0;
    b.krate.packages.force_get_mut(package).files = Arr::from_vec(vec![file]);

    let printed = crate_to_code(&b.krate);

    assert!(printed.starts_with("// package ."), "{printed}");
    assert!(printed.contains("// file "), "{printed}");
    assert!(printed.contains("\n1\n"), "{printed}");
}
