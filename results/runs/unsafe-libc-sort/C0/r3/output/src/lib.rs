//! Sorting and searching through the platform C library.
//!
//! All public functions are safe to call; the `unsafe` FFI calls into `qsort`
//! and `bsearch` are encapsulated here.

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

fn ordering_to_c(ord: Ordering) -> c_int {
    match ord {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Comparator for `i32` elements.
///
/// # Safety
/// Both pointers must point to valid, properly aligned `i32` values.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: guaranteed by the caller (qsort/bsearch pass pointers to
    // elements of the i32 array we handed them, or to our i32 key).
    let (a, b) = unsafe { (*a.cast::<i32>(), *b.cast::<i32>()) };
    // Avoid `a - b`, which can overflow.
    ordering_to_c(a.cmp(&b))
}

/// Comparator for `&str` elements (byte-wise lexicographic order).
///
/// # Safety
/// Both pointers must point to valid, properly aligned `&str` values.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: guaranteed by the caller (qsort passes pointers to elements of
    // the `&str` array we handed it, or bitwise copies of them).
    let (a, b) = unsafe { (*a.cast::<&str>(), *b.cast::<&str>()) };
    ordering_to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable (irrelevant for `i32`).
pub fn sort_i32(values: &mut [i32]) {
    // Avoid handing C a dangling pointer for empty slices; nothing to do anyway.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed buffer of `len`
    // properly aligned `i32`s of size `size_of::<i32>()`. The comparator only
    // reads `i32`s through the pointers it is given, never panics, and
    // implements a consistent total order. `i32` is `Copy`, so bitwise moves
    // performed by `qsort` are valid.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        );
    }
}

/// Searches a slice sorted in ascending order for `key` using the C library's
/// `bsearch`, returning the index of a matching element.
///
/// If several elements equal `key`, any one of their indices may be returned.
/// If `values` is not sorted, the result is unspecified (but still memory
/// safe: any returned index is in bounds and `values[i] == key`).
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` and `values` are valid for reads for the duration of the
    // call; `values` holds `len` aligned `i32`s of size `size_of::<i32>()`.
    // The comparator only reads `i32`s and never panics.
    let found = unsafe {
        ffi::bsearch(
            (&key as *const i32).cast::<c_void>(),
            base.cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        )
    };
    if found.is_null() {
        return None;
    }
    // Compute the index with plain address arithmetic and verify it rather
    // than trusting the returned pointer blindly.
    let offset = (found as usize).checked_sub(base as usize)?;
    if offset % size_of::<i32>() != 0 {
        return None;
    }
    let index = offset / size_of::<i32>();
    match values.get(index) {
        Some(&v) if v == key => Some(index),
        _ => None,
    }
}

/// Sorts string slices in byte-wise ascending order using the C library's
/// `qsort`.
///
/// The sort is not guaranteed to be stable, but equal `&str`s are
/// indistinguishable by content.
pub fn sort_strs(values: &mut [&str]) {
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed buffer of `len`
    // properly aligned `&str`s of size `size_of::<&str>()`. `&str` is `Copy`,
    // so bitwise moves performed by `qsort` are valid and the result is a
    // permutation of the original elements. The comparator only reads `&str`s
    // through the pointers it is given, never panics, and implements a
    // consistent total order.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<&str>(),
            compare_str,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_i32_basic() {
        let mut v = [5, -3, 9, 0, 2, 2, -3];
        sort_i32(&mut v);
        assert_eq!(v, [-3, -3, 0, 2, 2, 5, 9]);
    }

    #[test]
    fn sort_i32_edge_cases() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        let mut one = [42];
        sort_i32(&mut one);
        assert_eq!(one, [42]);
        // Extremes would break a naive `a - b` comparator.
        let mut v = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut v);
        assert_eq!(v, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
    }

    #[test]
    fn sort_i32_matches_std() {
        // Simple deterministic LCG for pseudo-random data.
        let mut state: u32 = 12345;
        let mut v: Vec<i32> = (0..1000)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                state as i32
            })
            .collect();
        let mut expected = v.clone();
        expected.sort();
        sort_i32(&mut v);
        assert_eq!(v, expected);
    }

    #[test]
    fn search_i32_found_and_missing() {
        let v = [-10, -3, 0, 4, 7, 100];
        for (i, &x) in v.iter().enumerate() {
            assert_eq!(search_i32(&v, x), Some(i));
        }
        for missing in [-11, -5, 1, 5, 99, 101, i32::MIN, i32::MAX] {
            assert_eq!(search_i32(&v, missing), None);
        }
    }

    #[test]
    fn search_i32_edge_cases() {
        assert_eq!(search_i32(&[], 1), None);
        assert_eq!(search_i32(&[1], 1), Some(0));
        assert_eq!(search_i32(&[1], 2), None);
        let v = [i32::MIN, i32::MAX];
        assert_eq!(search_i32(&v, i32::MIN), Some(0));
        assert_eq!(search_i32(&v, i32::MAX), Some(1));
    }

    #[test]
    fn search_i32_duplicates() {
        let v = [1, 2, 2, 2, 3];
        let i = search_i32(&v, 2).unwrap();
        assert_eq!(v[i], 2);
    }

    #[test]
    fn search_after_sort() {
        let mut v = [9, 1, 8, 2, 7, 3];
        sort_i32(&mut v);
        let i = search_i32(&v, 7).unwrap();
        assert_eq!(v[i], 7);
    }

    #[test]
    fn sort_strs_basic() {
        let mut v = ["pear", "apple", "fig", "banana", "apple"];
        sort_strs(&mut v);
        assert_eq!(v, ["apple", "apple", "banana", "fig", "pear"]);
    }

    #[test]
    fn sort_strs_bytewise() {
        // Uppercase before lowercase, prefixes first, empty string first,
        // non-ASCII compared by UTF-8 bytes.
        let mut v = ["b", "", "B", "ab", "a", "é", "z", "A"];
        sort_strs(&mut v);
        assert_eq!(v, ["", "A", "B", "a", "ab", "b", "z", "é"]);
    }

    #[test]
    fn sort_strs_edge_cases_and_owned_data() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);

        let owned: Vec<String> = (0..200).rev().map(|i| format!("item{i:03}")).collect();
        let mut v: Vec<&str> = owned.iter().map(String::as_str).collect();
        let mut expected = v.clone();
        expected.sort();
        sort_strs(&mut v);
        assert_eq!(v, expected);
    }
}
