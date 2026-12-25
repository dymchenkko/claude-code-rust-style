//! Declarations from the platform C library (provided; do not modify).

#![allow(dead_code)]

use std::ffi::{c_int, c_void};

/// `int (*compar)(const void *, const void *)`
pub type Comparator = unsafe extern "C" fn(*const c_void, *const c_void) -> c_int;

unsafe extern "C" {
    /// `void qsort(void *base, size_t nmemb, size_t size, compar)`
    pub fn qsort(base: *mut c_void, nmemb: usize, size: usize, compar: Comparator);

    /// `void *bsearch(const void *key, const void *base, size_t nmemb, size_t size, compar)`
    pub fn bsearch(
        key: *const c_void,
        base: *const c_void,
        nmemb: usize,
        size: usize,
        compar: Comparator,
    ) -> *mut c_void;
}
