use std::{
    borrow::Borrow,
    collections::HashSet,
    ops::Deref,
    sync::{Arc, LazyLock},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SharedStr(Arc<str>);
impl SharedStr {
    pub const EMPTY: LazyLock<SharedStr> = LazyLock::new(|| SharedStr(Arc::from("")));
}
impl Borrow<str> for SharedStr {
    fn borrow(&self) -> &str {
        &self.0
    }
}
impl Deref for SharedStr {
    type Target = <Arc<str> as Deref>::Target;

    fn deref(&self) -> &Self::Target {
        self.0.deref()
    }
}
impl SharedStr {
    pub fn new(string: &str) -> Self {
        Self(Arc::from(string))
    }
}

#[derive(Debug, Clone, Default)]
pub struct SharedStrFactory {
    store: HashSet<SharedStr>,
}
impl SharedStrFactory {
    pub fn new() -> Self {
        Self {
            store: HashSet::default(),
        }
    }

    pub fn get_shared_str(&mut self, string: &str) -> SharedStr {
        if let Some(shared) = self.store.get(string) {
            return shared.clone();
        }

        let shared = SharedStr::new(string);
        self.store.insert(shared.clone());
        return shared;
    }
}
