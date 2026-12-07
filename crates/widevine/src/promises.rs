//! Tabla de promesas pendientes del CDM: varias pueden estar en vuelo a la vez
//! y cada `OnResolve*`/`OnReject` resuelve la suya por id.
use std::collections::HashMap;

pub struct PromiseTable<T> {
    next: u32,
    map: HashMap<u32, T>,
}

impl<T> Default for PromiseTable<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PromiseTable<T> {
    pub fn new() -> Self {
        PromiseTable { next: 1, map: HashMap::new() }
    }

    /// Registra `value` y devuelve su id de promesa (nunca se repite mientras siga viva).
    pub fn insert(&mut self, value: T) -> u32 {
        loop {
            let id = self.next;
            self.next = self.next.wrapping_add(1).max(1);
            if let std::collections::hash_map::Entry::Vacant(e) = self.map.entry(id) {
                e.insert(value);
                return id;
            }
        }
    }

    pub fn take(&mut self, id: u32) -> Option<T> {
        self.map.remove(&id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut T> {
        self.map.get_mut(&id)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = (&u32, &mut T)> {
        self.map.iter_mut()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}
