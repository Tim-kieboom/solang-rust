//! Whether the arms of a `match` cover every value (GRAMMAR 5.17): an arm without a guard that takes
//! anything, both `bool`s, or ranges and literals that together cover an integer type or `char`.

use std::collections::HashMap;

use ast::RangeKind;
use collect::DefId;
use thir::{Arm, Body, PatternId, PatternKind, Type, TypeId, TypeTable};
use vocab::{InternalType, Literal, NumberValue, Target};

use crate::{
    checks::{maximum, minimum},
    infer::is_integer,
};

/// What the patterns of a `match` are checked against.
pub(super) struct Values<'b> {
    pub(super) target: Target,
    pub(super) body: &'b Body,
    pub(super) types: &'b TypeTable,
    /// how many fields each variant of an enum has
    pub(super) enums: &'b HashMap<DefId, Vec<usize>>,
}

/// The patterns of one arm for the values that are still to be told apart; `None` takes anything.
type Row = Vec<Option<PatternId>>;

impl Values<'_> {
    /// Whether the arms take every value of `scrutinee`; `None` when it cannot be told: the value or a
    /// pattern was not typed.
    pub(super) fn cover(&self, mut scrutinee: TypeId, arms: &[Arm]) -> Option<bool> {
        while let Type::Reference { inner, .. } = self.types.get(scrutinee) {
            scrutinee = *inner;
        }
        match self.types.get(scrutinee) {
            Type::Error => return None,
            Type::Primitive(InternalType::Never) => return Some(true),
            _ => (),
        }
        // every pattern is looked at, so that an untyped one is never reported as missing
        for arm in arms {
            self.typed(arm.pattern)?;
        }
        let rows = arms
            .iter()
            .filter(|arm| arm.guard.is_none())
            .map(|arm| vec![Some(arm.pattern)])
            .collect();
        Some(self.complete(rows, 1))
    }

    fn typed(&self, id: PatternId) -> Option<()> {
        match &self.body.pattern(id).kind {
            PatternKind::Error => None,
            PatternKind::Or(patterns) => patterns.iter().try_for_each(|it| self.typed(*it)),
            PatternKind::Binding { sub: Some(sub), .. } => self.typed(*sub),
            PatternKind::Deref(inner) => self.typed(*inner),
            PatternKind::Variant { fields, .. } => {
                fields.iter().try_for_each(|(_, it)| self.typed(*it))
            }
            PatternKind::Tuple(parts) => parts.iter().try_for_each(|it| self.typed(*it)),
            _ => Some(()),
        }
    }

    /// The rows that stand for `pattern`: one for each alternative, `None` for what takes anything.
    fn alternatives(&self, pattern: Option<PatternId>, into: &mut Vec<Option<PatternId>>) {
        let Some(id) = pattern else {
            into.push(None);
            return;
        };
        match &self.body.pattern(id).kind {
            PatternKind::Wild | PatternKind::Binding { sub: None, .. } => into.push(None),
            PatternKind::Binding { sub, .. } => self.alternatives(*sub, into),
            PatternKind::Deref(inner) => self.alternatives(Some(*inner), into),
            PatternKind::Or(patterns) => {
                for pattern in patterns.iter() {
                    self.alternatives(Some(*pattern), into);
                }
            }
            _ => into.push(Some(id)),
        }
    }

    /// Whether the rows, each of `width` patterns, take every combination of values.
    fn complete(&self, rows: Vec<Row>, width: usize) -> bool {
        if rows.is_empty() {
            return false;
        }
        if width == 0 {
            return true;
        }
        let mut split = Vec::new();
        for row in rows {
            let mut heads = Vec::new();
            self.alternatives(row[0], &mut heads);
            for head in heads {
                let mut row = row.clone();
                row[0] = head;
                split.push(row);
            }
        }
        // the rows that go on when the first value is not looked at
        let anything = || {
            split
                .iter()
                .filter(|row| row[0].is_none())
                .map(|row| row[1..].to_vec())
                .collect::<Vec<_>>()
        };
        let Some(first) = split.iter().find_map(|row| row[0]) else {
            return self.complete(anything(), width - 1);
        };

        let mut r#type = self.body.pattern(first).r#type;
        while let Type::Reference { inner, .. } = self.types.get(r#type) {
            r#type = *inner;
        }
        // a tuple is as an enum with one variant
        if let Type::Tuple(parts) = self.types.get(r#type) {
            let rows = split
                .iter()
                .map(|row| {
                    let mut inside = match row[0].map(|id| &self.body.pattern(id).kind) {
                        Some(PatternKind::Tuple(patterns)) => {
                            patterns.iter().copied().map(Some).collect()
                        }
                        _ => vec![None; parts.len()],
                    };
                    inside.extend_from_slice(&row[1..]);
                    inside
                })
                .collect();
            return self.complete(rows, parts.len() + width - 1);
        }
        if let Type::Named { def, .. } = self.types.get(r#type)
            && let Some(variants) = self.enums.get(def)
        {
            return variants.iter().enumerate().all(|(variant, &fields)| {
                let rows = split
                    .iter()
                    .filter_map(|row| {
                        let mut inside = vec![None; fields];
                        if let Some(id) = row[0] {
                            let PatternKind::Variant {
                                variant: found,
                                fields: patterns,
                                ..
                            } = &self.body.pattern(id).kind
                            else {
                                return None;
                            };
                            if *found != variant {
                                return None;
                            }
                            for &(index, pattern) in patterns.iter() {
                                inside[index] = Some(pattern);
                            }
                        }
                        inside.extend_from_slice(&row[1..]);
                        Some(inside)
                    })
                    .collect();
                self.complete(rows, fields + width - 1)
            });
        }

        // literals and ranges are only added up for the last value
        let literals: Vec<_> = split
            .iter()
            .filter_map(|row| row[0])
            .map(|id| &self.body.pattern(id).kind)
            .collect();
        if width == 1 && self.covers_type(r#type, &literals) {
            return true;
        }
        if *self.types.get(r#type) == Type::Primitive(InternalType::Bool) {
            return [true, false].into_iter().all(|value| {
                let rows = split
                    .iter()
                    .filter(|row| {
                        row[0].is_none_or(|id| {
                            matches!(
                                &self.body.pattern(id).kind,
                                PatternKind::Literal(Literal::Bool(found)) if *found == value
                            )
                        })
                    })
                    .map(|row| row[1..].to_vec())
                    .collect();
                self.complete(rows, width - 1)
            });
        }
        self.complete(anything(), width - 1)
            || (width == 1 && split.iter().any(|row| row[0].is_none()))
    }

    /// Whether the literals and ranges are all the values of `r#type`.
    fn covers_type(&self, r#type: TypeId, patterns: &[&PatternKind]) -> bool {
        match self.types.get(r#type) {
            Type::Primitive(InternalType::Char) => {
                covers(patterns, char_key, 0, char_key_of(char::MAX))
            }
            Type::Primitive(primitive) if is_integer(*primitive) => {
                // numbers in the order of the type, the smallest at zero
                let primitive = self.target.fixed_width(*primitive);
                let first = minimum(primitive) as u128;
                let key = |literal: &Literal| Some(bits(literal)?.wrapping_sub(first));
                covers(patterns, key, 0, maximum(primitive).wrapping_sub(first))
            }
            _ => false,
        }
    }
}

