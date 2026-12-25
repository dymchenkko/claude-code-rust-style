//! Sorting and searching through the platform C library.
//!
//! This crate provides safe wrappers around the C library's `qsort` and
//! `bsearch`, for use where results must match an existing C codebase that
//! uses those same routines.
//!
//! - [`sort_i32`] sorts integers ascending.
//! - [`search_i32`] binary-searches an ascending integer slice.
//! - [`sort_strs`] sorts string slices in byte-wise ascending order.
//!
//! All functions are safe to call. `qsort` is not a stable sort, but since
//! equal `i32` values and equal `&str` values are indistinguishable by
//! content, this is only observable by comparing the addresses of equal
//! string slices.
//!
//! # Examples
//!
//! ```
//! let mut values = [5, -1, 3, 0];
//! csort::sort_i32(&mut values);
//! assert_eq!(values, [-1, 0, 3, 5]);
//! assert_eq!(csort::search_i32(&values, 3), Some(2));
//! assert_eq!(csort::search_i32(&values, 4), None);
//! ```

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts an [`Ordering`] into the `<0`, `0`, `>0` convention used by C.
fn to_c(ordering: Ordering) -> c_int {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// C comparator for `i32` elements.
///
/// # Safety
///
/// `a` and `b` must each point to a readable, initialized `i32`. They need not
/// be aligned, since some `qsort` implementations compare elements held in
/// temporary buffers.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees both pointers reference initialized
    // `i32` values; `read_unaligned` imposes no alignment requirement.
    let (a, b) = unsafe { (a.cast::<i32>().read_unaligned(), b.cast::<i32>().read_unaligned()) };
    to_c(a.cmp(&b))
}

/// C comparator for `&str` elements, ordering them byte-wise.
///
/// # Safety
///
/// `a` and `b` must each point to a readable, bitwise copy of a valid `&str`
/// whose referent is still alive. They need not be aligned.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees both pointers reference bitwise copies of
    // live `&str` values. `&str` is `Copy`, so reading such a copy yields a
    // valid `&str`; `read_unaligned` imposes no alignment requirement.
    let (a, b) = unsafe { (a.cast::<&str>().read_unaligned(), b.cast::<&str>().read_unaligned()) };
    // `str`'s `Ord` compares the underlying bytes lexicographically.
    to_c(a.cmp(b))
}

/// Sorts `values` in place with the C library's `qsort`, using `compare`.
///
/// # Safety
///
/// `compare` must be sound to call on pointers to (possibly unaligned)
/// bitwise copies of elements of `values`, must not unwind, and `T` must be
/// `Copy` so that `qsort`'s byte-wise moves produce valid values.
unsafe fn qsort_slice<T: Copy>(values: &mut [T], compare: ffi::Comparator) {
    // Fewer than two elements are already sorted. Returning early also avoids
    // passing the dangling pointer of an empty slice to C.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a live, exclusively borrowed slice, so its pointer
    // is valid for reads and writes of `len * size_of::<T>()` bytes. `T` is
    // `Copy`, so byte-wise moves performed by `qsort` leave valid values and
    // no destructors are skipped. The caller guarantees `compare` is sound for
    // these elements.
    unsafe {
        ffi::qsort(values.as_mut_ptr().cast(), values.len(), size_of::<T>(), compare);
    }
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// # Examples
///
/// ```
/// let mut values = [3, i32::MIN, 1, i32::MAX, 1];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [i32::MIN, 1, 1, 3, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    // SAFETY: `compare_i32` reads `i32` values without alignment requirements
    // and cannot panic; `i32` is `Copy`.
    unsafe { qsort_slice(values, compare_i32) };
}

/// Sorts string slices in byte-wise ascending order using the C library's `qsort`.
///
/// Byte-wise order equals Unicode code point order for UTF-8 strings; it is
/// not locale-aware, and uppercase ASCII sorts before lowercase.
///
/// # Examples
///
/// ```
/// let mut values = ["pear", "Apple", "apple", ""];
/// csort::sort_strs(&mut values);
/// assert_eq!(values, ["", "Apple", "apple", "pear"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    // SAFETY: `compare_str` reads `&str` copies without alignment
    // requirements and cannot panic; `&str` is `Copy`. Every element borrows
    // data that outlives this call.
    unsafe { qsort_slice(values, compare_str) };
}

/// Finds `key` in an ascending `values` slice using the C library's `bsearch`.
///
/// Returns the index of a matching element, or `None` if there is none. If
/// several elements equal `key`, any one of their indices may be returned.
///
/// If `values` is not sorted ascending, the result is unspecified (it may be
/// `None` or an index of a different element), but the call remains safe.
///
/// # Panics
///
/// Panics only if the C library's `bsearch` is broken and returns a pointer
/// outside `values`.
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
    // Avoid passing the dangling pointer of an empty slice to C.
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` lives on the stack for the whole call and `base` is valid
    // for reads of `values.len()` `i32`s. `compare_i32` reads `i32` values
    // without alignment requirements and cannot panic.
    let found = unsafe {
        ffi::bsearch(
            (&raw const key).cast(),
            base.cast(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        )
    };
    if found.is_null() {
        return None;
    }
    let found = found.cast_const().cast::<i32>();
    // `bsearch` only returns null or a pointer to an element of the array,
    // so a pointer outside it indicates a broken C library.
    let index = found
        .addr()
        .checked_sub(base.addr())
        .map(|offset| offset / size_of::<i32>())
        .filter(|&index| index < values.len());
    assert!(index.is_some(), "bsearch returned a pointer outside the searched slice");
    index
}
