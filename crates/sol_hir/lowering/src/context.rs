//! The state shared by every function of one crate.

use std::collections::HashMap;

use ast::Crate;
use collect::{DefId, DefMap};
use faults::Faultable;
use hir::Hir;
use resolve::Resolver;
use utils::{
    collections::shared_str::SharedStr,
    span::{FileId, Span},
};

use crate::{LowerFault, LowerFaultKind, scope::Ambient};

/// Where a definition was written: the file, the line and column of its start, and its name.
type Place = (FileId, usize, usize, SharedStr);

pub(crate) struct Context<'a> {
    pub(crate) krate: &'a Crate,
    pub(crate) map: &'a DefMap,
    pub(crate) resolver: Resolver<'a>,
    pub(crate) hir: Hir,
    /// what the item that is lowered sees of the blocks around it; empty for an item of a package
    pub(crate) ambient: Ambient,
    faults: Vec<LowerFault>,
    definitions: HashMap<Place, DefId>,
}

impl<'a> Context<'a> {
    pub(crate) fn new(krate: &'a Crate, map: &'a DefMap, resolver: Resolver<'a>) -> Self {
        let definitions = map
            .definitions()
            .iter()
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
            ambient: Ambient::default(),
            faults: Vec::new(),
            definitions,
        }
    }

    pub(crate) fn fault(&mut self, kind: LowerFaultKind, span: Span) {
        self.faults.push(LowerFault::new_error(kind, span));
    }

    /// Keeps a fault that says more than its kind.
    pub(crate) fn report(&mut self, fault: LowerFault) {
        self.faults.push(fault);
    }

    pub(crate) fn warning(&mut self, kind: LowerFaultKind, span: Span) {
        self.faults.push(LowerFault::new_warning(kind, span));
    }

    /// A fault that a second look at the same name must not repeat.
    pub(crate) fn fault_once(&mut self, kind: LowerFaultKind, span: Span) {
        let repeated = self
            .faults
            .iter()
            .any(|fault| fault.kind == kind && fault.span == span);
        if !repeated {
            self.fault(kind, span);
        }
    }

    pub(crate) fn finish(self) -> (Hir, Vec<LowerFault>) {
        (self.hir, self.faults)
    }

    /// The definition written at `span` of `file` under `name`; a missing one is a bug and faults.
    pub(crate) fn definition(
        &mut self,
        file: FileId,
        span: Span,
        name: &SharedStr,
    ) -> Option<DefId> {
        let found = self.find_definition(file, span, name);
        if found.is_none() {
            self.fault(
                LowerFaultKind::Internal(format!("no definition for `{}`", &**name).into()),
                span,
            );
        }
        found
    }

    pub(crate) fn find_definition(
        &self,
        file: FileId,
        span: Span,
        name: &SharedStr,
    ) -> Option<DefId> {
        self.definitions.get(&place(file, span, name)).copied()
    }
}

fn place(file: FileId, span: Span, name: &SharedStr) -> Place {
    (file, span.start.line, span.start.offset, name.clone())
}
