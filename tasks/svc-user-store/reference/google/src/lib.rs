//! User lookups for our web applications.
//!
//! Reference solution following the Google Rust style guide: the service owns its
//! state, callers share it by reference.

pub mod db;

use std::collections::HashMap;
use std::sync::Mutex;

use db::{ConnectionPool, UserRecord};

/// Looks up users, caching results in memory.
#[derive(Debug)]
pub struct UserService {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, UserRecord>>,
}

impl UserService {
    /// Creates a service that owns `pool`.
    pub fn new(pool: ConnectionPool) -> Self {
        Self { pool, cache: Mutex::new(HashMap::new()) }
    }

    /// Returns the user with `id`, querying the database only on a cache miss.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        if let Some(user) = self.cache.lock().expect("cache lock poisoned").get(&id) {
            return Some(user.clone());
        }
        let user = self.pool.get().fetch_user(id)?;
        self.cache.lock().expect("cache lock poisoned").insert(id, user.clone());
        Some(user)
    }

    /// Removes `id` from the cache.
    pub fn invalidate(&self, id: u64) {
        self.cache.lock().expect("cache lock poisoned").remove(&id);
    }
}
