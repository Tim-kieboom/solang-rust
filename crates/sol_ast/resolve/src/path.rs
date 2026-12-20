use collect::{DefId, DefKind, DefMap, Namespace, PackageIndex, Viewer};
use utils::{collections::shared_str::SharedStr, fault::Faultable, span::Span};

use crate::{Crates, Res, ResolveFault, ResolveFaultKind};

/// How a path starts (GRAMMAR 5.43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRoot {
    /// `crate.a.b`: from the root package of the current crate.
    Crate,
    /// `crate.this.a`: from the package of the file the path is written in.
    ThisPackage,
    /// `extern.name.a`: the first segment is the name of a dependency.
    Extern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSegment {
    pub name: SharedStr,
    pub span: Span,
}

/// A path as the parser read it: a root and the dotted names after it, none of them looked up yet.
#[derive(Debug, Clone)]
pub struct RawPath {
    pub root: PathRoot,
    /// The whole path, for a fault that is about the path itself.
    pub span: Span,
    pub segments: Vec<PathSegment>,
}

/// What a path names, and the segments after it that names alone cannot decide: a method of a trait impl, a field,
/// a member of a value. Typeck resolves the tail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPath {
    pub res: Res,
    pub tail: Vec<PathSegment>,
}

/// Looks names up in the [`DefMap`]s of the crates.
#[derive(Debug, Clone, Copy)]
pub struct Resolver<'a> {
    crates: &'a Crates,
}

impl<'a> Resolver<'a> {
    pub fn new(crates: &'a Crates) -> Self {
        Self { crates }
    }

    /// Walks `path` as written in the file of `from`: the packages first (one per folder), then one item, then the
    /// members of that item as far as the [`DefMap`] knows them (a variant before a method). `last` is the
    /// namespace of the item when it is the last segment; before more segments an item is a type if there is one,
    /// else a value.
    pub fn resolve_path(
        &self,
        from: &Viewer,
        path: &RawPath,
        last: Namespace,
    ) -> Result<ResolvedPath, ResolveFault> {
        let current = self.crates.get(from.krate).ok_or_else(|| {
            fault(
                ResolveFaultKind::UnknownCrate {
                    name: "this crate".into(),
                },
                path.span,
            )
        })?;

        let (map, mut package, segments, mut at_crate_root) = match path.root {
            PathRoot::Crate => (current, current.root_package(), &path.segments[..], true),
            PathRoot::ThisPackage => (current, Some(from.package), &path.segments[..], false),
            PathRoot::Extern => {
                let Some((name, rest)) = path.segments.split_first() else {
                    return Err(fault(ResolveFaultKind::PathNotValue, path.span));
                };
                let Some(map) = self.crates.by_name(&name.name) else {
                    return Err(fault(unknown_crate(name), name.span));
                };
                (map, map.root_package(), rest, true)
            }
        };

        let mut position = 0;
        while let Some(segment) = segments.get(position) {
            let Some(parent) = package else {
                return Err(fault(unknown_package(segment), segment.span));
            };
            let Some(child) = map.child_package(parent, &segment.name) else {
                break;
            };
            package = Some(child);
            at_crate_root = false;
            position += 1;
        }

        let Some(segment) = segments.get(position) else {
            return Ok(ResolvedPath {
                res: match (at_crate_root, package) {
                    (false, Some(package)) => Res::Package {
                        krate: map.krate(),
                        package,
                    },
                    _ => Res::Crate(map.krate()),
                },
                tail: vec![],
            });
        };
        let Some(package) = package else {
            return Err(fault(unknown_package(segment), segment.span));
        };

        let more_follow = position + 1 < segments.len();
        let item = find_item(map, package, segment, from, last, more_follow)?;
        let (id, next) = walk_members(map, item, &segments[position + 1..], from)?;

        Ok(ResolvedPath {
            res: Res::Definition(id),
            tail: segments[position + 1 + next..].to_vec(),
        })
    }
}

fn find_item(
    map: &DefMap,
    package: PackageIndex,
    segment: &PathSegment,
    from: &Viewer,
    last: Namespace,
    more_follow: bool,
) -> Result<DefId, ResolveFault> {
    let namespaces = if more_follow {
        &[Namespace::Type, Namespace::Value][..]
    } else {
        std::slice::from_ref(&last)
    };

    let mut seen_but_hidden = false;
    for namespace in namespaces {
        if let Some(id) = map.lookup(package, *namespace, &segment.name, from).first() {
            return Ok(*id);
        }
        seen_but_hidden |= !map.named(package, *namespace, &segment.name).is_empty();
    }

    let kind = match (seen_but_hidden, more_follow) {
        (true, _) => ResolveFaultKind::PrivateItem {
            name: segment.name.to_string().into_boxed_str(),
        },
        (false, true) => unknown_package(segment),
        (false, false) => ResolveFaultKind::UnknownItem {
            name: segment.name.to_string().into_boxed_str(),
        },
    };
    Err(fault(kind, segment.span))
}

/// Follows `rest` into the members of `item` while there are some. Returns the last definition reached and how many
/// segments it used.
fn walk_members(
    map: &DefMap,
    item: DefId,
    rest: &[PathSegment],
    from: &Viewer,
) -> Result<(DefId, usize), ResolveFault> {
    let mut current = item;
    let mut used = 0;

    while let Some(segment) = rest.get(used) {
        let Some(definition) = map.definition(current) else {
            break;
        };
        if !has_path_members(definition.kind) {
            break;
        }

        let mut candidates: Vec<&collect::Definition> = map
            .members_of(current)
            .iter()
            .filter_map(|id| map.definition(*id))
            .filter(|member| is_path_member(member.kind) && member.name == segment.name)
            .collect();
        // a variant is a value of the enum, so it wins over a method of the same name
        candidates.sort_by_key(|member| member.kind != DefKind::Variant);

        let Some(first) = candidates.first() else {
            break;
        };
        let Some(visible) = candidates.iter().find(|member| member.is_visible_to(from)) else {
            return Err(fault(
                ResolveFaultKind::PrivateItem {
                    name: first.name.to_string().into_boxed_str(),
                },
                segment.span,
            ));
        };

        current = visible.id;
        used += 1;
    }

    Ok((current, used))
}

/// Only a type has members a path can name.
fn has_path_members(kind: DefKind) -> bool {
    matches!(
        kind,
        DefKind::Struct | DefKind::Union | DefKind::Enum | DefKind::Trait | DefKind::TypeAlias
    )
}

/// A field needs a value to read it from, so it is no path member.
fn is_path_member(kind: DefKind) -> bool {
    matches!(
        kind,
        DefKind::Variant
            | DefKind::Method
            | DefKind::Cast
            | DefKind::TraitMethod
            | DefKind::AssociatedType
    )
}

fn unknown_crate(segment: &PathSegment) -> ResolveFaultKind {
    ResolveFaultKind::UnknownCrate {
        name: segment.name.to_string().into_boxed_str(),
    }
}

fn unknown_package(segment: &PathSegment) -> ResolveFaultKind {
    ResolveFaultKind::UnknownPackage {
        name: segment.name.to_string().into_boxed_str(),
    }
}

fn fault(kind: ResolveFaultKind, span: Span) -> ResolveFault {
    ResolveFault::new_error(kind, span)
}
