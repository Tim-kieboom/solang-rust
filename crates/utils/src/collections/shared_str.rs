use std::{collections::HashSet, sync::Arc};

pub type SharedStr = Arc<str>;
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

        let shared = SharedStr::from(string);
        self.store.insert(shared.clone());
        return shared;
    }
}
