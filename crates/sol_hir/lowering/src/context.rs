//! The state shared by every function of one crate.

use std::collections::HashMap;

use ast::{Crate, FunctionKind, StatementKind};
use collect::{DefId, DefKind, DefMap, Viewer};
use faults::Faultable;
use hir::Hir;
use resolve::Resolver;
use utils::span::{FileId, Span};

use crate::{
    LowerFault, LowerFaultKind, SourceFile,
    function::{FunctionSource, Lowerer},
};

/// Where a definition was written: the file, the line and column of its start, and its name.
type Place = (FileId, usize, usize, String);

pub(crate) struct Context<'a> {
    pub(crate) krate: &'a Crate,
    pub(crate) map: &'a DefMap,
    pub(crate) resolver: Resolver<'a>,
    pub(crate) hir: Hir,
    faults: Vec<LowerFault>,
    functions: HashMap<Place, DefId>,
}

impl<'a> Context<'a> {
    pub(crate) fn new(krate: &'a Crate, map: &'a DefMap, resolver: Resolver<'a>) -> Self {
        let functions = map
            .definitions()
            .iter()
            .filter(|definition| {
                matches!(
                    definition.kind(),
                    DefKind::Function | DefKind::Method | DefKind::Cast | DefKind::ImplMethod
                )
            })
            .map(|definition| {
                (
                    place(definition.file(), definition.span(), definition.name()),
                    definition.id(),
                )
            })
            .collect();

        Self {
            krate,
            map,
            resolver,
            hir: Hir::new(krate.id()),
            faults: Vec::new(),
            functions,
        }
    }

    pub(crate) fn fault(&mut self, kind: LowerFaultKind, span: Span) {
        self.faults.push(LowerFault::new_error(kind, span));
    }

    pub(crate) fn finish(self) -> (Hir, Vec<LowerFault>) {
        (self.hir, self.faults)
    }

    pub(crate) fn lower_file(&mut self, source: &SourceFile<'_>) {
        let Some(package) = self.map.package_of_folder(source.package) else {
            self.fault(
                LowerFaultKind::Internal("a file of a package the DefMap does not have".into()),
                Span::new_error(),
            );
            return;
        };
        let viewer = Viewer {
            krate: self.krate.id(),
            package,
            file: source.file.id,
        };

        let krate = self.krate;
        for id in source.file.items.iter() {
            let Ok(statement) = krate.statements().get(*id) else {
                continue;
            };
            let StatementKind::Function(function) = &statement.kind else {
                continue;
            };
            let Ok(function) = krate.functions().get(*function) else {
                continue;
            };

            let signature = &function.signature;
            let name = signature.name.as_str();
            let definition = [statement.span, signature.span]
                .into_iter()
                .find_map(|span| self.functions.get(&place(viewer.file, span, name)).copied());
            let Some(owner) = definition else {
                self.fault(
                    LowerFaultKind::Internal(format!("no definition for function `{name}`").into()),
                    signature.span,
                );
                continue;
            };

            let is_method = matches!(signature.kind, FunctionKind::Method { .. });
            let source = FunctionSource {
                owner,
                viewer,
                function,
                span: statement.span,
                is_method,
            };
            Lowerer::lower_function(self, source);
        }
    }
}

fn place(file: FileId, span: Span, name: &str) -> Place {
    (file, span.start.line, span.start.offset, name.to_owned())
}
