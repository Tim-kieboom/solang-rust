//! Members whose receiver is not a type of their own package: `Point::length()` written in a package that imports
//! `Point`, `int::double()`, `[]u8::head()`. Collect keeps the receiver as written ([`UnattachedMember`]); this
//! finds what it names, with the scope of the file the member is written in.
//!
//! * A type of this crate gets the member, whatever package it is in (GRAMMAR 2.3).
//! * A primitive, a structural type (`[]u8`, `&T`, ...) and a type of another crate are not this crate's to extend:
//!   a method on them is an [`OrphanMethod`](ResolveFaultKind::OrphanMethod), except a `Private` or `PubCrate` one
//!   (it cannot clash with another crate's) and anything written in `std` itself.
//! * A plain alias is the type it names (`type Local := extern.lib.Foreign`): the rule is judged on `Foreign`, and the
//!   member is attached to it. A `distinct` type is a type of its own crate and takes any method (O148).
//! * A receiver that names no type here is [`UnresolvedType`](ResolveFaultKind::UnresolvedType).
//!
//! * A member of this crate with the name of a method `std` already has for the same type wins, and a warning
//!   ([`ShadowsStandardMethod`](ResolveFaultKind::ShadowsStandardMethod)) says so at its declaration.
//!
//! A member that has a fault is not attached.

use std::collections::HashMap;

use ast::{ArrayKind, CrateId, TypeNode, TypeNodeKind, Visibility};
use collect::{
    DefId, DefKind, DefMap, Definition, Namespace, SegmentKind, UnattachedMember, Viewer,
};
use faults::Faultable;
use utils::{collections::shared_str::SharedStr, span::Span};
use vocab::InternalType;

use crate::{RawPath, Res, ResolveFault, ResolveFaultKind, Resolver, Slot};

/// The name of the crate that may extend any type.
const STANDARD_CRATE: &str = "std";

/// What a member was attached to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Owner {
    /// A struct, union, enum or alias, of this crate or of another.
    Definition(DefId),
    Primitive(InternalType),
    /// A type without a name (`[]u8`, `&T`, `(int, str)`), as it is written.
    Structural(Box<str>),
    /// `<T> [..]T`: every slice, and by method lookup every array (GRAMMAR 2.3)
    Slices,
}

#[derive(Debug, Clone)]
pub struct Attachment {
    pub member: DefId,
    pub owner: Owner,
}

/// The unattached members of one crate that found their owner. The ones that could not are faults, reported next to it.
#[derive(Debug, Clone, Default)]
pub struct Attached {
    attachments: Vec<Attachment>,
    /// Indexes into `attachments`, per owner, in definition order.
    by_owner: HashMap<Owner, Vec<usize>>,
}

impl Attached {
    /// In the order the members were defined.
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }

    /// The members this crate attached to `owner`, in the order they were defined. A member is only usable from
    /// where its own visibility reaches ([`Definition::is_visible_to`]).
    pub fn members_of(&self, owner: &Owner) -> impl Iterator<Item = DefId> + '_ {
        self.by_owner
            .get(owner)
            .into_iter()
            .flatten()
            .map(|index| self.attachments[*index].member)
    }

    fn push(&mut self, attachment: Attachment) {
        let index = self.attachments.len();
        self.by_owner
            .entry(attachment.owner.clone())
            .or_default()
            .push(index);
        self.attachments.push(attachment);
    }
}

impl<'crates> Resolver<'crates> {
    /// Attaches every unattached member of `krate` to what its receiver names. What `std` attached is worked out
    /// again on every call: a driver that already has it uses [`Resolver::attach_members_with`].
    pub fn attach_members<F: From<ResolveFault>>(
        &self,
        krate: CrateId,
        faults: &mut Vec<F>,
    ) -> Attached {
        let standard = self.standard_attached(krate);
        self.attach_members_with(
            krate,
            standard.as_ref().map(|(_, attached)| attached),
            faults,
        )
    }

