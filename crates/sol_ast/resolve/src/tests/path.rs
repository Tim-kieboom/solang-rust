use collect::Namespace;

use super::{World, line, raw_path};
use crate::{PathRoot, Res, ResolveFaultKind, Resolver};

fn names(path: &crate::ResolvedPath) -> Vec<String> {
    path.tail
        .iter()
        .map(|segment| segment.name.to_string())
        .collect()
}

fn resolve(
    world: &World,
    from: collect::Viewer,
    root: PathRoot,
    segments: &[&str],
    last: Namespace,
) -> Result<crate::ResolvedPath, crate::ResolveFault> {
    let path = raw_path(from.file, root, segments);
    Resolver::new(&world.crates).resolve_path(&from, &path, last)
}

fn value(
    world: &World,
    root: PathRoot,
    segments: &[&str],
) -> Result<crate::ResolvedPath, crate::ResolveFault> {
    resolve(world, world.viewer_main(), root, segments, Namespace::Value)
}

// ---- roots ----

#[test]
fn crate_alone_is_the_crate() {
    let world = World::new();

    let resolved = value(&world, PathRoot::Crate, &[]).expect("resolves");

    assert_eq!(resolved.res, Res::Crate(world.app));
    assert!(resolved.tail.is_empty());
}

#[test]
fn crate_this_alone_is_the_package_of_the_viewer() {
    let world = World::new();

    let resolved = resolve(
        &world,
        world.viewer_shapes_a(),
        PathRoot::ThisPackage,
        &[],
        Namespace::Value,
    )
    .expect("resolves");

    assert_eq!(
        resolved.res,
        Res::Package {
            krate: world.app,
            package: world.shapes
        }
    );
}

#[test]
fn a_package_is_reached_by_the_names_of_its_folders() {
    let world = World::new();

    let shapes = value(&world, PathRoot::Crate, &["shapes"]).expect("resolves");
    let deep = value(&world, PathRoot::Crate, &["shapes", "deep"]).expect("resolves");

    assert_eq!(
        shapes.res,
        Res::Package {
            krate: world.app,
            package: world.shapes
        }
    );
    assert_eq!(
        deep.res,
        Res::Package {
            krate: world.app,
            package: world.deep
        }
    );
}

#[test]
fn crate_this_starts_at_the_package_of_the_viewer() {
    let world = World::new();

    let from_root = resolve(
        &world,
        world.viewer_main(),
        PathRoot::ThisPackage,
        &["net", "connect"],
        Namespace::Value,
    )
    .expect("resolves");
    let from_shapes = resolve(
        &world,
        world.viewer_shapes_a(),
        PathRoot::ThisPackage,
        &["deep"],
        Namespace::Value,
    )
    .expect("resolves");

    assert_eq!(from_root.res, Res::Definition(world.connect));
    assert_eq!(
        from_shapes.res,
        Res::Package {
            krate: world.app,
            package: world.deep
        }
    );
}

#[test]
fn crate_this_does_not_see_a_package_of_a_sibling() {
    let world = World::new();

    let fault = resolve(
        &world,
        world.viewer_shapes_a(),
        PathRoot::ThisPackage,
        &["net", "connect"],
        Namespace::Value,
    )
    .expect_err("`net` is a child of the root, not of `shapes`");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownPackage { ref name } if &**name == "net")
    );
}

#[test]
fn extern_starts_at_the_crate_named_by_its_first_segment() {
    let world = World::new();

    let alone = value(&world, PathRoot::Extern, &["std"]).expect("resolves");
    let item = value(&world, PathRoot::Extern, &["std", "prelude", "max"]).expect("resolves");

    assert_eq!(alone.res, Res::Crate(world.std));
    assert_eq!(item.res, Res::Definition(world.max));
}

#[test]
fn an_unknown_extern_crate_is_reported_at_its_name() {
    let world = World::new();
    let from = world.viewer_main();

    let fault = resolve(
        &world,
        from,
        PathRoot::Extern,
        &["nothere", "f"],
        Namespace::Value,
    )
    .expect_err("not a dependency");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownCrate { ref name } if &**name == "nothere")
    );
    assert_eq!(fault.span, line(from.file, 1));
}

