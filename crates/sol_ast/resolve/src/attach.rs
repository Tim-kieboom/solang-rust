//! Members whose receiver is not a type of their own package: `Point::length()` written in a package that imports
//! `Point`, `int::double()`, `[]u8::head()`. Collect keeps the receiver as written ([`UnattachedMember`]); this
//! finds what it names, with the scope of the file the member is written in.
//!
//! * A type of this crate gets the member, whatever package it is in (GRAMMAR 2.3).
//! * A primitive, a structural type (`[]u8`, `&T`, ...) and a type of another crate are not this crate's to extend:
//!   a method on them is an [`OrphanMethod`](ResolveFaultKind::OrphanMethod), except a `Private` or `PubCrate` one
//!   (it cannot clash with another crate's) and anything written in `std` itself.
//! * A receiver that names no type here is [`UnresolvedType`](ResolveFaultKind::UnresolvedType).
//!
//! * A member of this crate with the name of a method `std` already has for the same type wins, and a warning
//!   ([`ShadowsStandardMethod`](ResolveFaultKind::ShadowsStandardMethod)) says so at its declaration.
//!
//! A member that has a fault is not attached.

use ast::{CrateId, TypeNode, Visibility};
use collect::{
    DefId, DefKind, DefMap, Definition, Namespace, SegmentKind, UnattachedMember, Viewer,
};
use tokenizer::token::internal_type::InternalType;
use utils::fault::Faultable;

use crate::{Res, ResolveFault, ResolveFaultKind, Resolver, Slot};

/// The name of the crate that may extend any type.
const STANDARD_CRATE: &str = "std";

/// What a member was attached to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// A struct, union, enum or alias, of this crate or of another.
    Definition(DefId),
    Primitive(InternalType),
    /// A type without a name (`[]u8`, `&T`, `(int, str)`), as it is written.
    Structural(Box<str>),
}

#[derive(Debug, Clone)]
pub struct Attachment {
    pub member: DefId,
    pub owner: Owner,
}

/// The unattached members of one crate, attached, and the faults of the ones that could not be.
#[derive(Debug, Clone, Default)]
pub struct Attached {
    attachments: Vec<Attachment>,
}

impl Attached {
    /// In the order the members were defined.
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }

    /// The members this crate attached to `owner`, in the order they were defined. A member is only usable from
    /// where its own visibility reaches ([`Definition::is_visible_to`]).
    pub fn members_of(&self, owner: &Owner) -> Vec<DefId> {
        self.attachments
            .iter()
            .filter(|attachment| &attachment.owner == owner)
            .map(|attachment| attachment.member)
            .collect()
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
            let Some(definition) = map.definition(unattached.id) else {
                continue;
            };
            match self.attach_one(map, definition, unattached) {
                Ok((attachment, receiver)) => {
                    if let Some((standard_map, standard_attached)) = standard {
                        let shadowed = self.standard_methods(
                            standard_map,
                            standard_attached,
                            &attachment.owner,
                        );
                        if shadowed.iter().any(|standard_method| {
                            standard_method.kind == definition.kind
                                && standard_method.name == definition.name
                        }) {
                            let kind = ResolveFaultKind::ShadowsStandardMethod {
                                receiver: receiver.into_boxed_str(),
                                name: definition.name.to_string().into_boxed_str(),
                            };
                            faults.push(ResolveFault::new_warning(kind, definition.span).into());
                        }
                    }
                    attached.attachments.push(attachment);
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
            Owner::Definition(id) if id.krate == standard.krate() => standard.members_of(*id),
            _ => &[],
        };
        own.iter()
            .copied()
            .chain(attached.members_of(owner))
            .filter_map(|id| standard.definition(id))
            .filter(|member| matches!(member.kind, DefKind::Method | DefKind::Cast))
            .collect()
    }

    fn attach_one(
        &self,
        map: &DefMap,
        definition: &Definition,
        unattached: &UnattachedMember,
    ) -> Result<(Attachment, String), ResolveFault> {
        let (owner, label, own_type) = self.owner_of(map, definition, &unattached.receiver)?;

        let may_extend = own_type
            || &**map.crate_name() == STANDARD_CRATE
            || matches!(
                definition.visibility,
                Visibility::Private | Visibility::PubCrate
            );
        if !may_extend {
            let kind = ResolveFaultKind::OrphanMethod {
                receiver: label.into_boxed_str(),
            };
            return Err(ResolveFault::new_error(kind, definition.span));
        }

        Ok((
            Attachment {
                member: unattached.id,
                owner,
            },
            label,
        ))
    }

    /// What the receiver names, how to call it in a message, and whether it belongs to the crate of the member.
    fn owner_of(
        &self,
        map: &DefMap,
        definition: &Definition,
        receiver: &TypeNode,
    ) -> Result<(Owner, String, bool), ResolveFault> {
        match receiver {
            TypeNode::Internal(primitive) => Ok((
                Owner::Primitive(*primitive),
                primitive.as_str().to_string(),
                false,
            )),
            TypeNode::Custom(name) | TypeNode::Generic { name, .. } => {
                self.named_owner(map, definition, name)
            }
            _ => {
                let text = receiver_text(definition);
                Ok((Owner::Structural(text.clone().into()), text, false))
            }
        }
    }

    fn named_owner(
        &self,
        map: &DefMap,
        definition: &Definition,
        name: &str,
    ) -> Result<(Owner, String, bool), ResolveFault> {
        let viewer = Viewer {
            krate: map.krate(),
            package: definition.package,
            file: definition.file,
        };
        let found = self
            .lookup_name(&viewer, Slot::Type, name, definition.span)?
            .and_then(|res| match res {
                Res::Definition(id) => self.crates.definition(id).map(|found| (id, found)),
                _ => None,
            });

        match found {
            Some((id, found)) if found.kind.namespace() == Some(Namespace::Type) => Ok((
                Owner::Definition(id),
                found.name.to_string(),
                id.krate == map.krate(),
            )),
            _ => {
                let kind = ResolveFaultKind::UnresolvedType { name: name.into() };
                Err(ResolveFault::new_error(kind, definition.span))
            }
        }
    }
}

/// The receiver of a member as its path has it: `[]u8` for `app.[]u8::head`.
fn receiver_text(definition: &Definition) -> String {
    let segments = &definition.path.segments;
    segments
        .len()
        .checked_sub(2)
        .and_then(|at| segments.get(at))
        .filter(|segment| segment.kind != SegmentKind::Package)
        .map(|segment| segment.name.to_string())
        .unwrap_or_default()
}
