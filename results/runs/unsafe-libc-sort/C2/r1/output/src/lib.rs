//! Sorting and searching through the platform C library.
//!
//! These functions route all sorting and searching through the C library's
//! `qsort` and `bsearch` so behavior matches the existing C codebase. They
//! expose a fully safe API: callers never need to write `unsafe`.
//!
//! # Examples
//!
//! ```
//! let mut v = [3, 1, 2];
//! csort::sort_i32(&mut v);
//! assert_eq!(v, [1, 2, 3]);
//! assert_eq!(csort::search_i32(&v, 2), Some(1));
//!
//! let mut s = ["pear", "apple", "fig"];
//! csort::sort_strs(&mut s);
//! assert_eq!(s, ["apple", "fig", "pear"]);
//! ```

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// C comparator that orders two `T` values using [`Ord`].
///
/// Returns a negative, zero, or positive value as required by `qsort` and
/// `bsearch`. It never computes `a - b`, so it cannot overflow.
///
/// # Safety
///
/// `a` and `b` must be non-null, properly aligned, and point to valid,
/// initialized values of type `T` for the duration of the call.
unsafe extern "C" fn compare<T: Ord>(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees `a` points to a valid, aligned `T`.
    let a = unsafe { &*a.cast::<T>() };
    // SAFETY: The caller guarantees `b` points to a valid, aligned `T`.
    let b = unsafe { &*b.cast::<T>() };
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Sorts `values` in place with the C library's `qsort`, using `T`'s [`Ord`].
///
/// Kept private and only instantiated for types whose `Ord` cannot panic
/// (`i32` and `&str`), so no unwind ever reaches the C frame.
fn qsort_ord<T: Ord + Copy>(values: &mut [T]) {
    // A slice of length 0 or 1 is already sorted. Returning early also avoids
    // handing `qsort` the dangling pointer of an empty slice.
    if values.len() < 2 {
        return;
    }
    // SAFETY:
    // - `values` is non-empty, so its pointer is valid, non-null and aligned,
    //   and covers exactly `values.len()` elements of `size_of::<T>()` bytes.
    // - We hold `&mut`, so `qsort` has exclusive access while it permutes.
    // - `T: Copy`, so the bitwise moves `qsort` performs are valid and no
    //   value is dropped or duplicated in a way Rust can observe.
    // - `compare::<T>` is only called with pointers into this array, which
    //   point to valid `T`s, and implements a consistent total order.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<T>(),
            compare::<T>,
        );
    }
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable, which is unobservable for `i32`.
///
/// # Examples
///
/// ```
/// let mut v = [5, -1, i32::MAX, i32::MIN, 0];
/// csort::sort_i32(&mut v);
/// assert_eq!(v, [i32::MIN, -1, 0, 5, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    qsort_ord(values);
}

/// Sorts string slices in byte-wise ascending order using the C library's `qsort`.
///
/// Ordering is lexicographic over the UTF-8 bytes (the same as `str`'s [`Ord`]),
/// not locale-aware. The sort is not guaranteed to be stable.
///
/// # Examples
///
/// ```
/// let mut v = ["b", "B", "a", ""];
/// csort::sort_strs(&mut v);
/// assert_eq!(v, ["", "B", "a", "b"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    qsort_ord(values);
}

