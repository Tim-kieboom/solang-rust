use ast::RestMarker;

use crate::{
    PatternFields, PatternId, PatternKind,
    visualize::{Visualizer, write_literal},
};

impl Visualizer<'_> {
    pub fn pattern(&mut self, id: PatternId) {
        let pattern = self.current().pattern(id);
        match &pattern.kind {
            PatternKind::Wild => self.write("_"),
            PatternKind::Binding {
                local,
                mutable,
                sub,
            } => {
                if mutable.is_mut() {
                    self.write("mut ");
                }
                self.write_local(*local);
                if let Some(sub) = sub {
                    self.write(" @ ");
                    self.pattern(*sub);
                }
            }
            PatternKind::Literal(literal) => write_literal(self, literal),
            PatternKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    write_literal(self, start);
                }
                self.write(kind.symbol());
                if let Some(end) = end {
                    write_literal(self, end);
                }
            }
            PatternKind::Tuple(items) => {
                self.write("(");
                self.patterns(items, ", ");
                self.write(")");
            }
            PatternKind::NamedTuple(fields) => self.pattern_fields(fields),
            PatternKind::Slice {
                before,
                rest,
                after,
            } => {
                self.write("[");
                self.patterns(before, ", ");
                if let Some(rest) = rest {
                    if !before.is_empty() {
                        self.write(", ");
                    }
                    self.write("..");
                    if let Some(local) = rest {
                        self.write_local(*local);
                    }
                    if !after.is_empty() {
                        self.write(", ");
                    }
                }
                self.patterns(after, ", ");
                self.write("]");
            }
            PatternKind::Or(alternatives) => self.patterns(alternatives, " | "),
            PatternKind::Ref { mutable, pattern } => {
                self.write("&");
                if mutable.is_mut() {
                    self.write("mut ");
                }
                self.pattern(*pattern);
            }
            PatternKind::Path {
                path,
                inferred,
                fields,
            } => {
                if *inferred {
                    self.write(".");
                    // the variant's own name, not the enum's
                    match path.tail.first() {
                        Some(segment) if path.tail.len() == 1 => self.write(segment.name.as_str()),
                        _ => self.path(path, &[]),
                    }
                } else {
                    self.path(path, &[]);
                }
                if let Some(fields) = fields {
                    self.pattern_fields(fields);
                }
            }
            PatternKind::Error => self.write("<error>"),
        }
    }

    fn patterns(&mut self, ids: &[PatternId], separator: &str) {
        for (index, id) in ids.iter().enumerate() {
            if index != 0 {
                self.write(separator);
            }
            self.pattern(*id);
        }
    }

    /// `(a, name: p, name:, ..)`
    fn pattern_fields(&mut self, fields: &PatternFields) {
        self.write("(");
        for (index, field) in fields.fields.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            let Some(name) = &field.name else {
                self.pattern(field.pattern);
                continue;
            };
            self.write(name.as_str());
            self.write(":");
            if !self.binds_the_name(field.pattern, name.as_str()) {
                self.write(" ");
                self.pattern(field.pattern);
            }
        }
        if fields.rest == RestMarker::Present {
            self.write(if fields.fields.is_empty() {
                ".."
            } else {
                ", .."
            });
        }
        self.write(")");
    }

    /// `name:` is the short form of `name: name`.
    fn binds_the_name(&self, id: PatternId, name: &str) -> bool {
        let body = self.current();
        match &body.pattern(id).kind {
            PatternKind::Binding {
                local,
                mutable,
                sub: None,
            } => !mutable.is_mut() && body.local(*local).name.as_str() == name,
            _ => false,
        }
    }
}
