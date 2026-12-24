//! Whether the arms of a `match` cover every value (GRAMMAR 5.17): an arm without a guard that takes
//! anything, both `bool`s, or ranges and literals that together cover an integer type or `char`.

use ast::RangeKind;
use thir::{Arm, Body, PatternId, PatternKind, Type, TypeId, TypeTable};
use vocab::{InternalType, Literal, NumberValue, Target};

use crate::{
    checks::{maximum, minimum},
    infer::is_integer,
};

/// `None` when it cannot be told: the value or a pattern was not typed.
pub(super) fn is_exhaustive(
    target: Target,
    body: &Body,
    types: &TypeTable,
    mut scrutinee: TypeId,
    arms: &[Arm],
) -> Option<bool> {
    while let Type::Reference { inner, .. } = types.get(scrutinee) {
        scrutinee = *inner;
    }
    let primitive = match types.get(scrutinee) {
        Type::Error => return None,
        Type::Primitive(InternalType::Never) => return Some(true),
        Type::Primitive(primitive) => Some(*primitive),
        _ => None,
    };

    let mut patterns = Vec::new();
    for arm in arms {
        // every pattern is looked at, so that an untyped one is never reported as missing
        flatten(body, arm.pattern, arm.guard.is_none(), &mut patterns)?;
    }
    if patterns
        .iter()
        .any(|pattern| matches!(pattern, PatternKind::Wild | PatternKind::Binding { .. }))
    {
        return Some(true);
    }
    let covered = match primitive {
        Some(InternalType::Bool) => [true, false].into_iter().all(|value| {
            patterns.iter().any(|pattern| {
                matches!(pattern, PatternKind::Literal(Literal::Bool(found)) if *found == value)
            })
        }),
        Some(InternalType::Char) => covers(&patterns, char_key, 0, char_key_of(char::MAX)),
        Some(primitive) if is_integer(primitive) => {
            // numbers in the order of the type, the smallest at zero
            let primitive = target.fixed_width(primitive);
            let first = minimum(primitive) as u128;
            let key = |literal: &Literal| Some(bits(literal)?.wrapping_sub(first));
            covers(&patterns, key, 0, maximum(primitive).wrapping_sub(first))
        }
        _ => false,
    };
    Some(covered)
}

/// The alternatives of a pattern that decide what it takes; `counts` is false under a guard.
fn flatten<'a>(
    body: &'a Body,
    id: PatternId,
    counts: bool,
    into: &mut Vec<&'a PatternKind>,
) -> Option<()> {
    match &body.pattern(id).kind {
        PatternKind::Error => return None,
        PatternKind::Or(patterns) => {
            for pattern in patterns.iter() {
                flatten(body, *pattern, counts, into)?;
            }
        }
        // `name @ sub` takes what `sub` takes
        PatternKind::Binding { sub: Some(sub), .. } => flatten(body, *sub, counts, into)?,
        kind if counts => into.push(kind),
        _ => (),
    }
    Some(())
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
