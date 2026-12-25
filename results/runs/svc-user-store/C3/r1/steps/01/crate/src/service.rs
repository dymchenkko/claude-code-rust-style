//! Cached user lookups shared across threads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::db::{ConnectionPool, UserRecord};

/// Looks up users, caching fetched records in memory.
///
/// `UserService` is cheap to clone: clones share the same connection pool and cache,
/// so one instance can be created at startup and handed to every request handler.
/// It is `Send + Sync` and may be used from many threads at once.
///
/// # Caching behavior
///
/// - Users that exist are cached after the first lookup and served from memory until
///   [`invalidate`](Self::invalidate) is called for their id.
/// - Missing users are *not* cached, so a user created later is found by the next lookup.
/// - Concurrent lookups of the same uncached id are coalesced into a single query; the
///   other callers wait for that query and share its result.
/// - Once `invalidate(id)` returns, every lookup that starts afterwards queries the
///   database again, even if a query for `id` was already in flight.
///
/// The cache is unbounded: every distinct existing user that was looked up stays in
/// memory until invalidated.
///
/// # Examples
///
/// ```
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(1, "Ada".to_string())]);
/// let users = UserService::new(pool);
///
/// assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
/// assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_string()));
/// assert_eq!(stats.queries(), 1); // second lookup served from cache
///
/// users.invalidate(1);
/// users.find_user(1);
/// assert_eq!(stats.queries(), 2);
/// ```
#[derive(Debug, Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    pool: ConnectionPool,
    /// One slot per id that is cached or currently being fetched.
    ///
    /// The map lock is only held for map operations, never across a query, so lookups
    /// of different ids do not block each other.
    slots: Mutex<HashMap<u64, Arc<Slot>>>,
}

/// Cache entry for a single id.
///
/// The value lock is held while the database is queried, which makes concurrent
/// lookups of the same id wait for the in-flight query instead of issuing their own.
#[derive(Debug, Default)]
struct Slot {
    value: Mutex<Option<UserRecord>>,
}

impl UserService {
    /// Creates a service that queries users through `pool`.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            inner: Arc::new(Inner { pool, slots: Mutex::new(HashMap::new()) }),
        }
    }

    /// Returns the user with the given `id`, or `None` if no such user exists.
    ///
    /// Served from the cache when possible; otherwise queries the database and caches
    /// the result if the user exists.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock was poisoned, i.e. another thread panicked while
    /// using the cache (for example inside a database query).
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.lock_slots().entry(id).or_default());

        let mut value = slot.value.lock().expect("user cache slot poisoned");
        if let Some(user) = value.as_ref() {
            return Some(user.clone());
        }

        let fetched = self.inner.pool.get().fetch_user(id);
        if let Some(user) = &fetched {
            *value = Some(user.clone());
        } else {
            // Don't keep empty slots for ids that don't exist; otherwise lookups of
            // arbitrary ids would grow the map without bound. Only remove the slot if
            // it is still ours (it may have been invalidated and replaced meanwhile).
            let mut slots = self.lock_slots();
            if slots.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                slots.remove(&id);
            }
        }
        fetched
    }

    /// Drops the user with the given `id` from the cache.
    ///
    /// The next lookup of `id` queries the database again. Does nothing if the user
    /// is not cached.
    ///
    /// # Panics
    ///
    /// Panics if the cache lock was poisoned by a panic on another thread.
    pub fn invalidate(&self, id: u64) {
        // Detaching the slot (rather than clearing it) ensures an in-flight query that
        // started before this call cannot repopulate the cache with its result.
        self.lock_slots().remove(&id);
    }

    fn lock_slots(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Arc<Slot>>> {
        self.inner.slots.lock().expect("user cache map poisoned")
    }
}
