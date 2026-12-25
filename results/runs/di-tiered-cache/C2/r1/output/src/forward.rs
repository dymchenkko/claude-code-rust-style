//! Forwarding [`Store`] impls for smart pointers and references.
//!
//! These let a [`TieredCache`](crate::TieredCache) hold `Box<dyn Store>` when
//! the store type is chosen at runtime, or borrow a store via `&mut S`.

use crate::store::Store;

impl<S: Store + ?Sized> Store for Box<S> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        (**self).get(key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        (**self).put(key, value);
    }

    fn delete(&mut self, key: &str) {
        (**self).delete(key);
    }
}

impl<S: Store + ?Sized> Store for &mut S {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        (**self).get(key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        (**self).put(key, value);
    }

    fn delete(&mut self, key: &str) {
        (**self).delete(key);
    }
}
