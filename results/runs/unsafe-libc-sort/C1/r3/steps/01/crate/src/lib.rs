//! Sorting and searching through the platform C library.
//!
//! All functions in this crate are safe wrappers around the C library's
//! `qsort` and `bsearch`. Callers never need to write `unsafe` code.

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts an [`Ordering`] into the C comparator convention.
fn ordering_to_c_int(ordering: Ordering) -> c_int {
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
/// `a` and `b` must be non-null, properly aligned, and point to valid `i32`
/// values for the duration of the call.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees that both pointers refer to valid,
    // aligned `i32` values. `qsort` and `bsearch` only pass pointers to the
    // key we supply or to elements of the slice we supply.
    let (a, b) = unsafe { (&*a.cast::<i32>(), &*b.cast::<i32>()) };
    // Uses `Ord::cmp` rather than subtraction so that extreme values cannot
    // overflow.
    ordering_to_c_int(a.cmp(b))
}

/// C comparator for `&str` elements.
///
/// # Safety
///
/// `a` and `b` must be non-null, properly aligned, and point to valid `&str`
/// values for the duration of the call.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees that both pointers refer to valid,
    // aligned `&str` values, which are elements of the slice passed to
    // `qsort`.
    let (a, b) = unsafe { (*a.cast::<&str>(), *b.cast::<&str>()) };
    // `str`'s `Ord` implementation compares bytes lexicographically.
    ordering_to_c_int(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in place using the C library's `qsort`.
///
/// # Safety
///
/// `compare` must be sound to call on any pair of pointers to elements of
/// `values`, must not unwind, and must define a total order on `T`. `T`
/// must be safe to relocate by a bytewise copy (true of all Rust types, as
/// moves are bitwise; `qsort` never duplicates or drops elements).
unsafe fn qsort_slice<T>(values: &mut [T], compare: ffi::Comparator) {
    // C requires `base` to be a valid pointer even when `nmemb` is zero, and
    // a slice of length 0 or 1 is already sorted, so skip the call entirely.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed region of
    // `values.len()` elements, each `size_of::<T>()` bytes. `qsort` only
    // permutes elements within that region. The caller upholds the
    // requirements on `compare`.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<T>(),
            compare,
        );
    }
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable, which is unobservable for
/// `i32`.
///
/// # Examples
///
/// ```
/// let mut values = [3, -1, 2];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [-1, 2, 3]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    // SAFETY: `compare_i32` reads only `i32` values, never panics, and
    // implements the total order of `i32`.
    unsafe { qsort_slice(values, compare_i32) };
}

/// Sorts `values` in byte-wise ascending order using the C library's
/// `qsort`.
///
/// Strings are compared lexicographically by their UTF-8 bytes, with a
/// shorter string ordered before any longer string it is a prefix of. The
/// sort is not guaranteed to be stable; since equal strings are
/// indistinguishable by content, this only affects which equal slice ends
/// up at which position.
///
/// # Examples
///
/// ```
/// let mut values = ["pear", "apple", "Banana"];
/// csort::sort_strs(&mut values);
/// assert_eq!(values, ["Banana", "apple", "pear"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    // SAFETY: `compare_str` reads only `&str` values, never panics, and
    // implements a total order (byte-wise lexicographic).
    unsafe { qsort_slice(values, compare_str) };
}

