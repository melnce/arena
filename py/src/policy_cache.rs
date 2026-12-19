//! Thread-local parsed-policy cache for `Game` methods.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;

use arena_engine::AnyPolicy;
use pyo3::prelude::*;

const POLICY_CACHE_CAP: usize = 16;

fn policy_cache_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| match std::env::var("ARENA_POLICY_CACHE") {
        Ok(v) if v == "0" => false,
        _ => true,
    })
}

struct PolicyCache {
    map: HashMap<String, AnyPolicy>,
    /// Front is the entry used longest ago; back is most recently used.
    order: VecDeque<String>,
}

impl PolicyCache {
    fn new() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn get_clone(&mut self, key: &str) -> Option<AnyPolicy> {
        let hit = self.map.get(key)?.clone();
        self.touch(key);
        Some(hit)
    }

    fn insert(&mut self, key: String, value: AnyPolicy) {
        if self.map.contains_key(&key) {
            self.map.insert(key.clone(), value);
            self.touch(&key);
            return;
        }
        while self.map.len() >= POLICY_CACHE_CAP {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value);
    }

    fn touch(&mut self, key: &str) {
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_string());
    }

    fn len(&self) -> usize {
        self.map.len()
    }
}

thread_local! {
    static POLICY_CACHE: RefCell<PolicyCache> = RefCell::new(PolicyCache::new());
}

/// Parse `policy` for a `Game` method.
///
/// Hits a thread-local map keyed by the exact string (at most 16; the entry
/// used longest ago is dropped). Each caller receives a fresh [`Clone`] of
/// the stored parse, so stats, bases, and per-turn caches do not survive
/// from one call to the next. A parse error is not stored. After the first
/// successful parse of a string, a network or table file that later changes
/// on disk is not noticed. Set `ARENA_POLICY_CACHE=0` (read once, at first
/// use) to parse on every call.
pub(crate) fn parse_game_policy(policy: &str) -> Result<AnyPolicy, String> {
    if !policy_cache_enabled() {
        return AnyPolicy::parse_spec(policy);
    }
    POLICY_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        if let Some(hit) = cache.get_clone(policy) {
            return Ok(hit);
        }
        let parsed = AnyPolicy::parse_spec(policy)?;
        cache.insert(policy.to_string(), parsed.clone());
        Ok(parsed)
    })
}

/// Entries in this thread's policy cache (`0` when the cache is off).
#[pyfunction]
#[pyo3(name = "_policy_cache_len")]
pub fn policy_cache_len() -> usize {
    if !policy_cache_enabled() {
        return 0;
    }
    POLICY_CACHE.with(|slot| slot.borrow().len())
}
