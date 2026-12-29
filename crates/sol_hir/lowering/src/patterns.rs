use ast::{
    DeclareKind, DeclarePattern, FieldPattern, MatchPattern, MatchPatternKind, RestMarker,
    SlicePattern,
};
use hir::{PatternField, PatternFields, PatternId, PatternKind, Resolution, TailSegment};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;

use crate::{
    LowerFaultKind,
    function::{Lowerer, mutability},
};

impl Lowerer<'_, '_> {
    /// A pattern of `:=`, a parameter or a `for`. What it binds is declared in the current scope.
    pub(crate) fn declare_pattern(&mut self, pattern: &DeclarePattern, span: Span) -> PatternId {
        let mutable = mutability(pattern.modifier);
        let kind = match &pattern.kind {
            DeclareKind::Discard => PatternKind::Wild,
            DeclareKind::Variable(name) => {
                let local = self.declare(name, mutable);
                PatternKind::Binding {
                    local,
                    mutable,
                    sub: None,
                }
            }
            DeclareKind::Tuple(items) => {
                let items = items
                    .iter()
                    .map(|item| self.declare_pattern(item, span))
                    .collect();
                PatternKind::Tuple(Arr::from_vec(items))
            }
            DeclareKind::NamedTuple { fields, rest } => {
                PatternKind::NamedTuple(self.declare_fields(fields, *rest, span))
            }
            DeclareKind::Constructor {
                name,
                generics,
                fields,
                rest,
            } => {
                let mut path = self.names_path(std::slice::from_ref(name), span);
                path.generics = self.types(generics);
                PatternKind::Path {
                    path,
                    inferred: false,
                    fields: Some(self.declare_fields(fields, *rest, span)),
                }
            }
        };
        self.top().builder.pattern(kind, span)
    }

    fn declare_fields(
        &mut self,
        fields: &[FieldPattern],
        rest: RestMarker,
        span: Span,
    ) -> PatternFields {
        let fields = fields
            .iter()
            .map(|field| {
                let pattern = match (&field.pattern, &field.name) {
                    (Some(pattern), _) => self.declare_pattern(pattern, span),
                    // `name:` binds a variable called `name`
                    (None, Some(name)) => self.binding_pattern(name, ast::Mutable::Immut),
                    (None, None) => self.top().builder.pattern(PatternKind::Error, span),
                };
                PatternField {
                    name: field.name.clone(),
                    pattern,
                }
            })
            .collect();
        PatternFields {
            fields: Arr::from_vec(fields),
            rest,
        }
    }

    pub(crate) fn binding_pattern(&mut self, name: &Ident, mutable: ast::Mutable) -> PatternId {
        let local = self.declare(name, mutable);
        self.top().builder.pattern(
            PatternKind::Binding {
                local,
                mutable,
                sub: None,
            },
            name.span,
        )
    }

    /// A pattern of `match` and `is`.
    pub(crate) fn match_pattern(&mut self, pattern: &MatchPattern) -> PatternId {
        let span = pattern.span;
        let kind = match &pattern.kind {
            MatchPatternKind::Wildcard => PatternKind::Wild,
            MatchPatternKind::Binding(name) => {
                let local = self.declare(name, ast::Mutable::Immut);
                PatternKind::Binding {
                    local,
                    mutable: ast::Mutable::Immut,
                    sub: None,
                }
            }
            MatchPatternKind::MutBinding(name) => {
                let local = self.declare(name, ast::Mutable::Mut);
                PatternKind::Binding {
                    local,
                    mutable: ast::Mutable::Mut,
                    sub: None,
                }
            }
            MatchPatternKind::At { name, pattern } => {
                let sub = self.match_pattern(pattern);
                let local = self.declare(name, ast::Mutable::Immut);
                PatternKind::Binding {
                    local,
                    mutable: ast::Mutable::Immut,
                    sub: Some(sub),
                }
            }
            MatchPatternKind::Literal(literal) => PatternKind::Literal(literal.clone()),
            MatchPatternKind::Range { start, end, kind } => PatternKind::Range {
                start: start.clone(),
                end: end.clone(),
                kind: *kind,
            },
            MatchPatternKind::Tuple(items) => PatternKind::Tuple(self.match_patterns(items)),
            MatchPatternKind::NamedTuple(fields) => {
                PatternKind::NamedTuple(self.match_fields(fields, span))
            }
            MatchPatternKind::Slice(items) => self.slice_pattern(items),
            MatchPatternKind::Or(alternatives) => {
                let outer = self.reuse_bindings;
                let mut lowered = Vec::new();
                for alternative in alternatives.iter() {
                    lowered.push(self.match_pattern(alternative));
                    self.reuse_bindings = true;
                }
                self.reuse_bindings = outer;
                PatternKind::Or(Arr::from_vec(lowered))
            }
            MatchPatternKind::Ref { mutable, pattern } => PatternKind::Ref {
                mutable: *mutable,
                pattern: self.match_pattern(pattern),
            },
            MatchPatternKind::Path {
                leading_dot,
                segments,
                fields,
            } => {
                let path = if *leading_dot {
                    self.inferred_path(segments, span)
                } else {
                    self.names_path(segments, span)
                };
                PatternKind::Path {
                    path,
                    inferred: *leading_dot,
                    fields: fields
                        .as_ref()
                        .map(|fields| self.match_fields(fields, span)),
                }
            }
        };
        self.top().builder.pattern(kind, span)
    }

