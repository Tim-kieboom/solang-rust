mod builder;
mod duplicates;
mod lookup;
mod path;
mod walk;

use std::path::Path;

use ast::{Crate, CrateId, GlobalContext, Visibility};
use utils::{
    collections::shared_str::SharedStr,
    span::{FileId, Span, SpanLine},
};

use crate::{DefId, DefKind, DefMap, DefMapBuilder, NewDefinition, PackageIndex, Viewer};

/// A builder with a few files and packages, the way the stage after the parser will fill it.
pub(crate) struct Fixture {
    pub(crate) builder: DefMapBuilder,
    pub(crate) krate: CrateId,
    files: Crate,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let krate = GlobalContext::new().root();
        Self {
            builder: DefMapBuilder::new(krate, SharedStr::new("app")),
            krate,
            files: Crate::new(krate),
        }
    }

    pub(crate) fn file(&mut self, name: &str) -> FileId {
        self.files.insert_file(name)
    }

    pub(crate) fn package(&mut self, folder: &str) -> PackageIndex {
        self.builder.package(Path::new(folder))
    }

    pub(crate) fn define(&mut self, new: NewDefinition) -> DefId {
        self.builder.define(new)
    }

    pub(crate) fn finish(self) -> (DefMap, Vec<crate::CollectFault>) {
        self.builder.finish()
    }
}

/// A crate id that is not the one of a [`Fixture`].
pub(crate) fn another_crate() -> CrateId {
    GlobalContext::new().add_crate(Crate::new)
}

pub(crate) fn definition(
    kind: DefKind,
    name: &str,
    package: PackageIndex,
    file: FileId,
) -> NewDefinition {
    NewDefinition {
        kind,
        name: SharedStr::new(name),
        visibility: Visibility::Private,
        package,
        file,
        span: line(file, 1),
    }
}

pub(crate) fn line(file: FileId, number: usize) -> Span {
    Span::new_line(
        file,
        SpanLine {
            line: number,
            offset: 0,
        },
    )
}

pub(crate) trait NewDefinitionExt {
    fn visible(self, visibility: Visibility) -> Self;
    fn at(self, line_number: usize) -> Self;
}

impl NewDefinitionExt for NewDefinition {
    fn visible(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }

    fn at(mut self, line_number: usize) -> Self {
        self.span = line(self.file, line_number);
        self
    }
}

pub(crate) fn viewer(krate: CrateId, package: PackageIndex, file: FileId) -> Viewer {
    Viewer {
        krate,
        package,
        file,
    }
}
