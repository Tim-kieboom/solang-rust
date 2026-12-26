use ast::CrateId;
use collect::{DefId, DefMap, Definition};
use thiserror::Error;

/// The [`DefMap`] of every crate a compilation knows, `std` first. Resolve reads other crates through it.
#[derive(Debug, Default)]
pub struct Crates {
    maps: Vec<DefMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AddCrateError {
    #[error("there already is a crate called `{0}`")]
    DuplicateName(Box<str>),
    #[error("there already is a crate with this id")]
    DuplicateId,
}

impl Crates {
    pub fn new() -> Self {
        Self::default()
    }

    /// Crates are added in the order they were collected: a crate comes after the crates it depends on.
    pub fn add(&mut self, map: DefMap) -> Result<(), AddCrateError> {
        if self.get(map.krate()).is_some() {
            return Err(AddCrateError::DuplicateId);
        }
        if self.by_name(map.crate_name()).is_some() {
            return Err(AddCrateError::DuplicateName(
                map.crate_name().to_string().into_boxed_str(),
            ));
        }

        self.maps.push(map);
        Ok(())
    }

    /// Every crate, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &DefMap> {
        self.maps.iter()
    }

    pub fn get_mut(&mut self, krate: CrateId) -> Option<&mut DefMap> {
        self.maps.iter_mut().find(|map| map.krate() == krate)
    }

    pub fn get(&self, krate: CrateId) -> Option<&DefMap> {
        self.maps.iter().find(|map| map.krate() == krate)
    }

    pub fn by_name(&self, name: &str) -> Option<&DefMap> {
        self.maps.iter().find(|map| &**map.crate_name() == name)
    }

    /// The definition of an id of any crate.
    pub fn definition(&self, id: DefId) -> Option<&Definition> {
        self.get(id.krate())?.definition(id)
    }
}