    /// [`Resolver::attach_members`] with the result of attaching the members of `std` (`None` for `std` itself, or
    /// when there is no `std`), so that it is worked out once.
    pub fn attach_members_with<F: From<ResolveFault>>(
        &self,
        krate: CrateId,
        standard_attached: Option<&Attached>,
        faults: &mut Vec<F>,
    ) -> Attached {
        let mut attached = Attached::default();
        let Some(map) = self.crates.get(krate) else {
            return attached;
        };

        let standard = self
            .crates
            .by_name(STANDARD_CRATE)
            .filter(|standard| standard.krate() != krate)
            .zip(standard_attached);

        for unattached in map.unattached() {
            let Some(definition) = map.definition(unattached.id()) else {
                continue;
            };
            match self.attach_one(map, definition, unattached) {
                Ok((attachment, receiver)) => {
                    if let Some(first) =
                        earlier_member(map, &attached, &attachment.owner, definition)
                    {
                        let kind = ResolveFaultKind::DuplicateItem {
                            name: definition.name().to_string().into_boxed_str(),
                            first: Box::new(first.span()),
                        };
                        let fault = ResolveFault::new_error(kind, definition.span());
                        faults.push(fault.with_label(first.span(), "first defined here").into());
                        continue;
                    }
                    if let Some((standard_map, standard_attached)) = standard {
                        let shadowed = self.standard_methods(
                            standard_map,
                            standard_attached,
                            &attachment.owner,
                        );
                        if shadowed.iter().any(|standard_method| {
                            (standard_method.kind() == definition.kind()
                                || standard_method.kind() == DefKind::ImplMethod
                                    && definition.kind() == DefKind::Method)
                                && standard_method.name() == definition.name()
                        }) {
                            let kind = ResolveFaultKind::ShadowsStandardMethod {
                                receiver: receiver.into_boxed_str(),
                                name: definition.name().to_string().into_boxed_str(),
                            };
                            faults.push(ResolveFault::new_warning(kind, definition.span()).into());
                        }
                    }
                    attached.push(attachment);
                }
                Err(fault) => faults.push(fault.into()),
            }
        }
        attached
    }

    /// The `std` crate and what it attached, unless `krate` is `std` itself or there is no `std`.
    fn standard_attached(&self, krate: CrateId) -> Option<(&'crates DefMap, Attached)> {
        let standard = self.crates.by_name(STANDARD_CRATE)?;
        if standard.krate() == krate {
            return None;
        }
        let mut ignored: Vec<ResolveFault> = vec![];
        let attached = self.attach_members(standard.krate(), &mut ignored);
        Some((standard, attached))
    }

