//! Cola de reproducción. Cada entrada lleva un `qid` único y estable, de modo que el
//! resto del motor puede seguir una entrada aunque cambien los índices.

use crate::source::TrackId;

#[derive(Default)]
pub(crate) struct Queue {
    entries: Vec<(u64, TrackId)>,
    next_qid: u64,
    /// Orden original (por `qid`) mientras la cola está mezclada; `None` si no lo está.
    original: Option<Vec<u64>>,
}

/// Generador de índices: `rng(n)` devuelve un valor en `0..n`.
pub(crate) type Rng<'a> = &'a mut dyn FnMut(usize) -> usize;

impl Queue {
    fn fresh(&mut self) -> u64 {
        self.next_qid += 1;
        self.next_qid
    }

    pub fn set(&mut self, ids: Vec<TrackId>) {
        self.entries.clear();
        self.original = None;
        self.enqueue(ids);
    }

    pub fn enqueue(&mut self, ids: Vec<TrackId>) {
        for id in ids {
            let q = self.fresh();
            self.entries.push((q, id));
            if let Some(o) = self.original.as_mut() {
                o.push(q);
            }
        }
    }

    pub fn insert_at(&mut self, index: usize, id: TrackId) -> u64 {
        let q = self.fresh();
        let at = index.min(self.entries.len());
        self.entries.insert(at, (q, id));
        if let Some(o) = self.original.as_mut() {
            // En el orden original, justo tras la entrada que la precede en la cola visible.
            let pos = at
                .checked_sub(1)
                .and_then(|i| self.entries.get(i))
                .and_then(|prev| o.iter().position(|x| *x == prev.0))
                .map_or(0, |p| p + 1);
            o.insert(pos, q);
        }
        q
    }

    /// Inserta `ids` en orden a partir de `index`.
    pub fn insert_many_at(&mut self, index: usize, ids: Vec<TrackId>) {
        let start = index.min(self.entries.len());
        for (at, id) in (start..).zip(ids) {
            self.insert_at(at, id);
        }
    }

    pub fn remove(&mut self, index: usize) -> Option<u64> {
        if index < self.entries.len() {
            let q = self.entries.remove(index).0;
            if let Some(o) = self.original.as_mut() {
                o.retain(|x| *x != q);
            }
            Some(q)
        } else {
            None
        }
    }

    /// Mueve la entrada `from` de modo que acabe en la posición `to` (tras quitarla).
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.entries.len() || to >= self.entries.len() {
            return false;
        }
        let e = self.entries.remove(from);
        self.entries.insert(to, e);
        true
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn ids(&self) -> Vec<TrackId> {
        self.entries.iter().map(|(_, id)| id.clone()).collect()
    }

    pub fn qids(&self) -> Vec<u64> {
        self.entries.iter().map(|e| e.0).collect()
    }

    pub fn qid_at(&self, index: usize) -> Option<u64> {
        self.entries.get(index).map(|e| e.0)
    }

