//! Sorting and searching through the platform C library.
//!
//! This crate exposes safe wrappers around the C library's `qsort` and
//! `bsearch`, so that ordering and lookup behave identically to an existing
//! C codebase that uses the same functions.
//!
//! All functions are safe to call. Internally, each one passes a Rust
//! comparator with C linkage to the C library; the comparators never panic,
//! so no unwinding crosses the FFI boundary.
//!
//! Sorting is **not stable**: `qsort` makes no guarantee about the relative
//! order of elements that compare equal.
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
use std::mem::size_of;

/// Converts a Rust ordering into the `<0 / 0 / >0` convention used by C.
fn to_c(ordering: Ordering) -> c_int {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Compares two `i32` values for `qsort` / `bsearch`.
///
/// # Safety
///
/// Both pointers must point to readable, initialized `i32` values. They need
/// not be aligned: some C library implementations hand the comparator
/// pointers into temporary buffers, so values are read with
/// `read_unaligned` to avoid relying on alignment guarantees C does not make.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller (the C library, invoked only from this module)
    // passes pointers to elements of the `i32` slice we handed it, to copies
    // of such elements, or to the `i32` key. All are valid for reads of
    // `size_of::<i32>()` bytes; alignment is not assumed.
    let (a, b) = unsafe {
        (
            a.cast::<i32>().read_unaligned(),
            b.cast::<i32>().read_unaligned(),
        )
    };
    to_c(a.cmp(&b))
}

/// Compares two `&str` values byte-wise for `qsort`.
///
/// # Safety
///
/// Both pointers must point to readable, initialized `&str` values (bitwise
/// copies of valid `&str`s are fine). They need not be aligned.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The C library passes pointers to elements of the `&str` slice
    // we handed it, or to bitwise copies of those elements. `qsort` only
    // moves elements bytewise, so every value read is a valid `&str` that
    // borrows data outliving the sort call. Alignment is not assumed.
    let (a, b) = unsafe {
        (
            a.cast::<&str>().read_unaligned(),
            b.cast::<&str>().read_unaligned(),
        )
    };
    // `str`'s `Ord` is lexicographic over the UTF-8 bytes.
    to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not stable, which is unobservable for `i32`.
///
/// # Examples
///
/// ```
/// let mut values = [i32::MAX, 0, i32::MIN];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [i32::MIN, 0, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    // C requires valid pointers even for zero-length arrays, which an empty
    // Rust slice's dangling pointer is not; short slices are already sorted.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a live, exclusively borrowed slice of `len`
    // contiguous `i32`s, matching `nmemb` and `size`. `qsort` only permutes
    // elements in place, and any bit pattern is a valid `i32`. The
    // comparator upholds its contract (see `compare_i32`), imposes a total
    // order, and cannot panic, so no unwinding crosses into C.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        );
    }
}

/// Finds `key` in `values` using the C library's `bsearch`, returning its index.
///
/// `values` must be sorted in ascending order (for example by [`sort_i32`]).
/// If it is not, the result is unspecified but still either `None` or an
/// in-bounds index. If `key` occurs more than once, the index of any one of
/// the occurrences may be returned.
///
/// # Panics
///
/// Panics if the C library's `bsearch` returns a pointer that does not point
/// at an element of `values`, which indicates a broken C library.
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
    // See `sort_i32`: avoid passing C a dangling pointer for empty input.
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` lives on our stack for the whole call, and `values` is a
    // live slice of `len` contiguous `i32`s, matching `nmemb` and `size`.
    // `bsearch` only reads. The comparator upholds its contract (see
    // `compare_i32`) and cannot panic.
    let found = unsafe {
        ffi::bsearch(
            (&raw const key).cast::<c_void>(),
            base.cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        )
    };
    if found.is_null() {
        return None;
    }
    // Compute the index with address arithmetic rather than `offset_from`,
    // so a misbehaving C library cannot cause UB here; we only trust it as
    // far as the bounds check below.
    let offset = (found as usize).wrapping_sub(base as usize);
    let index = offset / size_of::<i32>();
    assert!(
        offset.is_multiple_of(size_of::<i32>()) && index < values.len(),
        "bsearch returned a pointer outside the searched slice (byte offset {offset}, len {})",
        values.len()
    );
    Some(index)
}

/// Sorts `values` in byte-wise ascending order using the C library's `qsort`.
///
/// Strings are compared lexicographically by their UTF-8 bytes, which is the
/// same order as `str`'s [`Ord`] and as C's `strcmp` on strings without
/// interior NUL bytes. The sort is not stable: equal strings that borrow from
/// different locations may end up in either order.
///
/// # Examples
///
/// ```
/// let mut values = ["b", "B", "a", "ab", ""];
/// csort::sort_strs(&mut values);
/// assert_eq!(values, ["", "B", "a", "ab", "b"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    // See `sort_i32`: avoid passing C a dangling pointer for empty input.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a live, exclusively borrowed slice of `len`
    // contiguous `&str`s, matching `nmemb` and `size`. `qsort` only permutes
    // elements bytewise, so the slice afterwards holds exactly the original
    // `&str` values in some order; `&str` is `Copy` and has no drop glue, so
    // bitwise moves and temporary copies are sound. The comparator upholds
    // its contract (see `compare_str`), imposes a total order, and cannot
    // panic, so no unwinding crosses into C.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<&str>(),
            compare_str,
        );
    }
}
