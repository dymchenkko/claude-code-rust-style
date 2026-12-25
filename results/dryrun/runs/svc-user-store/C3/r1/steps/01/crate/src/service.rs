//! Cached user lookups shared across request handlers.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock, RwLock};

use crate::db::{ConnectionPool, UserRecord};

/// The result of one database lookup, filled in exactly once.
///
/// Concurrent lookups of the same id share one slot, so only the first of them
/// queries the database while the others wait for its result.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching every user found so repeated lookups skip the database.
///
/// `UserService` is `Send + Sync` and cheap to [`Clone`]: clones share the same
/// pool and cache, so one instance can be handed to every request handler.
///
/// # Caching behavior
///
/// - Users that exist are cached until [`invalidate`](Self::invalidate) is called.
/// - Lookups for ids that don't exist are *not* cached, so a user created later is
///   found by the next lookup.
/// - Concurrent lookups of the same uncached id run a single query; the other
///   callers block until it finishes and receive the same result.
/// - Lookups of different ids never wait on each other's queries.
/// - The cache is unbounded; it grows with the number of distinct users found.
///
/// # Examples
///
/// ```
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(1, "ada".to_string())]);
/// let users = UserService::new(pool);
///
/// assert_eq!(users.find_user(1).unwrap().name, "ada");
/// assert_eq!(users.find_user(1).unwrap().name, "ada");
/// assert_eq!(stats.queries(), 1); // second lookup came from the cache
///
/// users.invalidate(1);
/// users.find_user(1);
/// assert_eq!(stats.queries(), 2);
/// ```
#[derive(Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

struct Inner {
    pool: ConnectionPool,
    cache: RwLock<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            inner: Arc::new(Inner {
                pool,
                cache: RwLock::new(HashMap::new()),
            }),
        }
    }

    /// Returns the user with `id`, or `None` if no such user exists.
    ///
    /// Served from the cache when possible; otherwise runs one database query.
    ///
    /// # Panics
    ///
    /// Panics if another thread panicked while holding the cache lock.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = self.slot(id);
        // The map lock is not held here, so a slow query only blocks callers
        // asking for this same id.
        let user = slot
            .get_or_init(|| self.inner.pool.get().fetch_user(id))
            .clone();

        if user.is_none() {
            // Don't remember misses. Only remove the slot if it is still the one we
            // used; it may already have been invalidated and replaced.
            let mut cache = self.inner.cache.write().expect("user cache lock poisoned");
            if cache.get(&id).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the cached entry for `id`, so the next lookup queries the database.
    ///
    /// A lookup already in progress for `id` still returns its result to its
    /// callers, but that result is not added back to the cache.
    ///
    /// # Panics
    ///
    /// Panics if another thread panicked while holding the cache lock.
    pub fn invalidate(&self, id: u64) {
        self.inner
            .cache
            .write()
            .expect("user cache lock poisoned")
            .remove(&id);
    }

    /// Returns the slot for `id`, creating an empty one if none exists.
    fn slot(&self, id: u64) -> Slot {
        if let Some(slot) = self
            .inner
            .cache
            .read()
            .expect("user cache lock poisoned")
            .get(&id)
        {
            return Arc::clone(slot);
        }
        let mut cache = self.inner.cache.write().expect("user cache lock poisoned");
        Arc::clone(cache.entry(id).or_default())
    }
}

impl fmt::Debug for UserService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cached = self.inner.cache.read().map_or(0, |c| c.len());
        f.debug_struct("UserService")
            .field("cached", &cached)
            .finish_non_exhaustive()
    }
}