    /// The methods and casts `std` has for `owner`: its own members when `owner` is a type of `std`, and what it
    /// attached to it.
    fn standard_methods<'map>(
        &self,
        standard: &'map DefMap,
        attached: &Attached,
        owner: &Owner,
    ) -> Vec<&'map Definition> {
        let own = match owner {
            Owner::Definition(id) if id.krate() == standard.krate() => standard.members_of(*id),
            _ => &[],
        };
        own.iter()
            .copied()
            .chain(attached.members_of(owner))
            .filter_map(|id| standard.definition(id))
            .filter(|member| matches!(member.kind(), DefKind::Method | DefKind::Cast))
            .chain(self.implemented_for(standard, owner))
            .collect()
    }

    /// The methods the impls of `std` write for `owner`: what a trait of `std` gives a type.
    fn implemented_for<'map>(
        &self,
        standard: &'map DefMap,
        owner: &Owner,
    ) -> impl Iterator<Item = &'map Definition> {
        standard
            .definitions()
            .iter()
            .filter(|definition| definition.kind() == DefKind::Impl)
            .filter(|definition| {
                standard.impl_target(definition.id()).is_some_and(|target| {
                    self.owner_of(standard, definition, target.receiver())
                        .is_ok_and(|receiver| receiver.owner == *owner)
                })
            })
            .flat_map(|definition| standard.members_of(definition.id()))
            .filter_map(|&id| standard.definition(id))
    }

    fn attach_one(
        &self,
        map: &DefMap,
        definition: &Definition,
        unattached: &UnattachedMember,
    ) -> Result<(Attachment, String), ResolveFault> {
        if !unattached.block_generics().is_empty()
            && let Some(attached) = self.generic_head(map, definition, unattached)?
        {
            return Ok(attached);
        }

        let Receiver {
            owner,
            label,
            own_type,
        } = self.owner_of(map, definition, unattached.receiver())?;

        let may_extend = own_type
            || &**map.crate_name() == STANDARD_CRATE
            || matches!(
                definition.visibility(),
                Visibility::Private | Visibility::PubCrate
            );
        if !may_extend {
            let kind = ResolveFaultKind::OrphanMethod {
                receiver: label.into_boxed_str(),
            };
            return Err(ResolveFault::new_error(kind, definition.span()));
        }

        Ok((
            Attachment {
                member: unattached.id(),
                owner,
            },
            label,
        ))
    }

    /// What becomes of a member of `<T> Head::{`, when its head is a parameter or an array of one; `None`
    /// for a head that names a type, which is judged as any other (GRAMMAR 2.3).
    fn generic_head(
        &self,
        map: &DefMap,
        definition: &Definition,
        unattached: &UnattachedMember,
    ) -> Result<Option<(Attachment, String)>, ResolveFault> {
        let is_parameter = |node: &TypeNode| match &node.kind {
            TypeNodeKind::Custom(name) => unattached
                .block_generics()
                .iter()
                .any(|it| it.as_str() == &**name),
            _ => false,
        };
        let receiver = unattached.receiver();
        let fault = |kind| Err(ResolveFault::new_error(kind, definition.span()));

        if is_parameter(receiver) {
            return fault(ResolveFaultKind::BlanketInherent);
        }
        let TypeNodeKind::Array { kind, element, .. } = &receiver.kind else {
            return Ok(None);
        };
        if !is_parameter(element) {
            return Ok(None);
        }
        if &**map.crate_name() != STANDARD_CRATE {
            return fault(ResolveFaultKind::ForeignInherent);
        }
        if !matches!(kind, ArrayKind::Unsized) {
            return Ok(None);
        }
        let attachment = Attachment {
            member: unattached.id(),
            owner: Owner::Slices,
        };
        Ok(Some((attachment, "[..]T".to_string())))
    }

    /// What the receiver names, how to call it in a message, and whether it belongs to the crate of the member.
    fn owner_of(
        &self,
        map: &DefMap,
        definition: &Definition,
        receiver: &TypeNode,
    ) -> Result<Receiver, ResolveFault> {
        let home = Home {
            map,
            package: definition.package(),
            file: definition.file(),
        };
        self.owner_in(map.krate(), definition, home, receiver, 0)
    }

    /// [`Resolver::owner_of`] for a type written in `home`. `member_krate` is the crate of the member, which
    /// decides whether the owner is its own: it stays the same while a plain alias is followed into another crate.
    fn owner_in(
        &self,
        member_krate: CrateId,
        definition: &Definition,
        home: Home<'_>,
        receiver: &TypeNode,
        depth: usize,
    ) -> Result<Receiver, ResolveFault> {
        match &receiver.kind {
            TypeNodeKind::Internal(primitive) => Ok(Receiver {
                owner: Owner::Primitive(*primitive),
                label: primitive.as_str().to_string(),
                own_type: false,
            }),
            TypeNodeKind::Custom(name) | TypeNodeKind::Generic { name, .. } => {
                self.named_owner(member_krate, definition, home, (name, receiver.span), depth)
            }
            _ => {
                // a receiver whose text is unknown must not share an owner with another one
                let text = receiver_text(definition).ok_or_else(|| {
                    let kind = ResolveFaultKind::UnresolvedType {
                        name: "this receiver".into(),
                        receiver: Box::new(receiver.span),
                    };
                    ResolveFault::new_error(kind, definition.span())
                })?;
                Ok(Receiver {
                    owner: Owner::Structural(text.clone().into()),
                    label: text,
                    own_type: false,
                })
            }
        }
    }

    fn named_owner(
        &self,
        member_krate: CrateId,
        definition: &Definition,
        home: Home<'_>,
        (name, written): (&SharedStr, Span),
        depth: usize,
    ) -> Result<Receiver, ResolveFault> {
        let viewer = Viewer {
            krate: home.map.krate(),
            package: home.package,
            file: home.file,
        };
        let res = if name.contains('.') {
            // `util.Point`, `crate.a.Point`: what is left over after the walk names no type
            let path = RawPath::dotted(name, definition.span());
            let resolved = self.resolve_path(&viewer, &path, Namespace::Type)?;
            resolved.tail.is_empty().then_some(resolved.res)
        } else {
            self.lookup_name(&viewer, Slot::Type, name, definition.span())?
        };
        let found = res.and_then(|res| match res {
            Res::Definition(id) => self.crates.definition(id).map(|found| (id, found)),
            _ => None,
        });

        let unresolved = || {
            let kind = ResolveFaultKind::UnresolvedType {
                name: (&**name).into(),
                receiver: Box::new(written),
            };
            ResolveFault::new_error(kind, definition.span())
        };
        let Some((id, found)) =
            found.filter(|(_, found)| found.kind().namespace() == Some(Namespace::Type))
        else {
            return Err(unresolved());
        };

        // a plain alias is the type it names, so the orphan rule is judged on that one (GRAMMAR 2.3, O148);
        // a `distinct` type is a type of its own crate. A structural target has no name to attach to here.
        if found.kind() == DefKind::TypeAlias
            && let Some(target) = self
                .crates
                .get(id.krate())
                .and_then(|map| map.alias_target(id))
            && !target.is_distinct()
            && !matches!(target.ty().kind, TypeNodeKind::Array { .. })
        {
            if depth >= MAX_ALIAS_DEPTH {
                return Err(unresolved());
            }
            let map = self.crates.get(id.krate()).ok_or_else(unresolved)?;
            let alias_home = Home {
                map,
                package: found.package(),
                file: found.file(),
            };
            return self.owner_in(member_krate, definition, alias_home, target.ty(), depth + 1);
        }

        Ok(Receiver {
            owner: Owner::Definition(id),
            label: found.name().to_string(),
            own_type: id.krate() == member_krate,
        })
    }
}

