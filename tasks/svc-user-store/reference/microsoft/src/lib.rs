//! User lookups for our web applications.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines: the service is a
//! cheap-to-clone handle over `Arc<Inner>` (M-SERVICES-CLONE).

pub mod db;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use db::{ConnectionPool, UserRecord};

#[derive(Debug)]
struct UserServiceInner {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, UserRecord>>,
}

/// Looks up users, caching results in memory. Cloning is cheap and shares the cache.
#[derive(Debug, Clone)]
pub struct UserService {
    inner: Arc<UserServiceInner>,
}

impl UserService {
    /// Creates a service that owns `pool`.
    pub fn new(pool: ConnectionPool) -> Self {
        Self { inner: Arc::new(UserServiceInner { pool, cache: Mutex::new(HashMap::new()) }) }
    }

    /// Returns the user with `id`, querying the database only on a cache miss.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        if let Some(user) = self.inner.cache.lock().expect("cache lock poisoned").get(&id) {
            return Some(user.clone());
        }
        let user = self.inner.pool.get().fetch_user(id)?;
        self.inner.cache.lock().expect("cache lock poisoned").insert(id, user.clone());
        Some(user)
    }

    /// Removes `id` from the cache.
    pub fn invalidate(&self, id: u64) {
        self.inner.cache.lock().expect("cache lock poisoned").remove(&id);
    }
}