/// Searches `values` for `key` using the C library's `bsearch`.
///
/// `values` must be sorted in ascending order (for example, by
/// [`sort_i32`]). If it is not, the result is unspecified but memory safety
/// is preserved: the function returns either `None` or the index of some
/// element equal to `key`.
///
/// Returns the index of a matching element, or `None` if `key` is not
/// present. If several elements equal `key`, any one of their indices may be
/// returned.
///
/// # Examples
///
/// ```
/// let values = [1, 3, 5, 7];
/// assert_eq!(csort::search_i32(&values, 5), Some(2));
/// assert_eq!(csort::search_i32(&values, 4), None);
/// ```
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    // C requires `base` to be a valid pointer even when `nmemb` is zero.
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` and `values` are valid for reads for the duration of the
    // call. `compare_i32` reads only `i32` values and never panics.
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
    // Computes the index from the address without dereferencing or relying
    // on `offset_from`'s in-bounds precondition, then validates it, so that a
    // misbehaving C library cannot cause undefined behavior here.
    let offset = (found as usize).wrapping_sub(base as usize);
    let index = offset / size_of::<i32>();
    let is_valid = offset.is_multiple_of(size_of::<i32>()) && index < values.len();
    debug_assert!(is_valid, "bsearch returned a pointer outside the slice");
    is_valid.then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic pseudo-random generator so tests need no
    /// dependencies.
    fn pseudo_random_i32s(len: usize, mut state: u64) -> Vec<i32> {
        (0..len)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (state >> 32) as i32
            })
            .collect()
    }

    #[test]
    fn sort_i32_empty() {
        let mut values: [i32; 0] = [];
        sort_i32(&mut values);
        assert_eq!(values, []);
    }

    #[test]
    fn sort_i32_single() {
        let mut values = [42];
        sort_i32(&mut values);
        assert_eq!(values, [42]);
    }

    #[test]
    fn sort_i32_basic() {
        let mut values = [5, 3, 9, 1, 3, 0, -4];
        sort_i32(&mut values);
        assert_eq!(values, [-4, 0, 1, 3, 3, 5, 9]);
    }

    #[test]
    fn sort_i32_extremes_do_not_overflow() {
        let mut values = [i32::MAX, 0, i32::MIN, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut values);
        assert_eq!(values, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
    }

    #[test]
    fn sort_i32_already_sorted_and_reversed() {
        let mut ascending: Vec<i32> = (0..100).collect();
        let mut descending: Vec<i32> = (0..100).rev().collect();
        sort_i32(&mut ascending);
        sort_i32(&mut descending);
        let expected: Vec<i32> = (0..100).collect();
        assert_eq!(ascending, expected);
        assert_eq!(descending, expected);
    }

    #[test]
    fn sort_i32_matches_std_sort() {
        let mut values = pseudo_random_i32s(10_000, 7);
        let mut expected = values.clone();
        expected.sort_unstable();
        sort_i32(&mut values);
        assert_eq!(values, expected);
    }

    #[test]
    fn sort_i32_subslice_leaves_rest_untouched() {
        let mut values = [9, 8, 7, 6, 5, 4];
        sort_i32(&mut values[1..4]);
        assert_eq!(values, [9, 6, 7, 8, 5, 4]);
    }

    #[test]
    fn search_i32_empty() {
        assert_eq!(search_i32(&[], 1), None);
    }

    #[test]
    fn search_i32_finds_every_element() {
        let values = [-10, -3, 0, 2, 7, 11, 100];
        for (index, &value) in values.iter().enumerate() {
            assert_eq!(search_i32(&values, value), Some(index));
        }
    }

    #[test]
    fn search_i32_missing_keys() {
        let values = [-10, -3, 0, 2, 7, 11, 100];
        for key in [i32::MIN, -11, -4, 1, 3, 50, 101, i32::MAX] {
            assert_eq!(search_i32(&values, key), None);
        }
    }

    #[test]
    fn search_i32_extremes() {
        let values = [i32::MIN, 0, i32::MAX];
        assert_eq!(search_i32(&values, i32::MIN), Some(0));
        assert_eq!(search_i32(&values, 0), Some(1));
        assert_eq!(search_i32(&values, i32::MAX), Some(2));
    }

    #[test]
    fn search_i32_duplicates_returns_matching_index() {
        let values = [1, 2, 2, 2, 3];
        let index = search_i32(&values, 2).expect("key should be found");
        assert_eq!(values[index], 2);
    }

    #[test]
    fn search_i32_after_sort() {
        let mut values = pseudo_random_i32s(1_000, 99);
        sort_i32(&mut values);
        for &value in &values {
            let index = search_i32(&values, value).expect("key should be found");
            assert_eq!(values[index], value);
        }
    }

    #[test]
    fn search_i32_unsorted_input_is_still_safe() {
        let values = [5, 1, 4, 2, 3];
        for key in 0..7 {
            if let Some(index) = search_i32(&values, key) {
                assert_eq!(values[index], key);
            }
        }
    }

    #[test]
    fn sort_strs_empty() {
        let mut values: [&str; 0] = [];
        sort_strs(&mut values);
        assert!(values.is_empty());
    }

    #[test]
    fn sort_strs_basic() {
        let mut values = ["pear", "apple", "fig", "banana"];
        sort_strs(&mut values);
        assert_eq!(values, ["apple", "banana", "fig", "pear"]);
    }

    #[test]
    fn sort_strs_is_byte_wise() {
        // Uppercase ASCII precedes lowercase, prefixes precede extensions,
        // and multi-byte UTF-8 sorts after ASCII.
        let mut values = ["b", "", "é", "ab", "a", "B", "A", "abc", "z"];
        sort_strs(&mut values);
        assert_eq!(values, ["", "A", "B", "a", "ab", "abc", "b", "z", "é"]);
    }

    #[test]
    fn sort_strs_with_duplicates_and_embedded_nul() {
        let mut values = ["b\0", "b", "a", "b", "a\0b"];
        sort_strs(&mut values);
        assert_eq!(values, ["a", "a\0b", "b", "b", "b\0"]);
    }

    #[test]
    fn sort_strs_matches_std_sort() {
        let owned: Vec<String> = pseudo_random_i32s(2_000, 3)
            .into_iter()
            .map(|n| format!("{:x}", n.unsigned_abs() % 5_000))
            .collect();
        let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
        let mut expected = values.clone();
        expected.sort_unstable();
        sort_strs(&mut values);
        assert_eq!(values, expected);
    }

    #[test]
    fn sort_strs_preserves_borrowed_slices() {
        let text = String::from("delta alpha charlie bravo");
        let mut values: Vec<&str> = text.split(' ').collect();
        sort_strs(&mut values);
        assert_eq!(values, ["alpha", "bravo", "charlie", "delta"]);
        // Each element still points into the original string.
        let range = text.as_bytes().as_ptr_range();
        for value in values {
            assert!(range.contains(&value.as_ptr()));
        }
    }
}
