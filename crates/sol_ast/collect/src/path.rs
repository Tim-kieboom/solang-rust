use std::fmt::Display;

use utils::collections::shared_str::SharedStr;

use crate::DefKind;

/// What a segment of a path names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SegmentKind {
    Package,
    /// An item in the type namespace.
    Type,
    /// An item in the value namespace.
    Value,
    Member(DefKind),
    Impl,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DefPathSegment {
    kind: SegmentKind,
    /// Empty for an impl block.
    name: SharedStr,
    /// 0 for the first definition with this path, 1 for the next one, and so on. It keeps two impl blocks of a
    /// type, and two definitions of one name (a fault, but still two definitions), apart.
    disambiguator: u32,
}

impl DefPathSegment {
    pub fn kind(&self) -> SegmentKind {
        self.kind
    }

    pub fn name(&self) -> &SharedStr {
        &self.name
    }

    pub fn disambiguator(&self) -> u32 {
        self.disambiguator
    }
}

/// The name of a definition that does not depend on the order of the files: the crate, the package folders and
/// the names down to the definition. Faults print it, and a cache can use it as a key.
///
/// It is written the way GRAMMAR writes paths: `app.net.Client::connect`, `app.net.Client::{impl#0}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DefPath {
    krate: SharedStr,
    segments: Vec<DefPathSegment>,
}

impl DefPath {
    pub fn krate(&self) -> &SharedStr {
        &self.krate
    }

    pub fn segments(&self) -> &[DefPathSegment] {
        &self.segments
    }

    pub fn new(krate: SharedStr) -> Self {
        Self {
            krate,
            segments: vec![],
        }
    }

    pub fn child(&self, kind: SegmentKind, name: SharedStr) -> Self {
        let mut path = self.clone();
        path.segments.push(DefPathSegment {
            kind,
            name,
            disambiguator: 0,
        });
        path
    }

    pub(crate) fn with_last_disambiguator(mut self, disambiguator: u32) -> Self {
        if let Some(last) = self.segments.last_mut() {
            last.disambiguator = disambiguator;
        }
        self
    }
}

impl Display for DefPath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.krate)?;
        for segment in &self.segments {
            match segment.kind {
                SegmentKind::Package | SegmentKind::Type | SegmentKind::Value => {
                    write!(formatter, ".{}", &*segment.name)?;
                }
                SegmentKind::Member(_) => write!(formatter, "::{}", &*segment.name)?,
                SegmentKind::Impl => {
                    write!(formatter, "::{{impl#{}}}", segment.disambiguator)?;
                    continue;
                }
            }

            if segment.disambiguator > 0 {
                write!(formatter, "#{}", segment.disambiguator)?;
            }
        }
        Ok(())
    }
}
