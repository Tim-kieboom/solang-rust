mod similar;
mod span;
mod visualize;

use crate::{LoopState, Precedence};

#[test]
fn precedence_orders_by_value() {
    assert!(Precedence::new(1) < Precedence::new(2));
    assert!(Precedence::MIN < Precedence::new(1));
}

#[test]
fn none_precedence_is_the_highest_and_reports_none() {
    assert!(Precedence::NONE.is_none());
    assert!(Precedence::NONE > Precedence::new(254));
    assert!(!Precedence::MIN.is_none());
}

#[test]
fn increment_raises_by_one() {
    assert_eq!(Precedence::new(4).increment(), Precedence::new(5));
    assert_eq!(Precedence::MIN.increment().as_u8(), 1);
}

#[test]
fn loop_state_variants_are_distinct() {
    assert_ne!(LoopState::None, LoopState::Break);
    assert_ne!(LoopState::Break, LoopState::Continue);
}

#[test]
fn increment_saturates_instead_of_overflowing() {
    assert_eq!(Precedence::NONE.increment(), Precedence::NONE);
}