/// Whether the literals and ranges leave no gap from `first` to `last`.
fn covers(
    patterns: &[&PatternKind],
    key: impl Fn(&Literal) -> Option<u128>,
    first: u128,
    last: u128,
) -> bool {
    let mut ranges: Vec<(u128, u128)> = patterns
        .iter()
        .filter_map(|pattern| match pattern {
            PatternKind::Literal(literal) => key(literal).map(|value| (value, value)),
            PatternKind::Range { start, end, kind } => {
                let start = match start {
                    Some(start) => key(start)?,
                    None => first,
                };
                let end = match (end, kind) {
                    (None, _) => last,
                    (Some(end), RangeKind::Inclusive) => key(end)?,
                    (Some(end), RangeKind::Exclusive) => key(end)?.checked_sub(1)?,
                };
                (start <= end).then_some((start, end))
            }
            _ => None,
        })
        .collect();
    ranges.sort_unstable();

    let mut next = first;
    for (start, end) in ranges {
        if start > next {
            return false;
        }
        if end >= last {
            return true;
        }
        next = next.max(end + 1);
    }
    false
}

/// The bits of an integer literal.
fn bits(literal: &Literal) -> Option<u128> {
    match literal {
        Literal::Int(value) => Some(i128::from(*value) as u128),
        Literal::Uint(value) => Some(*value),
        Literal::Suffixed(suffixed) => match suffixed.value {
            NumberValue::Uint(value) => Some(value),
            NumberValue::Int(value) => Some(value as u128),
            NumberValue::Float(_) => None,
        },
        _ => None,
    }
}

fn char_key(literal: &Literal) -> Option<u128> {
    match literal {
        Literal::Char(value) => Some(char_key_of(*value)),
        _ => None,
    }
}

/// The position of a `char` among all of them: the surrogates are not values.
fn char_key_of(value: char) -> u128 {
    let value = u128::from(u32::from(value));
    if value >= 0xE000 {
        value - 0x800
    } else {
        value
    }
}
