use ast::CrateId;
use collect::{DefId, DefKind, DefMap, ImportRecord, Namespace, PackageIndex, Viewer};
use faults::Faultable;
use utils::{collections::shared_str::SharedStr, span::Span};
use vocab::Ident;

use crate::scope::{Ask, Edge, Found, Lookup};
use crate::{Attached, Crates, ImportResolution, Owner, Res, ResolveFault, ResolveFaultKind, Slot};

/// How a path starts (GRAMMAR 5.43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRoot {
    /// `crate.a.b`: from the root package of the current crate.
    Crate,
    /// `crate.this.a`: from the package of the file the path is written in.
    ThisPackage,
    /// `extern.name.a`: the first segment is the name of a dependency.
    Extern,
    /// `Shape.Circle`, `queue.push`: the first segment is a name of the scope of the file (its own items, an
    /// import, the prelude). A bare name is never a package unless an import bound it.
    Name,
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

impl RawPath {
    /// The path a dotted name of a type is, which the parser keeps as one string: `crate.a.T`, `extern.a.T`,
    /// or `util.T` starting at a name in scope.
    pub fn dotted(name: &str, span: Span) -> Self {
        let roots = [
            ("crate.this.", PathRoot::ThisPackage),
            ("crate.", PathRoot::Crate),
            ("extern.", PathRoot::Extern),
        ];
        let (root, rest) = roots
            .into_iter()
            .find_map(|(prefix, root)| Some((root, name.strip_prefix(prefix)?)))
            .unwrap_or((PathRoot::Name, name));
        let segments = rest
            .split('.')
            .map(|name| PathSegment {
                name: SharedStr::new(name),
                span,
            })
            .collect();
        Self {
            root,
            span,
            segments,
        }
    }
}

/// Looks names up in the [`DefMap`]s of the crates.
#[derive(Debug, Clone)]
pub struct Resolver<'a> {
    pub(crate) crates: &'a Crates,
    /// The members the current crate attached to types of other packages, see [`Resolver::attach_members`].
    attached: Option<&'a Attached>,
    /// see [`Resolver::enter_block`]
    block_imports: Vec<&'a ImportRecord>,
}

