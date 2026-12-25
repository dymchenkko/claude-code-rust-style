//! Caching user lookups on top of the connection pool.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

use crate::db::{ConnectionPool, UserRecord};

/// The outcome of one database lookup, shared by every caller waiting on it.
///
/// Concurrent lookups of the same id block on the same slot, so only one of them
/// queries the database.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching every user it has fetched.
///
/// Cloning is cheap and yields a handle to the same pool and cache.
///
/// Only users that exist are cached: a lookup that finds no user is not remembered,
/// so a user created later is found on the next lookup. Cached users are served
/// until [`invalidate`](Self::invalidate) is called for their id; the cache is not
/// bounded and entries do not expire.
///
/// # Examples
///
/// ```
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(7, "grace".to_string())]);
/// let users = UserService::new(pool);
///
/// let handler = users.clone();
/// std::thread::spawn(move || handler.find_user(7)).join().unwrap();
///
/// assert!(users.find_user(7).is_some());
/// assert_eq!(stats.queries(), 1);
/// ```
#[derive(Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

struct Inner {
    pool: ConnectionPool,
    /// Per-id lookup slots. The lock is only held to find, insert or remove a slot,
    /// never while a query runs.
    cache: Mutex<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self { inner: Arc::new(Inner { pool, cache: Mutex::new(HashMap::new()) }) }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// A cached user is returned without querying the database. Otherwise the
    /// database is queried once, even if several threads look up the same id at
    /// the same time; they all wait for and share that one result.
    ///
    /// # Panics
    ///
    /// Panics if the cache lock is poisoned, i.e. another thread panicked while
    /// holding it.
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.cache().entry(id).or_default());

        let user = slot.get_or_init(|| self.inner.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Only remove our own slot: if it was invalidated
            // and replaced meanwhile, the replacement belongs to a newer lookup.
            let mut cache = self.cache();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the user with the given `id` from the cache.
    ///
    /// The next [`find_user`](Self::find_user) for this id queries the database.
    /// This includes a lookup already in flight: its result is still returned to
    /// the callers waiting on it, but it is not kept in the cache.
    ///
    /// # Panics
    ///
    /// Panics if the cache lock is poisoned, i.e. another thread panicked while
    /// holding it.
    pub fn invalidate(&self, id: u64) {
        self.cache().remove(&id);
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Slot>> {
        self.inner.cache.lock().expect("user cache lock poisoned by a panicking thread")
    }
}

impl fmt::Debug for UserService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cached = self.cache().values().filter(|slot| slot.get().is_some()).count();
        f.debug_struct("UserService").field("cached_users", &cached).finish_non_exhaustive()
    }
}
