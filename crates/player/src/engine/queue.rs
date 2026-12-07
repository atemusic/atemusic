//! Cola de reproducción. Cada entrada lleva un `qid` único y estable, de modo que el
//! resto del motor puede seguir una entrada aunque cambien los índices.

use crate::source::TrackId;

#[derive(Default)]
pub(crate) struct Queue {
    entries: Vec<(u64, TrackId)>,
    next_qid: u64,
}

impl Queue {
    fn fresh(&mut self) -> u64 {
        self.next_qid += 1;
        self.next_qid
    }

    pub fn set(&mut self, ids: Vec<TrackId>) {
        self.entries.clear();
        self.enqueue(ids);
    }

    pub fn enqueue(&mut self, ids: Vec<TrackId>) {
        for id in ids {
            let q = self.fresh();
            self.entries.push((q, id));
        }
    }

    pub fn insert_at(&mut self, index: usize, id: TrackId) -> u64 {
        let q = self.fresh();
        let at = index.min(self.entries.len());
        self.entries.insert(at, (q, id));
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
            Some(self.entries.remove(index).0)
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
}
