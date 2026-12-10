//! The bookkeeping of the pre-cache, without threads or decoding (pure, unit tested): which pictures are wanted in which
//! order, which are ready, which are being decoded (and who waits for them), which failed, and how many bytes they hold.
//! A new plan keeps what it still wants and drops the rest, so paging one step adds one picture and drops one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A picture decoded for one size: the path of the file and the largest size it is fitted into.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// What a tile finds when it asks for its picture.
pub enum Lookup<V> {
    /// Decoded already.
    Hit(V),
    /// Being decoded: the waiter gets it.
    Waiting,
    /// Not wanted or not started: the tile decodes it itself.
    Miss,
}

/// A value that knows its size in memory.
pub trait Weighed {
    fn bytes(&self) -> usize;
}

pub struct Store<V, W> {
    wanted: Vec<Key>,
    wanted_set: HashSet<Key>,
    ready: HashMap<Key, V>,
    pending: HashMap<Key, Vec<W>>,
    failed: HashSet<Key>,
    used: usize,
    budget: usize,
}

impl<V: Clone + Weighed, W> Store<V, W> {
    pub fn new(budget: usize) -> Self {
        Self {
            wanted: Vec::new(),
            wanted_set: HashSet::new(),
            ready: HashMap::new(),
            pending: HashMap::new(),
            failed: HashSet::new(),
            used: 0,
            budget,
        }
    }

    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
    }

    /// Wants `keys` in this order, as many as fit into the budget when each takes `estimate` bytes (a picture that is
    /// ready counts with its real size). Everything else that is ready is dropped. Returns how many keys are wanted.
    pub fn plan(&mut self, keys: Vec<Key>, estimate: usize) -> usize {
        let mut total = 0usize;
        let mut wanted = Vec::with_capacity(keys.len());
        for key in keys {
            let bytes = self.ready.get(&key).map_or(estimate, Weighed::bytes);
            if total.saturating_add(bytes) > self.budget && !wanted.is_empty() {
                break;
            }
            total = total.saturating_add(bytes);
            wanted.push(key);
        }
        self.wanted_set = wanted.iter().cloned().collect();
        self.wanted = wanted;
        let set = &self.wanted_set;
        let mut freed = 0usize;
        self.ready.retain(|key, value| {
            let keep = set.contains(key);
            if !keep {
                freed += value.bytes();
            }
            keep
        });
        self.used = self.used.saturating_sub(freed);
        self.failed.retain(|key| set.contains(key));
        self.wanted.len()
    }

    /// The most wanted picture that is neither ready, nor being decoded, nor failed; it counts as being decoded from now.
    pub fn next_job(&mut self) -> Option<Key> {
        let key = self
            .wanted
            .iter()
            .find(|k| !self.ready.contains_key(*k) && !self.pending.contains_key(*k) && !self.failed.contains(*k))?
            .clone();
        self.pending.insert(key.clone(), Vec::new());
        Some(key)
    }

    pub fn lookup(&mut self, key: &Key, waiter: W) -> Lookup<V> {
        if let Some(value) = self.ready.get(key) {
            return Lookup::Hit(value.clone());
        }
        if let Some(waiters) = self.pending.get_mut(key) {
            waiters.push(waiter);
            return Lookup::Waiting;
        }
        Lookup::Miss
    }

    /// A decode of the pre-cache ended: the value is kept when it is still wanted and fits; the waiters are returned.
    pub fn finish(&mut self, key: &Key, result: Result<&V, ()>) -> Vec<W> {
        let waiters = self.pending.remove(key).unwrap_or_default();
        match result {
            Ok(value) => self.keep(key, value),
            Err(()) => {
                if self.wanted_set.contains(key) {
                    self.failed.insert(key.clone());
                }
            }
        }
        waiters
    }

    /// A picture a tile decoded itself: kept when it is wanted (the shown picture stays for stepping back to it).
    pub fn offer(&mut self, key: &Key, value: &V) {
        if !self.pending.contains_key(key) {
            self.keep(key, value);
        }
    }

    fn keep(&mut self, key: &Key, value: &V) {
        if !self.wanted_set.contains(key) || self.ready.contains_key(key) {
            return;
        }
        let bytes = value.bytes();
        if self.used.saturating_add(bytes) > self.budget {
            return;
        }
        self.used += bytes;
        self.ready.insert(key.clone(), value.clone());
    }

    /// The file at `path` changed: every size of it is dropped.
    pub fn forget(&mut self, path: &Path) -> usize {
        let before = self.ready.len();
        let mut freed = 0usize;
        self.ready.retain(|key, value| {
            let keep = key.path != path;
            if !keep {
                freed += value.bytes();
            }
            keep
        });
        self.used = self.used.saturating_sub(freed);
        self.failed.retain(|key| key.path != path);
        before - self.ready.len()
    }

    pub fn ready_value(&self, path: &Path) -> impl Iterator<Item = &V> {
        self.ready.iter().filter(move |(k, _)| k.path == path).map(|(_, v)| v)
    }

    pub fn clear(&mut self) {
        self.wanted.clear();
        self.wanted_set.clear();
        self.ready.clear();
        self.failed.clear();
        self.used = 0;
    }

    /// (ready pictures, bytes they hold, pictures being decoded).
    pub fn stats(&self) -> (usize, usize, usize) {
        (self.ready.len(), self.used, self.pending.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Pic(usize);
    impl Weighed for Pic {
        fn bytes(&self) -> usize {
            self.0
        }
    }

    fn key(name: &str) -> Key {
        Key {
            path: PathBuf::from(name),
            width: 100,
            height: 100,
        }
    }

    fn keys(names: &[&str]) -> Vec<Key> {
        names.iter().map(|n| key(n)).collect()
    }

    #[test]
    fn jobs_come_in_order_and_a_step_keeps_what_is_still_wanted() {
        let mut store: Store<Pic, u8> = Store::new(1000);
        store.plan(keys(&["a", "b", "c"]), 10);
        assert_eq!(store.next_job(), Some(key("a")));
        assert_eq!(store.next_job(), Some(key("b")));
        store.finish(&key("a"), Ok(&Pic(10)));
        store.finish(&key("b"), Ok(&Pic(10)));
        assert_eq!(store.next_job(), Some(key("c")));
        store.finish(&key("c"), Ok(&Pic(10)));
        assert_eq!(store.next_job(), None);
        // One step on: a leaves, d comes; b and c stay.
        store.plan(keys(&["b", "c", "d"]), 10);
        assert_eq!(store.stats(), (2, 20, 0));
        assert_eq!(store.next_job(), Some(key("d")));
        assert!(matches!(store.lookup(&key("b"), 0), Lookup::Hit(Pic(10))));
        assert!(matches!(store.lookup(&key("a"), 0), Lookup::Miss));
    }

    #[test]
    fn a_tile_waits_for_a_running_decode_and_the_budget_cuts_far_pictures() {
        let mut store: Store<Pic, u8> = Store::new(25);
        // Each picture is estimated at 10 bytes: only two of three fit.
        assert_eq!(store.plan(keys(&["a", "b", "c"]), 10), 2);
        assert_eq!(store.next_job(), Some(key("a")));
        assert!(matches!(store.lookup(&key("a"), 7), Lookup::Waiting));
        assert_eq!(store.finish(&key("a"), Ok(&Pic(10))), [7]);
        assert_eq!(store.next_job(), Some(key("b")));
        assert_eq!(store.next_job(), None);
        // A failed decode is not tried again while it is wanted.
        store.finish(&key("b"), Err(()));
        assert_eq!(store.next_job(), None);
        // A picture larger than the room left is not kept.
        store.offer(&key("b"), &Pic(20));
        assert_eq!(store.stats(), (1, 10, 0));
        assert_eq!(store.forget(Path::new("a")), 1);
        assert_eq!(store.stats(), (0, 0, 0));
    }
}
