//! Which faults are worth telling, decided body by body: what a stage finds wrong in an item that an earlier
//! one could not read is mostly that same mistake again, and in another item it is a mistake of its own.

use faults::FaultMode;
use lowering::LowerFaultKind;
use resolve::ResolveFaultKind;
use utils::span::{Span, SpanLine};

use crate::CompileFault;

/// Where the items of a crate are written.
pub(crate) struct Items(Vec<Span>);

impl Items {
    pub(crate) fn of(hir: &hir::Hir) -> Self {
        Self(hir.items().map(|item| item.span).collect())
    }

    /// `faults` without those in an item that one of the errors of `earlier` is in. What is in no item is
    /// kept.
    pub(crate) fn untouched(
        &self,
        faults: impl IntoIterator<Item = CompileFault>,
        earlier: &[CompileFault],
    ) -> Vec<CompileFault> {
        let broken: Vec<_> = earlier
            .iter()
            .filter(|fault| fault.mode() == FaultMode::Error)
            .filter_map(|fault| self.innermost(*fault.span()))
            .collect();
        faults
            .into_iter()
            .filter(|fault| {
                self.innermost(*fault.span())
                    .is_none_or(|item| !broken.contains(&item))
            })
            .collect()
    }

    /// The item that `span` is in, the inner one of two.
    fn innermost(&self, span: Span) -> Option<Span> {
        let at = |line: SpanLine| (line.line, line.offset);
        self.0
            .iter()
            .filter(|item| holds(**item, span))
            .max_by_key(|item| at(item.start))
            .copied()
    }
}

/// `faults` without the `UnknownName` of a type that one of them could not find to add a method to: lowering
/// reads the same receiver again.
pub(crate) fn without_missing_receivers(mut faults: Vec<CompileFault>) -> Vec<CompileFault> {
    let missing: Vec<_> = faults
        .iter()
        .filter_map(missing_receiver)
        .map(|(name, method, receiver)| (name.to_owned(), method, receiver))
        .collect();
    faults.retain(|fault| {
        unknown_name(fault).is_none_or(|(name, at)| {
            // said of the receiver itself, which stands outside the methods of a block, or inside one
            !missing.iter().any(|(missing, method, receiver)| {
                missing == name && (at == *receiver || holds(*method, at))
            })
        })
    });
    faults
}

/// The type an `UnresolvedType` names, the method it was said of and where the type is written.
fn missing_receiver(fault: &CompileFault) -> Option<(&str, Span, Span)> {
    let CompileFault::Resolve(fault) = fault else {
        return None;
    };
    match &fault.kind {
        ResolveFaultKind::UnresolvedType { name, receiver } => Some((name, fault.span, **receiver)),
        _ => None,
    }
}

fn unknown_name(fault: &CompileFault) -> Option<(&str, Span)> {
    let CompileFault::Lower(fault) = fault else {
        return None;
    };
    match &fault.kind {
        LowerFaultKind::UnknownName { name }
        | LowerFaultKind::Resolve(ResolveFaultKind::UnknownName { name }) => {
            Some((name, fault.span))
        }
        _ => None,
    }
}

/// Whether `inner` starts in `outer`.
fn holds(outer: Span, inner: Span) -> bool {
    let at = |line: SpanLine| (line.line, line.offset);
    outer.path == inner.path
        && at(outer.start) <= at(inner.start)
        && at(inner.start) < at(outer.end)
}

/// Where each function of `krate` is written: all of it, and without its block.
pub(crate) fn function_heads(krate: &ast::Crate) -> Vec<(Span, Span)> {
    let functions = krate.functions().iter();
    let with_body = functions.map(|(_, function)| &function.signature);
    let statements = krate.statements().iter();
    let of_traits = statements.flat_map(|(_, statement)| match &statement.kind {
        ast::StatementKind::Trait(declaration) => &declaration.methods[..],
        _ => &[],
    });
    with_body
        .chain(of_traits.map(|method| &method.signature))
        .map(|signature| (signature.span, signature.head))
        .collect()
}

/// `faults` as they are shown, once every stage has spoken: what marks a whole function marks its signature
/// only, and an unknown type that several methods are added to is told once, at its name.
pub(crate) fn shown(faults: Vec<CompileFault>, heads: &[(Span, Span)]) -> Vec<CompileFault> {
    let mut receivers = Vec::new();
    faults
        .into_iter()
        .filter_map(|mut fault| {
            if let Some(receiver) = receiver(&fault) {
                if receivers.contains(&receiver) {
                    return None;
                }
                receivers.push(receiver);
                fault.for_each_span(|span| *span = receiver);
                return Some(fault);
            }
            fault.for_each_span(|span| {
                if let Some((_, head)) = heads.iter().find(|(whole, _)| whole == span) {
                    *span = *head;
                }
            });
            Some(fault)
        })
        .collect()
}

fn receiver(fault: &CompileFault) -> Option<Span> {
    match fault {
        CompileFault::Resolve(fault) => match fault.kind {
            ResolveFaultKind::UnresolvedType { ref receiver, .. } => Some(**receiver),
            _ => None,
        },
        _ => None,
    }
}