/// Finds `key` in `values` using the C library's `bsearch` and returns its index.
///
/// `values` must be sorted in ascending order (for example with [`sort_i32`]).
/// If it is not, the result is unspecified (it may be `None` or the index of
/// some element), but it is always memory-safe and any `Some(i)` returned
/// satisfies `values[i] == key`. If `key` occurs more than once, the index of
/// any one occurrence may be returned.
///
/// # Examples
///
/// ```
/// let v = [1, 3, 5, 7];
/// assert_eq!(csort::search_i32(&v, 5), Some(2));
/// assert_eq!(csort::search_i32(&v, 4), None);
/// ```
#[must_use]
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    // Avoid passing the dangling pointer of an empty slice to C.
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY:
    // - `&key` is a valid, aligned `i32` that outlives the call.
    // - `values` is non-empty, so `base` is valid, non-null and aligned, and
    //   covers exactly `values.len()` elements of `size_of::<i32>()` bytes.
    // - `compare::<i32>` only reads through the pointers and is only called
    //   with `&key` and pointers to elements of `values`.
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
    // `bsearch` returns a pointer to an element of the array. Compute the index
    // with plain address arithmetic and verify it, rather than trusting the C
    // library with an `unsafe` `offset_from`.
    let byte_offset = (found as usize).checked_sub(base as usize)?;
    let index = byte_offset / size_of::<i32>();
    debug_assert_eq!(byte_offset % size_of::<i32>(), 0);
    match values.get(index) {
        Some(&v) if v == key => Some(index),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic xorshift generator so tests need no dependencies.
    fn pseudo_random(seed: u64, n: usize) -> Vec<i32> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as i32
            })
            .collect()
    }

    #[test]
    fn sort_i32_empty_and_single() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        assert_eq!(empty, []);

        let mut one = [42];
        sort_i32(&mut one);
        assert_eq!(one, [42]);
    }

    #[test]
    fn sort_i32_extremes_do_not_overflow() {
        let mut v = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut v);
        assert_eq!(v, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
    }

    #[test]
    fn sort_i32_matches_std_sort() {
        for (seed, n) in [(1, 2), (7, 10), (99, 1000), (12345, 4097)] {
            let mut ours = pseudo_random(seed, n);
            let mut expected = ours.clone();
            expected.sort_unstable();
            sort_i32(&mut ours);
            assert_eq!(ours, expected, "seed {seed}, n {n}");
        }
    }

    #[test]
    fn sort_i32_already_sorted_and_reversed() {
        let mut asc: Vec<i32> = (0..500).collect();
        let expected = asc.clone();
        sort_i32(&mut asc);
        assert_eq!(asc, expected);

        let mut desc: Vec<i32> = (0..500).rev().collect();
        sort_i32(&mut desc);
        assert_eq!(desc, expected);
    }

    #[test]
    fn search_i32_empty() {
        assert_eq!(search_i32(&[], 0), None);
    }

    #[test]
    fn search_i32_finds_every_element() {
        let v: Vec<i32> = (-50..50).map(|x| x * 3).collect();
        for (i, &x) in v.iter().enumerate() {
            assert_eq!(search_i32(&v, x), Some(i));
        }
    }

    #[test]
    fn search_i32_missing_keys() {
        let v = [-10, 0, 10, 20];
        for key in [i32::MIN, -11, -5, 5, 15, 21, i32::MAX] {
            assert_eq!(search_i32(&v, key), None, "key {key}");
        }
    }

    #[test]
    fn search_i32_extremes() {
        let v = [i32::MIN, 0, i32::MAX];
        assert_eq!(search_i32(&v, i32::MIN), Some(0));
        assert_eq!(search_i32(&v, i32::MAX), Some(2));
    }

    #[test]
    fn search_i32_duplicates_returns_matching_index() {
        let v = [1, 2, 2, 2, 2, 3];
        let i = search_i32(&v, 2).expect("2 is present");
        assert_eq!(v[i], 2);
    }

    #[test]
    fn search_i32_unsorted_input_is_safe() {
        let v = [5, 1, 4, 2, 3];
        for key in 0..7 {
            if let Some(i) = search_i32(&v, key) {
                assert_eq!(v[i], key);
            }
        }
    }

    #[test]
    fn search_after_sort_roundtrip() {
        let mut v = pseudo_random(42, 300);
        sort_i32(&mut v);
        for &x in &v {
            let i = search_i32(&v, x).expect("present");
            assert_eq!(v[i], x);
        }
    }

    #[test]
    fn sort_strs_empty_and_single() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        assert!(empty.is_empty());

        let mut one = ["only"];
        sort_strs(&mut one);
        assert_eq!(one, ["only"]);
    }

    #[test]
    fn sort_strs_bytewise_order() {
        let mut v = ["banana", "Apple", "apple", "", "app", "Zebra", "é", "z"];
        sort_strs(&mut v);
        assert_eq!(v, ["", "Apple", "Zebra", "app", "apple", "banana", "z", "é"]);
    }

    #[test]
    fn sort_strs_handles_embedded_nul_and_prefixes() {
        let mut v = ["a\0b", "a", "a\0", "a\0a"];
        sort_strs(&mut v);
        assert_eq!(v, ["a", "a\0", "a\0a", "a\0b"]);
    }

    #[test]
    fn sort_strs_matches_std_sort() {
        let owned: Vec<String> = pseudo_random(7, 800)
            .into_iter()
            .map(|x| format!("{:x}", x % 1000))
            .collect();
        let mut ours: Vec<&str> = owned.iter().map(String::as_str).collect();
        let mut expected = ours.clone();
        expected.sort_unstable();
        sort_strs(&mut ours);
        assert_eq!(ours, expected);
    }

    #[test]
    fn sort_strs_preserves_borrowed_data() {
        let backing = String::from("delta alpha charlie bravo");
        let mut v: Vec<&str> = backing.split(' ').collect();
        sort_strs(&mut v);
        assert_eq!(v, ["alpha", "bravo", "charlie", "delta"]);
        // Every slice still points into the original buffer.
        let range = backing.as_bytes().as_ptr_range();
        for s in &v {
            assert!(range.contains(&s.as_ptr()));
        }
    }
}
