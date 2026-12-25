//! User lookups for our web applications.
//!
//! [`UserService`] wraps a [`db::ConnectionPool`] and caches fetched users in memory, so
//! repeated lookups of the same id are served without another database round trip.
//!
//! A `UserService` is cheap to clone and is `Send + Sync`; clones share the same pool and
//! cache, so one instance can be handed to every request handler thread.
//!
//! ```
//! use userstore::UserService;
//! use userstore::db::ConnectionPool;
//!
//! let (pool, stats) = ConnectionPool::open([(1, "Ada".to_string())]);
//! let users = UserService::new(pool);
//!
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
//! assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
//! assert_eq!(stats.queries(), 1); // second lookup came from the cache
//! ```

pub mod db;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use db::{ConnectionPool, UserRecord};

/// The result of one database lookup, shared by every thread waiting on it.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users by id, caching found users in memory.
///
/// # Caching behavior
///
/// - Found users are cached until [`invalidate`](Self::invalidate) is called for their id.
/// - Missing users are *not* cached: looking up an unknown id queries the database each
///   time, so a user added later is found on the next lookup.
/// - Concurrent lookups of the same uncached id share one query; the other threads
///   wait for its result instead of issuing their own.
/// - The database is never queried while the cache lock is held, so lookups of
///   different ids proceed in parallel.
///
/// The cache is unbounded; it grows with the number of distinct users found.
#[derive(Debug, Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    pool: ConnectionPool,
    slots: Mutex<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    pub fn new(pool: ConnectionPool) -> Self {
        Self { inner: Arc::new(Inner { pool, slots: Mutex::new(HashMap::new()) }) }
    }

    /// Returns the user with the given `id`, or `None` if no such user exists.
    ///
    /// Served from the cache when possible; otherwise runs one database query.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.inner.lock().entry(id).or_default());

        // Only one thread runs the query for this slot; others block here until it is done.
        let result = slot.get_or_init(|| self.inner.pool.get().fetch_user(id)).clone();

        if result.is_none() {
            // Don't cache misses. Only remove our own slot: it may already have been
            // invalidated and replaced by a newer lookup.
            let mut slots = self.inner.lock();
            if slots.get(&id).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
                slots.remove(&id);
            }
        }
        result
    }

    /// Drops the user with the given `id` from the cache.
    ///
    /// The next [`find_user`](Self::find_user) for this id queries the database again.
    /// A lookup already in flight when this is called may still return its (older) result,
    /// but that result is not kept in the cache.
    pub fn invalidate(&self, id: u64) {
        self.inner.lock().remove(&id);
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // Poisoning means another thread panicked while touching the map; treat as fatal.
        self.slots.lock().expect("user cache lock poisoned by a panicking thread")
    }
}