    pub fn index_of(&self, qid: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.0 == qid)
    }

    pub fn id_of(&self, qid: u64) -> Option<TrackId> {
        self.entries.iter().find(|e| e.0 == qid).map(|e| e.1.clone())
    }

    #[cfg(test)]
    pub fn is_shuffled(&self) -> bool {
        self.original.is_some()
    }

    /// Guarda el orden actual como original (si aún no se había guardado).
    pub fn begin_shuffle(&mut self) {
        if self.original.is_none() {
            self.original = Some(self.qids());
        }
    }

    /// Mezcla las entradas desde `start` (incluida) hasta el final; las anteriores quedan.
    pub fn shuffle_from(&mut self, start: usize, rng: Rng) {
        self.begin_shuffle();
        let start = start.min(self.entries.len());
        let tail = &mut self.entries[start..];
        for i in (1..tail.len()).rev() {
            tail.swap(i, rng(i + 1) % (i + 1));
        }
    }

    /// Restaura el orden original; las altas posteriores ya están en él y las bajas, fuera.
    pub fn unshuffle(&mut self) {
        let Some(orig) = self.original.take() else { return };
        let mut by_qid: std::collections::HashMap<u64, (u64, TrackId)> =
            self.entries.drain(..).map(|e| (e.0, e)).collect();
        self.entries = orig.iter().filter_map(|q| by_qid.remove(q)).collect();
        // Por si alguna entrada no figurara en el original: al final, sin perderla.
        let mut rest: Vec<_> = by_qid.into_values().collect();
        rest.sort_by_key(|e| e.0);
        self.entries.extend(rest);
    }

    /// Vuelta al principio con aleatorio: la cadena desde `qid` hasta el final pasa al
    /// frente (sigue igual) y lo anterior se mezcla detrás.
    pub fn reshuffle_wrap(&mut self, qid: u64, rng: Rng) {
        let Some(i) = self.index_of(qid) else { return };
        let mut head = self.entries.split_off(i);
        for k in (1..self.entries.len()).rev() {
            self.entries.swap(k, rng(k + 1) % (k + 1));
        }
        head.append(&mut self.entries);
        self.entries = head;
    }

    pub fn first_qid(&self) -> Option<u64> {
        self.qid_at(0)
    }

    pub fn next_after(&self, qid: u64) -> Option<u64> {
        self.qid_at(self.index_of(qid)? + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(ids: &[&str]) -> Queue {
        let mut q = Queue::default();
        q.set(ids.iter().map(|s| s.to_string()).collect());
        q
    }

    #[test]
    fn move_remove_and_follow_qid() {
        let mut q = q(&["a", "b", "c"]);
        let b = q.qid_at(1).unwrap();
        assert!(q.move_item(1, 2));
        assert_eq!(q.ids(), ["a", "c", "b"]);
        assert_eq!(q.index_of(b), Some(2));
        assert!(!q.move_item(0, 9));
        assert!(q.remove(0).is_some());
        assert_eq!(q.ids(), ["c", "b"]);
        assert_eq!(q.next_after(b), None);
    }

    /// Generador de prueba: siempre el primer índice (rota la tanda).
    fn zero(_: usize) -> usize {
        0
    }

    #[test]
    fn shuffle_keeps_prefix_and_unshuffle_restores() {
        let mut q = q(&["a", "b", "c", "d", "e"]);
        q.shuffle_from(2, &mut zero); // a b (c) intacta... desde el 2: c d e se permutan
        assert_eq!(q.ids()[..2], ["a", "b"]);
        assert_ne!(q.ids(), ["a", "b", "c", "d", "e"]);
        assert!(q.is_shuffled());
        q.unshuffle();
        assert_eq!(q.ids(), ["a", "b", "c", "d", "e"]);
        assert!(!q.is_shuffled());
    }

    #[test]
    fn unshuffle_without_shuffle_is_noop() {
        let mut q = q(&["a", "b"]);
        q.unshuffle();
        assert_eq!(q.ids(), ["a", "b"]);
    }

    #[test]
    fn edits_while_shuffled_reflect_in_original() {
        let mut q = q(&["a", "b", "c", "d"]);
        q.shuffle_from(1, &mut zero);
        q.enqueue(vec!["e".into()]);
        // PlayNext tras la actual (índice 0 visible = "a").
        q.insert_at(1, "x".into());
        let removed = q.qid_at(2).and_then(|_| q.remove(2));
        assert!(removed.is_some());
        q.unshuffle();
        let ids = q.ids();
        assert_eq!(ids.len(), 5);
        // Altas respetadas: x justo tras a, e al final.
        assert_eq!(ids[0], "a");
        assert_eq!(ids[1], "x");
        assert_eq!(ids[4], "e");
    }

    #[test]
    fn wrap_reshuffle_keeps_chain_in_front() {
        let mut q = q(&["a", "b", "c", "d"]);
        q.shuffle_from(0, &mut zero);
        let before = q.ids();
        let cur = q.qid_at(2).unwrap();
        q.reshuffle_wrap(cur, &mut zero);
        let after = q.ids();
        assert_eq!(&after[..2], &before[2..], "la cadena actual→final pasa al frente");
        let mut a = after.clone();
        a.sort();
        assert_eq!(a, ["a", "b", "c", "d"]);
    }

    #[test]
    fn move_item_while_shuffled_keeps_original() {
        let mut q = q(&["a", "b", "c"]);
        q.shuffle_from(0, &mut zero);
        assert!(q.move_item(0, 2));
        q.unshuffle();
        assert_eq!(q.ids(), ["a", "b", "c"]);
    }
}