impl<'a> Resolver<'a> {
    /// The definition `id`, of this crate or of one it uses.
    pub fn definition(&self, id: DefId) -> Option<&'a collect::Definition> {
        self.crates.definition(id)
    }

    pub fn new(crates: &'a Crates) -> Self {
        Self {
            crates,
            attached: None,
            block_imports: Vec::new(),
        }
    }

    /// The same resolver, with the members of `attached` counted as members of their types in paths
    /// (`Point.length` where `length` is written outside the package of `Point`).
    pub fn with_attached(self, attached: &'a Attached) -> Self {
        Self {
            attached: Some(attached),
            ..self
        }
    }

    /// Looks up with the imports of a body as well (GRAMMAR 4.5), until [`Resolver::leave_block`] is told how
    /// many this added.
    pub fn enter_block(&mut self, imports: &'a [ImportRecord]) -> usize {
        self.block_imports.extend(imports);
        imports.len()
    }

    pub fn leave_block(&mut self, added: usize) {
        let kept = self.block_imports.len().saturating_sub(added);
        self.block_imports.truncate(kept);
    }

    /// The faults of the imports of a body, and the names they bind.
    pub fn check_block_imports(
        &self,
        from: &Viewer,
        imports: &'a [ImportRecord],
    ) -> (Vec<ResolveFault>, Vec<Ident>) {
        let records: Vec<_> = imports.iter().collect();
        self.lookup().check_block_imports(from, &records)
    }

    fn lookup(&self) -> Lookup<'a> {
        Lookup::new(self.crates).with_block_imports(self.block_imports.clone())
    }

    /// What `name` means in the file of `from`: an item of its package, an import, then the prelude. `None` when
    /// nothing binds it. `span` is where the name is used. Imports are resolved on the way, so a broken import
    /// that binds this name is a fault.
    pub fn lookup_name(
        &self,
        from: &Viewer,
        slot: Slot,
        name: &SharedStr,
        span: Span,
    ) -> Result<Option<Res>, ResolveFault> {
        self.lookup().scope(from, slot, name, span)
    }

    /// Whether a local called `name` in the file of `from` would hide an item (GRAMMAR 4.1).
    pub fn hides_item(&self, from: &Viewer, name: &SharedStr, span: Span) -> bool {
        self.lookup().hides_item(from, name, span)
    }

    /// Whether an item declared inside a body may not be called `name`, which would hide an item (GRAMMAR 4.5).
    pub fn hides_any_item(&self, from: &Viewer, name: &SharedStr, span: Span) -> bool {
        // what a block around imports may be hidden by an item
        Lookup::new(self.crates).hides_any_item(from, name, span)
    }

    /// What every import of `krate` resolved to, name by name and slot by slot, in the order of the imports. An
    /// import that binds no name is left out.
    pub fn import_resolutions(&self, krate: CrateId) -> Vec<ImportResolution> {
        Lookup::new(self.crates).import_resolutions(krate)
    }

    /// Every fault of the imports of `krate`, found by resolving each of them once, used or not.
    pub fn check_imports(&self, krate: CrateId) -> Vec<ResolveFault> {
        Lookup::new(self.crates).check_imports(krate)
    }

    /// For a member type of any crate, the number of type parameters it has from its owner.
    pub fn member_generics(&self, id: DefId) -> Option<usize> {
        self.crates.get(id.krate())?.member_generics(id)
    }

    /// Follows `segments` into the members of `item`, which the caller looked up by its own rules (a type
    /// declared inside a body).
    pub fn resolve_members(
        &self,
        from: &Viewer,
        item: DefId,
        segments: &[PathSegment],
    ) -> Result<ResolvedPath, ResolveFault> {
        let (id, used) = self.walk_members(item, segments, from)?;
        Ok(ResolvedPath {
            res: Res::Definition(id),
            tail: segments[used..].to_vec(),
        })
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
        let mut lookup = self.lookup();
        let current = self.crates.get(from.krate).ok_or_else(|| {
            fault(
                ResolveFaultKind::UnknownCrate {
                    name: "this crate".into(),
                },
                path.span,
            )
        })?;

        let (mut map, mut package, segments, mut at_crate_root) = match path.root {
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
            PathRoot::Name => {
                let Some((first, rest)) = path.segments.split_first() else {
                    return Err(fault(ResolveFaultKind::PathNotValue, path.span));
                };
                match self.name_root(&mut lookup, from, first, !rest.is_empty(), last)? {
                    Res::Package { krate, package } => {
                        let map = self.crates.get(krate).ok_or_else(|| {
                            fault(
                                ResolveFaultKind::UnknownCrate {
                                    name: "this crate".into(),
                                },
                                first.span,
                            )
                        })?;
                        (map, Some(package), rest, false)
                    }
                    Res::Definition(id) => {
                        let (id, used) = self.walk_members(id, rest, from)?;
                        return Ok(ResolvedPath {
                            res: Res::Definition(id),
                            tail: rest[used..].to_vec(),
                        });
                    }
                    Res::Crate(krate) => {
                        let map = self.crates.get(krate).ok_or_else(|| {
                            fault(
                                ResolveFaultKind::UnknownCrate {
                                    name: "this crate".into(),
                                },
                                first.span,
                            )
                        })?;
                        (map, map.root_package(), rest, true)
                    }
                }
            }
        };

        let mut position = 0;
        while let Some(segment) = segments.get(position) {
            let Some(parent) = package else {
                return Err(fault(unknown_package(segment), segment.span));
            };
            if let Some(child) = map.child_package(parent, &segment.name) {
                package = Some(child);
            } else if let Some((child_map, child)) =
                self.reexported_package(&mut lookup, map, parent, segment, from)?
            {
                // `pub import .tools.visualize` makes `visualize` a package of this one (review R4)
                (map, package) = (child_map, Some(child));
            } else {
                break;
            }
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
        let place = if more_follow {
            Position::Inner
        } else {
            Position::Last(last)
        };
        let item = find_item(&mut lookup, map, package, segment, from, place)?;
        let (id, next) = self.walk_members(item, &segments[position + 1..], from)?;

        Ok(ResolvedPath {
            res: Res::Definition(id),
            tail: segments[position + 1 + next..].to_vec(),
        })
    }

    /// What the first segment of a [`PathRoot::Name`] path means. Before more segments it is a type if there is
    /// one, else a value, else a package that an import bound.
    fn name_root(
        &self,
        lookup: &mut Lookup<'a>,
        from: &Viewer,
        first: &PathSegment,
        more_follow: bool,
        last: Namespace,
    ) -> Result<Res, ResolveFault> {
        let slots = if more_follow {
            vec![Slot::Type, Slot::Value, Slot::Package]
        } else {
            vec![Slot::from(last)]
        };

        for slot in slots {
            if let Some(res) = lookup.scope(from, slot, &first.name, first.span)? {
                return Ok(res);
            }
        }
        let name = first.name.to_string().into_boxed_str();
        Err(fault(ResolveFaultKind::UnknownName { name }, first.span))
    }

    /// Follows `rest` into the members of `item` while there are some. Returns the last definition reached and how
    /// many segments it used. The members are read from the crate of the item, which is not the crate of the path
    /// when the item was re-exported.
    fn walk_members(
        &self,
        item: DefId,
        rest: &[PathSegment],
        from: &Viewer,
    ) -> Result<(DefId, usize), ResolveFault> {
        let mut current = item;
        let mut used = 0;

        while let Some(segment) = rest.get(used) {
            let Some(map) = self.crates.get(current.krate()) else {
                break;
            };
            let Some(definition) = map.definition(current) else {
                break;
            };
            if !has_path_members(definition.kind()) {
                break;
            }

            let owner = Owner::Definition(current);
            let attached = self
                .attached
                .into_iter()
                .flat_map(|attached| attached.members_of(&owner));
            let mut candidates: Vec<&collect::Definition> = map
                .members_of(current)
                .iter()
                .copied()
                .chain(attached)
                .filter_map(|id| self.crates.definition(id))
                .filter(|member| is_path_member(member.kind()) && *member.name() == segment.name)
                .collect();
            // a variant is a value of the enum, so it wins over a method of the same name
            candidates.sort_by_key(|member| member.kind() != DefKind::Variant);

            let Some(first) = candidates.first() else {
                break;
            };
            let Some(visible) = candidates.iter().find(|member| member.is_visible_to(from)) else {
                return Err(fault(
                    ResolveFaultKind::PrivateItem {
                        name: first.name().to_string().into_boxed_str(),
                    },
                    segment.span,
                ));
            };

            current = visible.id();
            used += 1;
        }

        Ok((current, used))
    }
}