#[test]
fn extern_without_a_name_is_no_path() {
    let world = World::new();

    let fault = value(&world, PathRoot::Extern, &[]).expect_err("needs a crate name");

    assert!(matches!(fault.kind, ResolveFaultKind::PathNotValue));
}

// ---- packages and items ----

#[test]
fn an_item_of_a_package_is_found() {
    let world = World::new();

    let resolved = value(&world, PathRoot::Crate, &["shapes", "area"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.area));
    assert!(resolved.tail.is_empty());
}

#[test]
fn the_tests_folder_is_a_package_of_the_root() {
    let world = World::new();

    let resolved = value(&world, PathRoot::Crate, &["tests", "helper"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.test_helper));
}

#[test]
fn a_missing_package_before_more_segments_is_an_unknown_package() {
    let world = World::new();
    let from = world.viewer_main();

    let fault = value(&world, PathRoot::Crate, &["nowhere", "f"]).expect_err("no such package");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownPackage { ref name } if &**name == "nowhere")
    );
    assert_eq!(fault.span, line(from.file, 1));
}

#[test]
fn a_missing_last_segment_is_an_unknown_item_at_that_segment() {
    let world = World::new();
    let from = world.viewer_main();

    let fault = value(&world, PathRoot::Crate, &["shapes", "nothing"]).expect_err("no such item");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownItem { ref name } if &**name == "nothing")
    );
    assert_eq!(fault.span, line(from.file, 2));
}

#[test]
fn the_last_segment_picks_the_namespace_it_is_asked_for() {
    let world = World::new();
    let from = world.viewer_main();

    let of_type = resolve(
        &world,
        from,
        PathRoot::Crate,
        &["shapes", "Point"],
        Namespace::Type,
    )
    .expect("type");
    let of_value = resolve(
        &world,
        from,
        PathRoot::Crate,
        &["shapes", "Point"],
        Namespace::Value,
    )
    .expect("value");

    assert_eq!(of_type.res, Res::Definition(world.point_type));
    assert_eq!(of_value.res, Res::Definition(world.point_function));
}

#[test]
fn a_type_is_no_value_and_a_function_is_no_type() {
    let world = World::new();
    let from = world.viewer_main();

    let type_as_value = resolve(
        &world,
        from,
        PathRoot::Crate,
        &["shapes", "Vec2"],
        Namespace::Value,
    );
    let function_as_type = resolve(
        &world,
        from,
        PathRoot::Crate,
        &["shapes", "area"],
        Namespace::Type,
    );

    assert!(matches!(
        type_as_value.expect_err("fault").kind,
        ResolveFaultKind::UnknownItem { .. }
    ));
    assert!(matches!(
        function_as_type.expect_err("fault").kind,
        ResolveFaultKind::UnknownItem { .. }
    ));
}

#[test]
fn a_name_before_members_is_looked_up_as_a_type_first() {
    let world = World::new();

    let resolved =
        value(&world, PathRoot::Crate, &["shapes", "Point", "origin"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.point_type));
    assert_eq!(names(&resolved), ["origin"]);
}

// ---- privacy ----

#[test]
fn a_private_item_is_a_private_item_from_another_file() {
    let world = World::new();
    let from = world.viewer_main();

    let fault = value(&world, PathRoot::Crate, &["shapes", "hidden"]).expect_err("private");

    assert!(
        matches!(fault.kind, ResolveFaultKind::PrivateItem { ref name } if &**name == "hidden")
    );
    assert_eq!(fault.span, line(from.file, 2));
}

