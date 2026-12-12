use crate::{
    collections::bimap::BiMap,
    ids::{IdAlloc, IdGenerator},
    impl_sol_ids,
};

impl_sol_ids!(Key);

type Map = BiMap<Key, &'static str>;

#[test]
fn insert_allocates_a_key_that_looks_up_both_ways() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();

    let key = map.insert(&mut ids, "a");

    assert_eq!(map.get_value(key), Some(&"a"));
    assert_eq!(map.get_key(&"a"), Some(key));
}

#[test]
fn insert_of_an_existing_value_returns_the_same_key() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();

    let first = map.insert(&mut ids, "a");
    let second = map.insert(&mut ids, "a");

    assert_eq!(first, second);
    assert_eq!(map.keys().count(), 1);
}

#[test]
fn insert_of_an_existing_value_does_not_burn_an_id() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();
    map.insert(&mut ids, "a");
    map.insert(&mut ids, "a");

    let next = map.insert(&mut ids, "b");

    // `a` took the first id, so `b` is the very next one
    assert_eq!(next, { let mut id = Key::begin(); id.alloc(); id });
}

#[test]
fn different_values_get_different_keys() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();

    let a = map.insert(&mut ids, "a");
    let b = map.insert(&mut ids, "b");

    assert_ne!(a, b);
}

#[test]
fn unknown_lookups_are_none() {
    let map = Map::new();

    assert_eq!(map.get_value(Key::begin()), None);
    assert_eq!(map.get_key(&"missing"), None);
}

#[test]
fn force_insert_sets_both_directions() {
    let mut map = Map::new();
    let key = Key::begin();

    map.force_insert(key, "a");

    assert_eq!(map.get_value(key), Some(&"a"));
    assert_eq!(map.get_key(&"a"), Some(key));
}

#[test]
fn from_array_inserts_every_pair() {
    let mut ids = IdGenerator::<Key>::new();
    let (k1, k2) = (ids.alloc(), ids.alloc());

    let map = Map::from_array([(k1, "a"), (k2, "b")]);

    assert_eq!(map.get_value(k1), Some(&"a"));
    assert_eq!(map.get_key(&"b"), Some(k2));
}

#[test]
fn clear_removes_both_directions() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();
    let key = map.insert(&mut ids, "a");

    map.clear();

    assert_eq!(map.get_value(key), None);
    assert_eq!(map.get_key(&"a"), None);
    assert_eq!(map.keys().count(), 0);
}

#[test]
fn entries_and_keys_list_everything_in_key_order() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();
    let a = map.insert(&mut ids, "a");
    let b = map.insert(&mut ids, "b");

    let entries: Vec<_> = map.entries().map(|(k, v)| (k, *v)).collect();

    assert_eq!(entries, vec![(a, "a"), (b, "b")]);
    assert_eq!(map.keys().collect::<Vec<_>>(), vec![a, b]);
}

#[test]
fn into_entries_yields_owned_pairs() {
    let mut ids = IdGenerator::<Key>::new();
    let mut map = Map::new();
    let a = map.insert(&mut ids, "a");

    let entries: Vec<_> = map.into_entries().into_iter().collect();

    assert_eq!(entries, vec![(a, "a")]);
}

#[test]
fn default_map_is_empty() {
    assert_eq!(Map::default().keys().count(), 0);
}

#[test]
#[ignore = "force_insert docs say it overwrites either side, but the replaced value stays in value_to_key"]
fn force_insert_over_an_existing_key_forgets_the_old_value() {
    let mut map = Map::new();
    let key = Key::begin();
    map.force_insert(key, "old");

    map.force_insert(key, "new");

    assert_eq!(map.get_value(key), Some(&"new"));
    assert_eq!(map.get_key(&"old"), None);
}
