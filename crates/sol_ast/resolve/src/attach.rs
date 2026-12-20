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
//! A member that has a fault is not attached.

use ast::{CrateId, TypeNode, Visibility};
use collect::{DefId, DefMap, Definition, Namespace, SegmentKind, UnattachedMember, Viewer};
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
    faults: Vec<ResolveFault>,
}

impl Attached {
    /// In the order the members were defined.
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }

    pub fn faults(&self) -> &[ResolveFault] {
        &self.faults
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
    /// Attaches every unattached member of `krate` to what its receiver names.
    pub fn attach_members(&self, krate: CrateId) -> Attached {
        let mut attached = Attached::default();
        let Some(map) = self.crates.get(krate) else {
            return attached;
        };

        for unattached in map.unattached() {
            let Some(definition) = map.definition(unattached.id) else {
                continue;
            };
            match self.attach_one(map, definition, unattached) {
                Ok(attachment) => attached.attachments.push(attachment),
                Err(fault) => attached.faults.push(fault),
            }
        }
        attached
    }

    fn attach_one(
        &self,
        map: &DefMap,
        definition: &Definition,
        unattached: &UnattachedMember,
    ) -> Result<Attachment, ResolveFault> {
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

        Ok(Attachment {
            member: unattached.id,
            owner,
        })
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