    fn match_patterns(&mut self, patterns: &[MatchPattern]) -> Arr<PatternId> {
        Arr::from_vec(
            patterns
                .iter()
                .map(|pattern| self.match_pattern(pattern))
                .collect(),
        )
    }

    fn match_fields(&mut self, fields: &ast::PatternFields, span: Span) -> PatternFields {
        let lowered = fields
            .fields
            .iter()
            .map(|field| {
                let pattern = match (&field.pattern, &field.name) {
                    (Some(pattern), _) => self.match_pattern(pattern),
                    (None, Some(name)) => self.binding_pattern(name, ast::Mutable::Immut),
                    (None, None) => self.top().builder.pattern(PatternKind::Error, span),
                };
                PatternField {
                    name: field.name.clone(),
                    pattern,
                }
            })
            .collect();
        PatternFields {
            fields: Arr::from_vec(lowered),
            rest: fields.rest,
        }
    }

    fn slice_pattern(&mut self, items: &[SlicePattern]) -> PatternKind {
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut rest = None;
        for item in items {
            match item {
                SlicePattern::Item(pattern) => {
                    let pattern = self.match_pattern(pattern);
                    if rest.is_some() {
                        after.push(pattern);
                    } else {
                        before.push(pattern);
                    }
                }
                SlicePattern::Rest(name) => {
                    let local = name
                        .as_ref()
                        .map(|name| self.declare(name, ast::Mutable::Immut));
                    rest = Some(local);
                }
            }
        }
        PatternKind::Slice {
            before: Arr::from_vec(before),
            rest,
            after: Arr::from_vec(after),
        }
    }

    /// `.Some`: the enum comes from the expected type, the variant name is all that is written.
    pub(crate) fn inferred_path(&mut self, segments: &[Ident], span: Span) -> hir::Path {
        let mut path = hir::Path::new(Resolution::Expected, span);
        path.tail = Arr::from_vec(
            segments
                .iter()
                .map(|name| TailSegment {
                    name: name.clone(),
                    generics: Arr::new(),
                })
                .collect(),
        );
        path
    }

    /// The path of names written in a pattern or an expression, resolved through the scope of the file.
    pub(crate) fn names_path(&mut self, names: &[Ident], span: Span) -> hir::Path {
        let Some((first, rest)) = names.split_first() else {
            self.cx
                .fault(LowerFaultKind::Internal("an empty path".into()), span);
            return hir::Path::error(span);
        };

        let root = match first.as_str() {
            "crate" => Some(resolve::PathRoot::Crate),
            "crate.this" => Some(resolve::PathRoot::ThisPackage),
            "extern" => Some(resolve::PathRoot::Extern),
            _ => None,
        };
        if let Some(root) = root {
            return self.looked_up_path(root, rest, span);
        }
        if first.as_str() == "This" && self.barrier == 0 {
            if let Some((member, tail)) = rest.split_first()
                && let Some(def) = self.this_member(member.as_str())
            {
                return Self::rooted_path(Resolution::Definition(def), tail, span);
            }
            return Self::rooted_path(Resolution::ThisType, rest, span);
        }
        if let Ok(primitive) = first.as_str().parse::<vocab::InternalType>() {
            return Self::rooted_path(Resolution::Primitive(primitive), rest, span);
        }
        if rest.is_empty() {
            return self.single_name_path(first, span);
        }
        // `T.NAME`: what follows a type parameter is for typeck
        if let Some(resolution) = self.local_type(first.as_str()) {
            return Self::rooted_path(resolution, rest, span);
        }

        // a type of a body is found in its block, its members as those of any type
        if let Some(def) = self.body_type(first.as_str()) {
            let resolved =
                self.cx
                    .resolver
                    .resolve_members(&self.viewer, def, &path_segments(rest));
            return self.checked_path(resolved, span);
        }
        self.looked_up_path(resolve::PathRoot::Name, names, span)
    }

