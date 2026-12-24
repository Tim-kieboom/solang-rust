use crate::{
    collections::id_arena::{IdArena, IdArenaError},
    ids::{IdAlloc, IdGenerator},
    impl_sol_ids,
};

impl_sol_ids!(TestId);

// ---------- ids ----------

#[test]
fn error_id_is_the_error_id_and_others_are_not() {
    assert!(TestId::ERROR.is_error());
    assert!(TestId::error().is_error());
    assert!(!TestId::begin().is_error());
}

#[test]
fn generator_never_hands_out_the_error_id() {
    let mut ids = IdGenerator::<TestId>::new();

    let first = ids.alloc();

    assert!(!first.is_error());
    assert_eq!(first, TestId::begin());
}

#[test]
fn generator_ids_are_unique_and_increasing() {
    let mut ids = IdGenerator::<TestId>::new();

    let a = ids.alloc();
    let b = ids.alloc();
    let c = ids.alloc();

    assert!(a < b && b < c);
}

#[test]
fn generator_last_is_the_next_id_to_hand_out() {
    let mut ids = IdGenerator::<TestId>::new();
    let _ = ids.alloc();

    let peeked = ids.last();

    assert_eq!(ids.alloc(), peeked);
}

#[test]
fn default_generator_starts_like_new() {
    let mut a = IdGenerator::<TestId>::new();
    let mut b = IdGenerator::<TestId>::default();

    assert_eq!(a.alloc(), b.alloc());
}

// ---------- arena ----------

#[test]
fn new_arena_is_empty() {
    let arena = IdArena::<TestId, &str>::new();

    assert!(arena.is_empty());
    assert_eq!(arena.len(), 0);
    assert_eq!(arena.iter().count(), 0);
}

#[test]
fn alloc_returns_an_id_that_gets_the_node_back() {
    let mut arena = IdArena::<TestId, &str>::new();

    let id = arena.alloc("a");

    assert_eq!(arena.get(id).unwrap(), &"a");
    assert_eq!(arena.len(), 1);
    assert!(!arena.is_empty());
}

#[test]
fn alloc_gives_every_node_its_own_id() {
    let mut arena = IdArena::<TestId, &str>::new();

    let a = arena.alloc("a");
    let b = arena.alloc("b");

    assert_ne!(a, b);
    assert_eq!(arena.get(a).unwrap(), &"a");
    assert_eq!(arena.get(b).unwrap(), &"b");
}

#[test]
fn alloc_new_passes_the_node_its_own_id() {
    let mut arena = IdArena::<TestId, (TestId, &str)>::new();

    let id = arena.alloc_new(|id| (id, "a"));

    assert_eq!(arena.get(id).unwrap().0, id);
}

#[test]
fn get_unknown_id_is_not_found() {
    let arena = IdArena::<TestId, &str>::new();

    let err = arena.get(TestId::begin()).unwrap_err();

    assert!(matches!(err, IdArenaError::NotFound(id) if id == TestId::begin()));
}

#[test]
fn error_id_is_never_found() {
    let mut arena = IdArena::<TestId, &str>::new();
    arena.alloc("a");

    assert!(arena.get(TestId::ERROR).is_err());
}

#[test]
fn get_mut_changes_the_stored_node() {
    let mut arena = IdArena::<TestId, String>::new();
    let id = arena.alloc("a".to_string());

    arena.get_mut(id).unwrap().push('b');

    assert_eq!(arena.get(id).unwrap(), "ab");
}

#[test]
fn get_mut_unknown_id_is_not_found() {
    let mut arena = IdArena::<TestId, &str>::new();

    assert!(matches!(
        arena.get_mut(TestId::begin()),
        Err(IdArenaError::NotFound(_))
    ));
}

#[test]
fn force_get_returns_the_node() {
    let mut arena = IdArena::<TestId, &str>::new();
    let id = arena.alloc("a");

    assert_eq!(arena.force_get(id), &"a");
    *arena.force_get_mut(id) = "b";
    assert_eq!(arena.force_get(id), &"b");
}

#[test]
#[should_panic(expected = "should have id")]
fn force_get_unknown_id_panics() {
    let arena = IdArena::<TestId, &str>::new();

    arena.force_get(TestId::begin());
}

#[test]
fn iter_yields_every_node_in_allocation_order() {
    let mut arena = IdArena::<TestId, &str>::new();
    let a = arena.alloc("a");
    let b = arena.alloc("b");
    let c = arena.alloc("c");

    let items: Vec<_> = arena.iter().map(|(id, node)| (id, *node)).collect();

    assert_eq!(items, vec![(a, "a"), (b, "b"), (c, "c")]);
}

#[test]
fn default_arena_is_empty() {
    assert!(IdArena::<TestId, &str>::default().is_empty());
}

#[test]
fn error_message_names_the_missing_id() {
    let err = IdArenaError::NotFound(TestId::begin());

    assert!(err.to_string().contains("not found"));
}
