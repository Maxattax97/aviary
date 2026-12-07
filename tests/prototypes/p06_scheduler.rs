//! Standalone P-06 scheduling experiment; not used by Aviary or the transport.
//! Run with rustc --test; this does not verify live network behavior.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

// Identity tokens are Arc allocations: no counter wrap and no reuse while a lease exists.
#[derive(Clone, Debug)]
struct Token(Arc<()>);
impl Token {
    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
struct Entry {
    token: Token,
    ready: bool,
}
#[derive(Default)]
struct State {
    entries: HashMap<u64, Entry>,
    ready: VecDeque<(u64, Token)>,
}
#[derive(Default, Clone)]
struct Scheduler(Arc<Mutex<State>>);
struct Lease {
    scheduler: Scheduler,
    key: u64,
    token: Token,
}
impl Scheduler {
    fn replace(&self, key: u64) -> Token {
        let mut s = self.0.lock().expect("scheduler lock");
        s.ready.retain(|(k, _)| *k != key);
        let token = Token(Arc::new(()));
        s.entries.insert(
            key,
            Entry {
                token: token.clone(),
                ready: true,
            },
        );
        s.ready.push_back((key, token.clone()));
        token
    }
    fn remove(&self, key: u64, token: &Token) {
        let mut s = self.0.lock().expect("scheduler lock");
        if s.entries
            .get(&key)
            .is_some_and(|entry| entry.token.same(token))
        {
            s.entries.remove(&key);
            s.ready.retain(|(k, _)| *k != key);
        }
    }
    fn acquire(&self) -> Option<Lease> {
        let mut s = self.0.lock().expect("scheduler lock");
        let (key, token) = s.ready.pop_front()?;
        let entry = s.entries.get_mut(&key).expect("ready entry must exist");
        assert!(entry.ready && entry.token.same(&token));
        entry.ready = false;
        Some(Lease {
            scheduler: self.clone(),
            key,
            token,
        })
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut s = self.scheduler.0.lock().expect("scheduler lock");
        if let Some(entry) = s.entries.get_mut(&self.key) {
            if entry.token.same(&self.token) && !entry.ready {
                entry.ready = true;
                s.ready.push_back((self.key, self.token.clone()));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn churn_reclaims_ready_entries() {
        let q = Scheduler::default();
        for key in 0..100_000 {
            let t = q.replace(key);
            q.remove(key, &t);
        }
        let s = q.0.lock().expect("scheduler lock");
        assert_eq!((s.entries.len(), s.ready.len()), (0, 0));
    }
    #[test]
    fn replacement_fences_old_lease_and_old_disconnect() {
        let q = Scheduler::default();
        let old = q.replace(1);
        let lease = q.acquire().expect("ready lease");
        let new = q.replace(1);
        q.remove(1, &old);
        drop(lease);
        let lease = q.acquire().expect("ready lease");
        assert!(lease.token.same(&new));
        assert!(q.acquire().is_none());
    }
    #[test]
    fn dropped_lease_restores_fair_order() {
        let q = Scheduler::default();
        q.replace(1);
        q.replace(2);
        let first = q.acquire().expect("ready lease");
        assert_eq!(first.key, 1);
        drop(first);
        let second = q.acquire().expect("ready lease");
        assert_eq!(second.key, 2);
        drop(second);
        assert_eq!(q.acquire().expect("ready lease").key, 1);
    }
    #[test]
    fn remove_during_lease_prevents_resurrection() {
        let q = Scheduler::default();
        let t = q.replace(1);
        let lease = q.acquire().expect("ready lease");
        q.remove(1, &t);
        drop(lease);
        assert!(q.acquire().is_none());
        assert_eq!(q.0.lock().expect("scheduler lock").entries.len(), 0);
    }
    #[test]
    fn replacement_churn_does_not_accumulate_ready_entries() {
        let q = Scheduler::default();
        let old = q.replace(1);
        let lease = q.acquire().expect("ready lease");
        for _ in 0..100_000 {
            q.replace(1);
        }
        q.remove(1, &old);
        drop(lease);
        let s = q.0.lock().expect("scheduler lock");
        assert_eq!((s.entries.len(), s.ready.len()), (1, 1));
    }
}
