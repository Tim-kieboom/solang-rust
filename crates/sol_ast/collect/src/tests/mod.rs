mod builder;
mod duplicates;
mod lookup;
mod package_clash;
mod packages;
mod path;
mod visualize;
mod walk;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ast::{Crate, CrateId, GlobalContext, Visibility};
use utils::{
    collections::{
        id_arena::IdArena,
        shared_str::{SharedStr, SharedStrFactory},
    },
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

/// The result of parsing and collecting a few files.
pub(crate) struct Collected {
    pub(crate) map: DefMap,
    pub(crate) faults: Vec<crate::CollectFault>,
    files: IdArena<FileId, Arc<Path>>,
}

impl Collected {
    pub(crate) fn file_name(&self, file: FileId) -> String {
        self.files
            .get(file)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub(crate) fn visualized(&self) -> String {
        crate::visualize::map_to_code(&self.map, |file| self.file_name(file))
    }
}

/// Parses `(path, text)` pairs in order and collects them as the crate `app`. The package of a file is its folder.
pub(crate) fn collect_all(sources: &[(&str, &str)]) -> Collected {
    let mut context = GlobalContext::new();
    let mut factory = SharedStrFactory::new();
    let crate_id = context.root();

    let mut files = vec![];
    for (path, text) in sources {
        let id = context.root_crate_mut().insert_file(*path);
        let file = parser::parse_file(text.as_bytes(), id, crate_id, &mut context, &mut factory)
            .unwrap_or_else(|fault| panic!("{path} does not parse: {fault:?}"));
        files.push((PathBuf::from(path), file));
    }
    let parse_faults = &context.root_crate().faults;
    assert!(parse_faults.is_empty(), "{parse_faults:?}");

    let units = files.iter().map(|(path, file)| crate::SourceUnit {
        package: path.parent().expect("a folder"),
        file,
    });
    let (map, faults) = crate::collect_crate(context.root_crate(), "app", units);
    Collected {
        map,
        faults,
        files: context.root_crate().files.clone(),
    }
}
