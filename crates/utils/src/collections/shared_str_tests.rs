use std::collections::HashMap;

use crate::collections::shared_str::{SharedStr, SharedStrFactory};

#[test]
fn shared_str_derefs_to_the_text() {
    let s = SharedStr::new("hello");

    assert_eq!(&*s, "hello");
    assert_eq!(s.len(), 5);
    assert!(s.starts_with("he"));
}

#[test]
fn shared_str_compares_by_content() {
    assert_eq!(SharedStr::new("a"), SharedStr::new("a"));
    assert_ne!(SharedStr::new("a"), SharedStr::new("b"));
}

#[test]
fn shared_str_clone_shares_the_allocation() {
    let a = SharedStr::new("a");
    let b = a.clone();

    assert!(std::ptr::eq(&*a, &*b));
}

#[test]
fn shared_str_borrows_as_str_for_map_lookup() {
    let mut map = HashMap::new();
    map.insert(SharedStr::new("key"), 1);

    // lookup with a plain &str works because SharedStr: Borrow<str>
    assert_eq!(map.get("key"), Some(&1));
    assert_eq!(map.get("other"), None);
}

#[test]
fn empty_string_is_allowed() {
    let s = SharedStr::new("");

    assert!(s.is_empty());
}

#[test]
fn factory_returns_the_same_allocation_for_equal_text() {
    let mut factory = SharedStrFactory::new();

    let a = factory.get_shared_str("foo");
    let b = factory.get_shared_str("foo");

    assert_eq!(a, b);
    assert!(std::ptr::eq(&*a, &*b));
}

#[test]
fn factory_keeps_different_text_apart() {
    let mut factory = SharedStrFactory::new();

    let a = factory.get_shared_str("foo");
    let b = factory.get_shared_str("bar");

    assert_ne!(a, b);
    assert!(!std::ptr::eq(&*a, &*b));
}

#[test]
fn factory_value_survives_other_insertions() {
    let mut factory = SharedStrFactory::new();
    let first = factory.get_shared_str("first");
    for i in 0..100 {
        factory.get_shared_str(&format!("other{i}"));
    }

    let again = factory.get_shared_str("first");

    assert!(std::ptr::eq(&*first, &*again));
}

#[test]
fn factories_do_not_share_allocations() {
    let a = SharedStrFactory::new().get_shared_str("foo");
    let b = SharedStrFactory::new().get_shared_str("foo");

    assert_eq!(a, b);
    assert!(!std::ptr::eq(&*a, &*b));
}

#[test]
fn default_factory_works_like_new() {
    let mut factory = SharedStrFactory::default();

    let a = factory.get_shared_str("x");

    assert_eq!(&*a, "x");
}
