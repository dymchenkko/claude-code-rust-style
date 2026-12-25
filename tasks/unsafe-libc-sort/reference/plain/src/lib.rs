//! Sorting and searching through the platform C library.

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

fn ordering_to_c(ordering: Ordering) -> c_int {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: qsort/bsearch only pass pointers to elements of the `[i32]` we handed them (or to
    // the key, which is an `i32`), so both point to valid, aligned `i32`s for this call.
    let (a, b) = unsafe { (&*a.cast::<i32>(), &*b.cast::<i32>()) };
    ordering_to_c(a.cmp(b))
}

unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: qsort only passes pointers to elements of the `[&str]` we handed it, so both point
    // to valid, aligned `&str` values that outlive this call.
    let (a, b) = unsafe { (&*a.cast::<&str>(), &*b.cast::<&str>()) };
    ordering_to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` ascending using the C library's `qsort`.
pub fn sort_i32(values: &mut [i32]) {
    // SAFETY: the pointer, length and element size describe exactly the `values` slice, which we
    // borrow mutably for the whole call; `compare_i32` only reads `i32`s and never unwinds.
    unsafe { ffi::qsort(values.as_mut_ptr().cast(), values.len(), size_of::<i32>(), compare_i32) }
}

/// Finds `key` in `values` (sorted ascending) using the C library's `bsearch`.
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    // SAFETY: `key` and the slice outlive the call, the length and element size describe the
    // slice exactly, and `compare_i32` only reads `i32`s.
    let found = unsafe {
        ffi::bsearch((&raw const key).cast(), values.as_ptr().cast(), values.len(), size_of::<i32>(), compare_i32)
    };
    if found.is_null() {
        return None;
    }
    // A non-null result points into `values`, so the offset is in bounds.
    let offset = (found as usize - values.as_ptr() as usize) / size_of::<i32>();
    Some(offset)
}

/// Sorts `values` in byte-wise ascending order using the C library's `qsort`.
pub fn sort_strs(values: &mut [&str]) {
    // SAFETY: as in `sort_i32`; qsort moves the `&str` values bitwise, which is valid because
    // they are plain fat pointers with no drop glue.
    unsafe { ffi::qsort(values.as_mut_ptr().cast(), values.len(), size_of::<&str>(), compare_str) }
}
