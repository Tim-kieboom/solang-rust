//! What is written in front of a type, a field or a variant that changes what the type holds: `#[repr(..)]`
//! (GRAMMAR 5.31) and `#[if(..)]` (5.11). What is not built is said, not passed over.

use ast::Attribute;

use crate::{Checker, TypeFaultKind};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The bytes of the tag that `#[repr("u8")]` and the like ask for, of an enum with `variants` variants.
    pub(crate) fn written_tag(&mut self, attributes: &[Attribute], variants: usize) -> Option<u64> {
        let mut tag = None;
        for attribute in called(attributes, "repr") {
            let bytes = match attribute.arguments.as_deref() {
                Some([word]) => match &*word.text {
                    "\"u8\"" => Some(1),
                    "\"u16\"" => Some(2),
                    "\"u32\"" => Some(4),
                    "\"u64\"" => Some(8),
                    _ => None,
                },
                _ => None,
            };
            match bytes {
                Some(bytes) if bytes >= 8 || variants as u64 <= 1 << (8 * bytes) => {
                    tag = Some(bytes)
                }
                Some(_) => self.not_built("a `repr` too small for the variants", attribute),
                None => self.not_built("this `repr` of an enum", attribute),
            }
        }
        tag
    }

    /// Reports a `#[repr(..)]` on a struct: its layout is the compiler's so far.
    pub(crate) fn no_representation(&mut self, attributes: &[Attribute]) {
        for attribute in called(attributes, "repr") {
            self.not_built("`repr` on a struct", attribute);
        }
    }

    /// Reports an `#[if(..)]` on a field or a variant, which only an item, a method and an import can have so
    /// far.
    pub(crate) fn no_condition(&mut self, attributes: &[Attribute]) {
        for attribute in called(attributes, "if") {
            self.not_built("`if` on a field or a variant", attribute);
        }
    }

    fn not_built(&mut self, what: &str, attribute: &Attribute) {
        self.report(
            TypeFaultKind::NotYetSupported { what: what.into() },
            attribute.span,
        );
    }
}

fn called<'a>(attributes: &'a [Attribute], name: &str) -> impl Iterator<Item = &'a Attribute> {
    attributes
        .iter()
        .filter(move |attribute| &*attribute.name == name)
}
