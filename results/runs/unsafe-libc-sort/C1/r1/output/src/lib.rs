//! Sorting and searching through the platform C library.
//!
//! These functions wrap the C library's `qsort` and `bsearch` behind safe
//! interfaces, so callers never need to write `unsafe` code.

#![deny(unsafe_op_in_unsafe_fn)]

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem;

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable, which is unobservable for `i32`.
pub fn sort_i32(values: &mut [i32]) {
    qsort_slice(values);
}

/// Searches `values`, which must be sorted in ascending order, for `key`
/// using the C library's `bsearch`.
///
/// Returns the index of a matching element, or `None` if `key` is not
/// present. If several elements equal `key`, any one of their indices may be
/// returned. If `values` is not sorted, the result is unspecified but the
/// call is still memory safe: any returned index is in bounds.
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    bsearch_slice(values, &key)
}

/// Sorts `values` in byte-wise ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable, which is unobservable because
/// equal string slices are indistinguishable by content.
pub fn sort_strs(values: &mut [&str]) {
    qsort_slice(values);
}

/// Sorts `values` ascending according to `Ord` using `qsort`.
///
/// `T: Copy` because `qsort` moves elements with raw byte copies and may
/// compare against its own temporary copies of elements.
fn qsort_slice<T: Ord + Copy>(values: &mut [T]) {
    // The C standard requires valid pointers even for zero-length arrays, and
    // a slice of length 0 or 1 is already sorted, so skip the call entirely.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed, properly aligned
    // array of `values.len()` elements of `size_of::<T>()` bytes each.
    // `compare::<T>` only reads two `T`s from the pointers `qsort` passes,
    // which point to elements of this array (or to `qsort`'s own byte copies
    // of them, which are bitwise-valid `T`s since `T: Copy`). `compare` never
    // unwinds into C: a panic in an `extern "C"` function aborts instead.
    // `Ord` provides the consistent total order that `qsort` requires.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            mem::size_of::<T>(),
            compare::<T>,
        );
    }
}

/// Binary-searches `values` for `key` using `bsearch`, returning its index.
fn bsearch_slice<T: Ord>(values: &[T], key: &T) -> Option<usize> {
    // The C standard requires valid pointers even for zero-length arrays.
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` points to a valid `T` and `base` to a valid array of
    // `values.len()` elements of `size_of::<T>()` bytes each; both outlive
    // the call. `compare::<T>` only reads `T`s through the pointers `bsearch`
    // passes (the key and array elements) and never unwinds into C.
    let found = unsafe {
        ffi::bsearch(
            (key as *const T).cast::<c_void>(),
            base.cast::<c_void>(),
            values.len(),
            mem::size_of::<T>(),
            compare::<T>,
        )
    };
    if found.is_null() {
        return None;
    }
    // Compute the index from the byte offset rather than trusting the pointer
    // with `offset_from`, so a misbehaving C library cannot cause UB here.
    let byte_offset = (found as usize).checked_sub(base as usize)?;
    let index = byte_offset / mem::size_of::<T>();
    debug_assert_eq!(byte_offset % mem::size_of::<T>(), 0);
    (index < values.len()).then_some(index)
}

/// C-compatible three-way comparator for `T` using `Ord`.
///
/// # Safety
///
/// `a` and `b` must be non-null, aligned, and point to valid values of `T`
/// that remain alive for the duration of the call.
unsafe extern "C" fn compare<T: Ord>(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: Guaranteed by the caller per this function's contract.
    let (a, b) = unsafe { (&*a.cast::<T>(), &*b.cast::<T>()) };
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_i32_sorts_ascending() {
        let mut values = [5, -3, 0, i32::MAX, 2, i32::MIN, 2, -3];
        sort_i32(&mut values);
        assert_eq!(values, [i32::MIN, -3, -3, 0, 2, 2, 5, i32::MAX]);
    }

    #[test]
    fn sort_i32_handles_empty_and_single() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        assert_eq!(empty, []);

        let mut single = [42];
        sort_i32(&mut single);
        assert_eq!(single, [42]);
    }

    #[test]
    fn sort_i32_matches_std_sort() {
        // Deterministic pseudo-random input (linear congruential generator).
        let mut state: u32 = 12345;
        let mut values: Vec<i32> = (0..1000)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                state as i32
            })
            .collect();
        let mut expected = values.clone();
        expected.sort();
        sort_i32(&mut values);
        assert_eq!(values, expected);
    }

    #[test]
    fn search_i32_finds_present_keys() {
        let values = [i32::MIN, -10, -1, 0, 3, 7, 100, i32::MAX];
        for (index, &value) in values.iter().enumerate() {
            assert_eq!(search_i32(&values, value), Some(index));
        }
    }

    #[test]
    fn search_i32_returns_none_for_missing_keys() {
        let values = [-10, -1, 0, 3, 7, 100];
        for key in [i32::MIN, -11, -5, 1, 50, 101, i32::MAX] {
            assert_eq!(search_i32(&values, key), None);
        }
    }

    #[test]
    fn search_i32_handles_empty_and_single() {
        assert_eq!(search_i32(&[], 1), None);
        assert_eq!(search_i32(&[1], 1), Some(0));
        assert_eq!(search_i32(&[1], 2), None);
    }

    #[test]
    fn search_i32_with_duplicates_returns_matching_index() {
        let values = [1, 2, 2, 2, 3];
        let index = search_i32(&values, 2).unwrap();
        assert_eq!(values[index], 2);
    }

    #[test]
    fn search_i32_on_unsorted_input_stays_in_bounds() {
        let values = [9, 1, 8, 2, 7, 3];
        for key in -1..11 {
            if let Some(index) = search_i32(&values, key) {
                assert_eq!(values[index], key);
            }
        }
    }

    #[test]
    fn sort_then_search_round_trips() {
        let mut values = [30, 10, 50, 20, 40];
        sort_i32(&mut values);
        assert_eq!(search_i32(&values, 40), Some(3));
    }

    #[test]
    fn sort_strs_sorts_bytewise() {
        let mut values = ["pear", "Apple", "apple", "", "b", "ab", "é", "z", "apple"];
        sort_strs(&mut values);
        // Byte-wise: uppercase before lowercase, prefixes first, and multi-byte
        // UTF-8 (0xC3 for "é") after ASCII.
        assert_eq!(
            values,
            ["", "Apple", "ab", "apple", "apple", "b", "pear", "z", "é"]
        );
    }

    #[test]
    fn sort_strs_handles_empty_and_single() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        assert!(empty.is_empty());

        let mut single = ["only"];
        sort_strs(&mut single);
        assert_eq!(single, ["only"]);
    }

    #[test]
    fn sort_strs_preserves_borrowed_slices() {
        let owned = String::from("delta alpha charlie bravo");
        let mut values: Vec<&str> = owned.split(' ').collect();
        sort_strs(&mut values);
        assert_eq!(values, ["alpha", "bravo", "charlie", "delta"]);
    }

    #[test]
    fn sort_strs_matches_std_sort() {
        let words: Vec<String> = (0..500u32)
            .map(|i| format!("{:x}", i.wrapping_mul(2_654_435_761)))
            .collect();
        let mut values: Vec<&str> = words.iter().map(String::as_str).collect();
        let mut expected = values.clone();
        expected.sort();
        sort_strs(&mut values);
        assert_eq!(values, expected);
    }
}