/// What the receiver of a member names.
struct Receiver {
    owner: Owner,
    /// How a message calls it.
    label: String,
    /// Does it belong to the crate of the member?
    own_type: bool,
}

/// The file a type is written in: its names are looked up from there.
#[derive(Clone, Copy)]
struct Home<'map> {
    map: &'map DefMap,
    package: collect::PackageIndex,
    file: utils::span::FileId,
}

/// How many plain aliases are followed before the chain is taken for a cycle.
const MAX_ALIAS_DEPTH: usize = 16;

/// The receiver of a member as its path has it: `[]u8` for `app.[]u8::head`.
fn receiver_text(definition: &Definition) -> Option<String> {
    let segments = &definition.path().segments();
    segments
        .len()
        .checked_sub(2)
        .and_then(|at| segments.get(at))
        .filter(|segment| segment.kind() != SegmentKind::Package)
        .map(|segment| segment.name().to_string())
        .filter(|text| !text.is_empty())
}

/// The member of `owner` that `definition` repeats: one this crate attached before, or (for a type of this crate)
/// one the type has in its own package. Fields and casts have no name to clash with (a field and a method of one name
/// is `FieldMethodClash`, later).
fn earlier_member<'map>(
    map: &'map DefMap,
    attached: &Attached,
    owner: &Owner,
    definition: &Definition,
) -> Option<&'map Definition> {
    if definition.kind() == DefKind::Cast {
        return None;
    }

    let own: &[DefId] = match owner {
        Owner::Definition(id) if id.krate() == map.krate() => map.members_of(*id),
        _ => &[],
    };
    own.iter()
        .copied()
        .chain(attached.members_of(owner))
        .filter_map(|id| map.definition(id))
        .find(|member| {
            member.id() != definition.id()
                && member.name() == definition.name()
                && !matches!(member.kind(), DefKind::Cast | DefKind::Field)
        })
}
