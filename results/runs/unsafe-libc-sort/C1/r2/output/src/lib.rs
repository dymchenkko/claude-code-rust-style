//! Sorting and searching through the platform C library.
//!
//! These functions wrap the C library's `qsort` and `bsearch` behind safe
//! interfaces so callers never need to write `unsafe` code.

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts an [`Ordering`] into the integer convention used by C comparators.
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
/// Both pointers must be non-null, properly aligned, and point to valid
/// `i32` values.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees that both pointers refer to valid,
    // aligned `i32` values.
    let (a, b) = unsafe { (*a.cast::<i32>(), *b.cast::<i32>()) };
    ordering_to_c_int(a.cmp(&b))
}

/// C comparator for `&str` elements, ordering them byte-wise.
///
/// # Safety
///
/// Both pointers must be non-null, properly aligned, and point to valid
/// `&str` values.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller guarantees that both pointers refer to valid,
    // aligned `&str` values.
    let (a, b) = unsafe { (*a.cast::<&str>(), *b.cast::<&str>()) };
    ordering_to_c_int(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in place with the C library's `qsort` using `compare`.
///
/// # Safety
///
/// `compare` must be sound to call on pointers to any two elements of
/// `values`, must implement a consistent total order, and must not unwind.
unsafe fn qsort_slice<T: Copy>(values: &mut [T], compare: ffi::Comparator) {
    // C requires valid pointers even for empty arrays, and a slice of fewer
    // than two elements is already sorted, so skip the call entirely.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed, properly aligned
    // array of `values.len()` elements of `size_of::<T>()` bytes each. `T` is
    // `Copy`, so `qsort` may freely relocate elements with byte copies. The
    // caller guarantees `compare` is valid for these elements.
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
/// The sort is not guaranteed to be stable, which is unobservable for `i32`.
///
/// # Examples
///
/// ```
/// let mut values = [3, -1, 2];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [-1, 2, 3]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    // SAFETY: `compare_i32` reads two `i32` values, defines a total order,
    // and cannot panic.
    unsafe { qsort_slice(values, compare_i32) };
}

/// Sorts `values` in byte-wise ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable; equal strings may be reordered,
/// though since equal strings have identical contents this only matters if
/// the caller compares their addresses.
///
/// # Examples
///
/// ```
/// let mut values = ["pear", "apple", "fig"];
/// csort::sort_strs(&mut values);
/// assert_eq!(values, ["apple", "fig", "pear"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    // SAFETY: `compare_str` reads two `&str` values, defines a total order,
    // and cannot panic.
    unsafe { qsort_slice(values, compare_str) };
}

/// Searches `values`, which must be sorted in ascending order, for `key` using
/// the C library's `bsearch`.
///
/// Returns the index of a matching element, or `None` if there is none. If
/// several elements equal `key`, any one of their indices may be returned. If
/// `values` is not sorted, the result is unspecified but the call is still
/// memory-safe.
///
/// # Examples
///
/// ```
/// let values = [1, 3, 5, 7];
/// assert_eq!(csort::search_i32(&values, 5), Some(2));
/// assert_eq!(csort::search_i32(&values, 4), None);
/// ```
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` is a live, aligned `i32` and `values` is a valid array of
    // `values.len()` aligned `i32` elements. `compare_i32` is valid for
    // pointers to `i32` and cannot panic.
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
    // `bsearch` returns a pointer to an element of `values`. Compute the index
    // from addresses rather than with `offset_from`, so that even a
    // misbehaving C library cannot trigger undefined behavior here.
    let offset = (found as usize).checked_sub(base as usize)?;
    let index = offset / size_of::<i32>();
    debug_assert_eq!(offset % size_of::<i32>(), 0);
    (index < values.len()).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_i32_sorts_ascending() {
        let mut values = [5, -3, 0, 9, -3, 2, i32::MAX, i32::MIN, 1];
        let mut expected = values;
        expected.sort();
        sort_i32(&mut values);
        assert_eq!(values, expected);
    }

    #[test]
    fn sort_i32_handles_extremes_without_overflow() {
        let mut values = [i32::MAX, i32::MIN, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut values);
        assert_eq!(values, [i32::MIN, i32::MIN, -1, 1, i32::MAX, i32::MAX]);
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
    fn sort_i32_matches_std_on_larger_input() {
        // Simple deterministic pseudo-random sequence (LCG).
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
    fn sort_i32_sorts_subslice_only() {
        let mut values = [9, 3, 2, 1, 0];
        sort_i32(&mut values[1..4]);
        assert_eq!(values, [9, 1, 2, 3, 0]);
    }

    #[test]
    fn search_i32_finds_every_element() {
        let values = [-10, -3, 0, 4, 8, 15, 16, 23, 42];
        for (index, &value) in values.iter().enumerate() {
            assert_eq!(search_i32(&values, value), Some(index));
        }
    }

    #[test]
    fn search_i32_returns_none_when_missing() {
        let values = [-10, -3, 0, 4, 8];
        for key in [-11, -5, 1, 5, 9, i32::MIN, i32::MAX] {
            assert_eq!(search_i32(&values, key), None);
        }
    }

    #[test]
    fn search_i32_handles_empty_and_single() {
        assert_eq!(search_i32(&[], 1), None);
        assert_eq!(search_i32(&[7], 7), Some(0));
        assert_eq!(search_i32(&[7], 8), None);
    }

    #[test]
    fn search_i32_with_duplicates_returns_matching_index() {
        let values = [1, 2, 2, 2, 3];
        let index = search_i32(&values, 2).expect("2 is present");
        assert_eq!(values[index], 2);
    }

    #[test]
    fn search_i32_handles_extremes() {
        let values = [i32::MIN, 0, i32::MAX];
        assert_eq!(search_i32(&values, i32::MIN), Some(0));
        assert_eq!(search_i32(&values, i32::MAX), Some(2));
    }

    #[test]
    fn search_i32_on_unsorted_input_is_safe() {
        let values = [5, 1, 4, 2, 3];
        for key in 0..7 {
            if let Some(index) = search_i32(&values, key) {
                assert_eq!(values[index], key);
            }
        }
    }

    #[test]
    fn search_i32_after_sort_i32() {
        let mut values = [8, 3, 5, 1];
        sort_i32(&mut values);
        assert_eq!(search_i32(&values, 5), Some(2));
    }

    #[test]
    fn sort_strs_sorts_bytewise() {
        let mut values = ["banana", "Apple", "apple", "", "b", "ab", "a"];
        sort_strs(&mut values);
        assert_eq!(values, ["", "Apple", "a", "ab", "apple", "b", "banana"]);
    }

    #[test]
    fn sort_strs_orders_non_ascii_by_bytes() {
        // 'é' is 0xC3 0xA9 in UTF-8, which sorts after every ASCII byte.
        let mut values = ["é", "z", "e", "\u{0}"];
        sort_strs(&mut values);
        assert_eq!(values, ["\u{0}", "e", "z", "é"]);
    }

    #[test]
    fn sort_strs_handles_duplicates_empty_and_single() {
        let mut values = ["x", "y", "x"];
        sort_strs(&mut values);
        assert_eq!(values, ["x", "x", "y"]);

        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        assert!(empty.is_empty());

        let mut single = ["only"];
        sort_strs(&mut single);
        assert_eq!(single, ["only"]);
    }

    #[test]
    fn sort_strs_works_with_owned_strings() {
        let owned: Vec<String> = ["delta", "alpha", "charlie", "bravo"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
        sort_strs(&mut values);
        assert_eq!(values, ["alpha", "bravo", "charlie", "delta"]);
    }
}