#[test]
fn a_private_item_is_found_from_its_own_file_and_not_from_its_neighbour() {
    let world = World::new();

    let own = resolve(
        &world,
        world.viewer_shapes_a(),
        PathRoot::Crate,
        &["shapes", "hidden"],
        Namespace::Value,
    );
    let neighbour = resolve(
        &world,
        world.viewer_shapes_b(),
        PathRoot::Crate,
        &["shapes", "hidden"],
        Namespace::Value,
    );

    assert_eq!(own.expect("own file").res, Res::Definition(world.hidden));
    assert!(matches!(
        neighbour.expect_err("neighbour").kind,
        ResolveFaultKind::PrivateItem { .. }
    ));
}

#[test]
fn a_pub_this_item_is_private_from_another_package() {
    let world = World::new();

    let from_package = resolve(
        &world,
        world.viewer_shapes_b(),
        PathRoot::Crate,
        &["shapes", "internal"],
        Namespace::Value,
    );
    let from_root = value(&world, PathRoot::Crate, &["shapes", "internal"]);

    assert_eq!(
        from_package.expect("same package").res,
        Res::Definition(world.internal)
    );
    assert!(matches!(
        from_root.expect_err("other package").kind,
        ResolveFaultKind::PrivateItem { .. }
    ));
}

#[test]
fn a_pub_crate_item_of_another_crate_is_private() {
    let world = World::new();

    let public = value(&world, PathRoot::Extern, &["std", "prelude", "max"]);
    let crate_only = value(&world, PathRoot::Extern, &["std", "prelude", "internal"]);

    assert_eq!(public.expect("pub").res, Res::Definition(world.max));
    assert!(matches!(
        crate_only.expect_err("pub(crate)").kind,
        ResolveFaultKind::PrivateItem { .. }
    ));
}

// ---- members ----

#[test]
fn a_variant_is_a_member_of_its_enum() {
    let world = World::new();

    let resolved =
        value(&world, PathRoot::Crate, &["shapes", "Shape", "Square"]).expect("resolves");

    assert!(matches!(resolved.res, Res::Definition(id) if id != world.shape));
    assert!(resolved.tail.is_empty());
}

#[test]
fn a_variant_wins_over_a_method_of_the_same_name() {
    let world = World::new();

    let resolved =
        value(&world, PathRoot::Crate, &["shapes", "Shape", "Circle"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.circle));
    assert_ne!(resolved.res, Res::Definition(world.circle_method));
}

#[test]
fn a_method_is_a_member_of_its_type() {
    let world = World::new();

    let on_enum =
        value(&world, PathRoot::Crate, &["shapes", "Shape", "describe"]).expect("resolves");
    let on_struct = value(&world, PathRoot::Crate, &["shapes", "Config", "new"]).expect("resolves");

    assert_eq!(on_enum.res, Res::Definition(world.describe));
    assert_eq!(on_struct.res, Res::Definition(world.config_new));
}

#[test]
fn a_member_that_is_not_known_stays_as_the_tail() {
    let world = World::new();

    let resolved = value(
        &world,
        PathRoot::Crate,
        &["shapes", "Shape", "fromTrait", "more"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.shape));
    assert_eq!(names(&resolved), ["fromTrait", "more"]);
}

#[test]
fn a_field_is_not_a_path_member() {
    let world = World::new();

    let resolved = value(&world, PathRoot::Crate, &["shapes", "Vec2", "size"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.vec2));
    assert_eq!(names(&resolved), ["size"]);
}

#[test]
fn what_follows_a_function_is_the_tail() {
    let world = World::new();

    let resolved = value(&world, PathRoot::Crate, &["shapes", "area", "field"]).expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.area));
    assert_eq!(names(&resolved), ["field"]);
}

#[test]
fn what_follows_a_member_is_the_tail() {
    let world = World::new();

    let resolved = value(
        &world,
        PathRoot::Crate,
        &["shapes", "Shape", "Circle", "radius"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(world.circle));
    assert_eq!(names(&resolved), ["radius"]);
}

#[test]
fn the_tail_keeps_the_spans_of_its_segments() {
    let world = World::new();
    let from = world.viewer_main();

    let resolved = value(&world, PathRoot::Crate, &["shapes", "Vec2", "size"]).expect("resolves");

    assert_eq!(resolved.tail[0].span, line(from.file, 3));
}
