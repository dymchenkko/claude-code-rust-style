//! Database access layer (provided; do not modify).
//!
//! This is a stand-in for a real database driver: users live in memory, and every
//! query is counted so callers can observe how many round trips were made.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A user row as stored in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRecord {
    /// Primary key.
    pub id: u64,
    /// Display name.
    pub name: String,
}

/// Counts the queries a [`ConnectionPool`] has run.
#[derive(Debug, Clone)]
pub struct PoolStats {
    queries: Arc<AtomicUsize>,
}

impl PoolStats {
    /// Number of queries run so far.
    pub fn queries(&self) -> usize {
        self.queries.load(Ordering::SeqCst)
    }
}

/// A pool of database connections. Not cloneable: it owns the underlying connections.
#[derive(Debug)]
pub struct ConnectionPool {
    rows: HashMap<u64, String>,
    queries: Arc<AtomicUsize>,
}

impl ConnectionPool {
    /// Opens a pool over the given rows and returns it with a handle to its query counter.
    pub fn open(rows: impl IntoIterator<Item = (u64, String)>) -> (Self, PoolStats) {
        let queries = Arc::new(AtomicUsize::new(0));
        let pool = Self { rows: rows.into_iter().collect(), queries: Arc::clone(&queries) };
        (pool, PoolStats { queries })
    }

    /// Checks out a connection.
    pub fn get(&self) -> Connection<'_> {
        Connection { pool: self }
    }
}

/// A connection checked out of a [`ConnectionPool`].
#[derive(Debug)]
pub struct Connection<'pool> {
    pool: &'pool ConnectionPool,
}

impl Connection<'_> {
    /// Runs `SELECT id, name FROM users WHERE id = ?`.
    pub fn fetch_user(&self, id: u64) -> Option<UserRecord> {
        self.pool.queries.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(1));
        self.pool.rows.get(&id).map(|name| UserRecord { id, name: name.clone() })
    }
}