    /// `names` as a path from `root`, which the resolver follows.
    fn looked_up_path(
        &mut self,
        root: resolve::PathRoot,
        names: &[Ident],
        span: Span,
    ) -> hir::Path {
        let raw = resolve::RawPath {
            root,
            span,
            segments: path_segments(names),
        };
        let resolved = self
            .cx
            .resolver
            .resolve_path(&self.viewer, &raw, collect::Namespace::Value)
            // `util.Point(..)` builds a type, which is in no value namespace
            .or_else(|fault| {
                self.cx
                    .resolver
                    .resolve_path(&self.viewer, &raw, collect::Namespace::Type)
                    .map_err(|_| fault)
            });
        self.checked_path(resolved, span)
    }

    fn checked_path(
        &mut self,
        resolved: Result<resolve::ResolvedPath, resolve::ResolveFault>,
        span: Span,
    ) -> hir::Path {
        match resolved {
            Ok(resolved) => self.resolved_path(resolved, span),
            Err(fault) => {
                self.unresolved(fault);
                hir::Path::error(span)
            }
        }
    }

    /// A path that starts at a name the compiler knows without a lookup (`This`, a primitive type).
    fn rooted_path(resolution: Resolution, rest: &[Ident], span: Span) -> hir::Path {
        let mut path = hir::Path::new(resolution, span);
        path.tail = Arr::from_vec(
            rest.iter()
                .map(|name| TailSegment {
                    name: name.clone(),
                    generics: Arr::new(),
                })
                .collect(),
        );
        path
    }

    fn single_name_path(&mut self, name: &Ident, span: Span) -> hir::Path {
        let text = name.as_str();
        if let Some(def) = self.body_type(text) {
            return hir::Path::new(Resolution::Definition(def), span);
        }
        if self
            .generics
            .iter()
            .any(|it| it.constant && &*it.name == text)
            && let Some(resolution) = self.local_type(text)
        {
            return hir::Path::new(resolution, span);
        }
        let found = self
            .lookup(&name.str, resolve::Slot::Value, name.span)
            .or_else(|| self.lookup(&name.str, resolve::Slot::Type, name.span));
        let resolution = match found {
            Some(resolution) => resolution,
            None if language_variant(text).is_some() => {
                Resolution::Language(language_variant(text).expect("checked"))
            }
            None => {
                self.unknown_name(text, name.span);
                Resolution::Error
            }
        };
        hir::Path::new(resolution, span)
    }

    pub(crate) fn resolved_path(
        &mut self,
        resolved: resolve::ResolvedPath,
        span: Span,
    ) -> hir::Path {
        let resolution = match resolved.res {
            resolve::Res::Definition(def) => Resolution::Definition(def),
            resolve::Res::Crate(_) | resolve::Res::Package { .. } => {
                self.cx.fault(
                    LowerFaultKind::Resolve(resolve::ResolveFaultKind::PathNotValue),
                    span,
                );
                Resolution::Error
            }
        };
        let mut path = hir::Path::new(resolution, span);
        path.tail = Arr::from_vec(
            resolved
                .tail
                .iter()
                .map(|segment| TailSegment {
                    name: Ident {
                        span: segment.span,
                        str: segment.name.clone(),
                    },
                    generics: Arr::new(),
                })
                .collect(),
        );
        path
    }
}

/// The variants every file sees bare (`Some(x)`, `None`, `Ok(x)`, `Err(e)`), when no definition of the scope has
/// the name.
fn language_variant(name: &str) -> Option<hir::LanguageItem> {
    match name {
        "Some" => Some(hir::LanguageItem::OptionSome),
        "None" => Some(hir::LanguageItem::OptionNone),
        "Ok" => Some(hir::LanguageItem::ResultOk),
        "Err" => Some(hir::LanguageItem::ResultErr),
        "old" => Some(hir::LanguageItem::ContractOld),
        _ => None,
    }
}

fn path_segments(names: &[Ident]) -> Vec<resolve::PathSegment> {
    names
        .iter()
        .map(|name| resolve::PathSegment {
            name: name.str.clone(),
            span: name.span,
        })
        .collect()
}
