//! The MIR: each body as a control flow graph of basic blocks over places, which the interpreter runs and
//! LLVM is made from (pipeline plan, "Pipeline"). Types are those of the THIR.

mod body;
pub mod visualize;

use std::collections::BTreeMap;

use ast::CrateId;
use collect::DefId;
use thir::{Type, TypeId, TypeTable};

pub use body::*;

/// The lowered bodies of one crate, in definition order.
#[derive(Debug, Clone)]
pub struct Mir {
    krate: CrateId,
    types: TypeTable,
    bodies: BTreeMap<DefId, Body>,
    /// the bodies of the instances of templates, with the type arguments of each
    instances: Vec<(DefId, Box<[TypeId]>, Body)>,
    /// the default values as bodies of their own, by the function and the position of the parameter, for a
    /// call that cannot have them written out in place
    defaults: BTreeMap<(DefId, usize), Body>,
}

impl Mir {
    /// `types` are those of the crate's THIR, which the bodies name.
    pub fn new(krate: CrateId, types: TypeTable) -> Self {
        Self {
            krate,
            types,
            bodies: BTreeMap::new(),
            instances: Vec::new(),
            defaults: BTreeMap::new(),
        }
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    pub fn types(&self) -> &TypeTable {
        &self.types
    }

    /// The id of `r#type`, also for a type that only the MIR needs.
    pub fn intern(&mut self, r#type: Type) -> TypeId {
        self.types.intern(r#type)
    }

    pub fn insert_instance(&mut self, def: DefId, arguments: Box<[TypeId]>, body: Body) {
        self.instances.push((def, arguments, body));
    }

    pub fn instances(&self) -> impl Iterator<Item = (DefId, &[TypeId], &Body)> {
        self.instances
            .iter()
            .map(|(def, arguments, body)| (*def, &**arguments, body))
    }

    pub fn insert_body(&mut self, def: DefId, body: Body) {
        self.bodies.insert(def, body);
    }

    pub fn body(&self, def: DefId) -> Option<&Body> {
        self.bodies.get(&def)
    }

    pub fn insert_default(&mut self, function: DefId, position: usize, body: Body) {
        self.defaults.insert((function, position), body);
    }

    pub fn default_value(&self, function: DefId, position: usize) -> Option<&Body> {
        self.defaults.get(&(function, position))
    }

    pub fn bodies(&self) -> impl Iterator<Item = (DefId, &Body)> {
        let instances = self.instances.iter().map(|(def, _, body)| (*def, body));
        self.bodies
            .iter()
            .map(|(def, body)| (*def, body))
            .chain(instances)
    }

    /// Every body, those of the default values too.
    pub fn all_bodies_mut(&mut self) -> impl Iterator<Item = &mut Body> {
        self.bodies
            .values_mut()
            .chain(self.instances.iter_mut().map(|(_, _, body)| body))
            .chain(self.defaults.values_mut())
    }

    /// The default values that have bodies of their own.
    pub fn default_values(&self) -> impl Iterator<Item = &Body> {
        self.defaults.values()
    }
}
