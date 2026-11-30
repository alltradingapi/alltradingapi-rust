//! In-memory TTL cache.
//!
//! Used only for the cheap, slow-changing metadata endpoints (`assets()`) by
//! default. Candles and analysis are never cached client-side.
#![allow(dead_code)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::Value;

struct Entry {
    expires_at: Instant,
    value: Value,
}

/// A bounded time-to-live cache keyed by string.
pub struct TtlCache {
    ttl: Duration,
    maxsize: usize,
    store: HashMap<String, Entry>,
}

impl TtlCache {
    pub fn new(ttl_seconds: f64) -> Self {
        TtlCache::with_capacity(ttl_seconds, 128)
    }

    pub fn with_capacity(ttl_seconds: f64, maxsize: usize) -> Self {
        let ttl = Duration::from_secs_f64(ttl_seconds.max(0.0));
        TtlCache {
            ttl,
            maxsize: maxsize.max(1),
            store: HashMap::new(),
        }
    }

    /// Configured time-to-live in seconds.
    pub fn ttl_seconds(&self) -> f64 {
        self.ttl.as_secs_f64()
    }

    /// Return the cached value, or `None` when missing/expired.
    pub fn get(&mut self, key: &str) -> Option<Value> {
        let now = Instant::now();
        let expired = self.store.get(key)?.expires_at <= now;
        if expired {
            self.store.remove(key);
            return None;
        }
        self.store.get(key).map(|e| e.value.clone())
    }

    /// Store `value` under `key` for the configured TTL.
    pub fn put(&mut self, key: String, value: Value) {
        if self.ttl.is_zero() {
            return;
        }
        if self.store.len() >= self.maxsize && !self.store.contains_key(&key) {
            self.evict_oldest();
        }
        self.store.insert(
            key,
            Entry {
                expires_at: Instant::now() + self.ttl,
                value,
            },
        );
    }

    /// Drop every entry.
    pub fn clear(&mut self) {
        self.store.clear();
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    fn evict_oldest(&mut self) {
        if let Some(oldest_key) = self
            .store
            .iter()
            .min_by_key(|(_, e)| e.expires_at)
            .map(|(k, _)| k.clone())
        {
            self.store.remove(&oldest_key);
        }
    }
}
