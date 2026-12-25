This crate is a library that several of our web applications use to look up users. The
database access layer is already written in `src/db.rs` (don't change it): a
`ConnectionPool` hands out connections, and `Connection::fetch_user` runs one query.

Add a `UserService` type:

- `UserService::new(pool)` takes ownership of a `ConnectionPool`.
- `find_user(&self, id: u64) -> Option<UserRecord>` returns the user, or `None` if there is no
  such user. Queries are slow, so keep users that were already fetched in an in-memory cache
  and serve repeated lookups from it without querying the database again.
- `invalidate(&self, id: u64)` drops one user from the cache so the next lookup queries again.

In the applications, request handlers run on many threads at once, and all of them use the
same `UserService`. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
