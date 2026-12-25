//! Sorting and searching through the platform C library.
//!
//! All functions in this crate delegate to the C library's `qsort` and
//! `bsearch`, so their ordering and search behavior matches C code that uses
//! the same routines. The functions are safe to call; all `unsafe` FFI
//! interaction is contained inside this crate.
//!
//! Note that `qsort` is not guaranteed to be stable, so equal elements may be
//! reordered. For the element types offered here, equal elements are
//! indistinguishable, so this is not observable.
//!
//! # Examples
//!
//! ```
//! let mut values = [3, -1, 2];
//! csort::sort_i32(&mut values);
//! assert_eq!(values, [-1, 2, 3]);
//! assert_eq!(csort::search_i32(&values, 2), Some(1));
//!
//! let mut words = ["pear", "apple", "fig"];
//! csort::sort_strs(&mut words);
//! assert_eq!(words, ["apple", "fig", "pear"]);
//! ```

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// # Examples
///
/// ```
/// let mut values = [5, i32::MIN, 0, i32::MAX, -7];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [i32::MIN, -7, 0, 5, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    qsort_ord(values);
}

/// Sorts string slices in byte-wise ascending order using the C library's `qsort`.
///
/// Byte-wise order is the same as the [`Ord`] implementation of [`str`], so
/// for example uppercase ASCII letters sort before lowercase ones.
///
/// # Examples
///
/// ```
/// let mut words = ["banana", "Cherry", "apple"];
/// csort::sort_strs(&mut words);
/// assert_eq!(words, ["Cherry", "apple", "banana"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    qsort_ord(values);
}

/// Finds `key` in `values` using the C library's `bsearch` and returns its index.
///
/// `values` must be sorted in ascending order (for example with
/// [`sort_i32`]). Returns `None` if `key` is not present. If `key` occurs
/// more than once, the index of any one of the matching elements may be
/// returned. If `values` is not sorted, the result is unspecified (but
/// any returned index is always in bounds and refers to an element equal to `key`).
///
/// # Panics
///
/// Panics only if the C library's `bsearch` is defective and returns a
/// pointer that does not refer to an element of `values`.
///
/// # Examples
///
/// ```
/// let values = [1, 3, 5, 7];
/// assert_eq!(csort::search_i32(&values, 5), Some(2));
/// assert_eq!(csort::search_i32(&values, 4), None);
/// ```
#[must_use]
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    if values.is_empty() {
        // Avoid handing a dangling pointer to C, which requires valid
        // pointers even for zero-length arrays.
        return None;
    }

    let base = values.as_ptr();
    // SAFETY: `base` points to `values.len()` initialized, properly aligned
    // `i32`s that stay borrowed (and thus valid and unmodified) for the whole
    // call. `key` points to a live `i32` on our stack. `compare::<i32>`
    // matches the element type and never unwinds.
    let found = unsafe {
        ffi::bsearch(
            (&raw const key).cast::<c_void>(),
            base.cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare::<i32>,
        )
    };

    if found.is_null() {
        return None;
    }

    // Compute the index without trusting the C library: plain address
    // arithmetic is safe, and we verify the result lands on an element.
    let offset = (found as usize).wrapping_sub(base as usize);
    let index = offset / size_of::<i32>();
    assert!(
        offset.is_multiple_of(size_of::<i32>()) && index < values.len(),
        "bsearch returned a pointer outside the searched slice (byte offset {offset}, len {})",
        values.len()
    );
    Some(index)
}

/// Sorts `values` ascending by their [`Ord`] implementation via `qsort`.
///
/// Callers must only use element types whose `Ord` implementation does not
/// panic: a panic inside the `extern "C"` comparator aborts the process.
fn qsort_ord<T: Ord>(values: &mut [T]) {
    if values.len() < 2 {
        // Nothing to sort; also avoids passing a dangling pointer to C for
        // empty slices.
        return;
    }

    // SAFETY: the pointer and length describe the exclusively borrowed slice,
    // so `qsort` may freely read and permute its elements. `qsort` moves
    // elements bytewise, which is how Rust moves values anyway, and it only
    // permutes the existing elements, so every element stays initialized and
    // none is duplicated or dropped. `compare::<T>` matches the element type
    // and cannot unwind across the FFI boundary (`extern "C"` aborts on panic).
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<T>(),
            compare::<T>,
        );
    }
}

/// C comparator that orders two `T`s by their [`Ord`] implementation.
///
/// # Safety
///
/// `a` and `b` must point to valid, properly aligned, initialized `T`s that
/// are not mutated for the duration of the call.
unsafe extern "C" fn compare<T: Ord>(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: guaranteed by the caller; `qsort`/`bsearch` pass pointers to
    // elements of the array (or the key) we handed them, all of type `T`.
    let (a, b) = unsafe { (&*a.cast::<T>(), &*b.cast::<T>()) };
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