impl<'a> Resolver<'a> {
    /// The package a `pub import` of `parent` binds under the name of `segment`, if there is one `from` can use.
    fn reexported_package(
        &self,
        lookup: &mut Lookup<'a>,
        map: &'a DefMap,
        parent: PackageIndex,
        segment: &PathSegment,
        from: &Viewer,
    ) -> Result<Option<(&'a DefMap, PackageIndex)>, ResolveFault> {
        let ask = Ask {
            slot: Slot::Package,
            name: &segment.name,
            viewer: from,
            span: segment.span,
        };
        let found = lookup.exported(map, parent, ask, Edge::Explicit)?;
        let Found::Res(Res::Package { krate, package }) = found else {
            return Ok(None);
        };
        Ok(self.crates.get(krate).map(|map| (map, package)))
    }
}

/// Where a segment stands in a path: the last one names an item of a namespace, the others lead to a type
/// or a package.
#[derive(Clone, Copy)]
enum Position {
    Inner,
    Last(Namespace),
}

fn find_item<'crates>(
    lookup: &mut Lookup<'crates>,
    map: &'crates DefMap,
    package: PackageIndex,
    segment: &PathSegment,
    from: &Viewer,
    position: Position,
) -> Result<DefId, ResolveFault> {
    let more_follow = matches!(position, Position::Inner);
    let slots = match position {
        Position::Inner => vec![Slot::Type, Slot::Value],
        Position::Last(namespace) => vec![Slot::from(namespace)],
    };

    let mut seen_but_hidden = false;
    for slot in slots {
        let ask = Ask {
            slot,
            name: &segment.name,
            viewer: from,
            span: segment.span,
        };
        match lookup.exported(map, package, ask, Edge::Explicit)? {
            Found::Res(Res::Definition(id)) => return Ok(id),
            Found::Res(_) => {}
            Found::Hidden => seen_but_hidden = true,
            Found::Missing => {}
        }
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

/// Only a type has members a path can name.
fn has_path_members(kind: DefKind) -> bool {
    matches!(
        kind,
        DefKind::Struct | DefKind::Enum | DefKind::Trait | DefKind::TypeAlias
    )
}

/// A field needs a value to read it from, so it is no path member.
fn is_path_member(kind: DefKind) -> bool {
    matches!(
        kind,
        DefKind::Variant
            // only a member type has an owner
            | DefKind::Struct
            | DefKind::Enum
            | DefKind::TypeAlias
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
