//! Sorting and searching through the platform C library.
//!
//! For consistency with an existing C codebase, every function in this crate delegates the
//! actual work to the C library's `qsort` and `bsearch`. All functions are safe to call; the
//! `unsafe` FFI interaction is fully encapsulated here.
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

// The provided declarations are kept verbatim; keep rustfmt from rewriting them.
#[rustfmt::skip]
mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts a Rust [`Ordering`] into the `<0 / 0 / >0` convention expected by C comparators.
fn ordering_to_c(ordering: Ordering) -> c_int {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// C comparator for `i32` elements.
///
/// Compares with [`Ord`] rather than subtraction, so it cannot overflow and never panics
/// (a panic here would abort the process, since it cannot unwind through C).
///
/// # Safety
///
/// Both pointers must be non-null, aligned, and point to initialized `i32` values that stay
/// valid for the duration of the call.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller (qsort/bsearch, invoked only from this module) passes pointers to
    // `i32` elements of a live slice, or to the `i32` search key; see the function contract.
    let a = unsafe { *a.cast::<i32>() };
    // SAFETY: As above.
    let b = unsafe { *b.cast::<i32>() };
    ordering_to_c(a.cmp(&b))
}

/// C comparator for `&str` elements, ordering them byte-wise.
///
/// # Safety
///
/// Both pointers must be non-null, aligned, and point to initialized `&str` values that stay
/// valid for the duration of the call.
unsafe extern "C" fn compare_strs(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: qsort, invoked only from `sort_strs`, passes pointers to `&str` elements of a
    // live slice; see the function contract. `&str` is `Copy`, so reading it out is fine.
    let a = unsafe { *a.cast::<&str>() };
    // SAFETY: As above.
    let b = unsafe { *b.cast::<&str>() };
    ordering_to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in ascending order using the C library's `qsort`.
///
/// The sort is not guaranteed to be stable, which is unobservable for `i32`.
///
/// # Examples
///
/// ```
/// let mut values = [5, i32::MIN, 0, i32::MAX, -7];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [i32::MIN, -7, 0, 5, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    // Nothing to do, and this avoids handing C a dangling pointer for an empty slice.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed buffer of `values.len()` contiguous
    // `i32`s of size `size_of::<i32>()`. `compare_i32` matches that element type, defines a
    // total order, and does not unwind. `i32` is `Copy`, so qsort's bytewise moves are fine.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        );
    }
}

/// Searches a sorted slice for `key` using the C library's `bsearch`, returning its index.
///
/// `values` must be sorted in ascending order (for example by [`sort_i32`]). If `key` occurs
/// more than once, the index of any one of the matching elements may be returned. Returns
/// [`None`] if `key` is not found.
///
/// If `values` is not sorted, the result is unspecified (it may be [`None`] even though `key`
/// is present), but it is never memory-unsafe: any `Some` index returned is in bounds and
/// refers to an element equal to `key`.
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
        return None;
    }
    debug_assert!(
        values.is_sorted(),
        "search_i32 requires a slice sorted in ascending order"
    );

    // SAFETY: `key` lives on our stack for the whole call; `values` is a valid shared buffer of
    // `values.len()` contiguous `i32`s of size `size_of::<i32>()`. `compare_i32` matches that
    // element type and does not unwind. bsearch only reads through these pointers.
    let found = unsafe {
        ffi::bsearch(
            (&raw const key).cast::<c_void>(),
            values.as_ptr().cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        )
    };
    if found.is_null() {
        return None;
    }

    // Convert the returned pointer to an index using plain address arithmetic, and validate
    // it rather than trusting the C library blindly (e.g. if `values` was not sorted).
    let offset = (found as usize).checked_sub(values.as_ptr() as usize)?;
    if offset % size_of::<i32>() != 0 {
        return None;
    }
    let index = offset / size_of::<i32>();
    (values.get(index) == Some(&key)).then_some(index)
}

/// Sorts string slices in byte-wise ascending order using the C library's `qsort`.
///
/// Byte-wise order is the same as [`str`]'s [`Ord`] implementation (it is not locale-aware).
/// The sort is not guaranteed to be stable, which is unobservable since equal `&str`s are
/// indistinguishable by content.
///
/// # Examples
///
/// ```
/// let mut words = ["banana", "Apple", "apple", ""];
/// csort::sort_strs(&mut words);
/// assert_eq!(words, ["", "Apple", "apple", "banana"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    // Nothing to do, and this avoids handing C a dangling pointer for an empty slice.
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed buffer of `values.len()` contiguous
    // `&str`s of size `size_of::<&str>()`. `compare_strs` matches that element type, defines a
    // total order, and does not unwind. `&str` is `Copy` (no drop glue, no interior pointers
    // into the buffer), so qsort's bytewise moves just permute the elements.
    unsafe {
        ffi::qsort(
            values.as_mut_ptr().cast::<c_void>(),
            values.len(),
            size_of::<&str>(),
            compare_strs,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic xorshift generator, so tests need no external crates.
    fn pseudo_random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    #[test]
    #[expect(clippy::cast_possible_truncation, reason = "truncation is the intent")]
    fn sort_i32_matches_std_sort() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for len in [0, 1, 2, 3, 10, 100, 1000] {
            let mut values: Vec<i32> = (0..len).map(|_| pseudo_random(&mut seed) as i32).collect();
            let mut expected = values.clone();
            expected.sort_unstable();
            sort_i32(&mut values);
            assert_eq!(values, expected, "len {len}");
        }
    }

    #[test]
    fn sort_i32_handles_extremes_and_duplicates() {
        let mut values = [i32::MAX, 0, i32::MIN, -1, 1, i32::MIN, i32::MAX, 0];
        sort_i32(&mut values);
        assert_eq!(
            values,
            [i32::MIN, i32::MIN, -1, 0, 0, 1, i32::MAX, i32::MAX]
        );
    }

    #[test]
    fn sort_i32_empty_and_single() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        let mut single = [42];
        sort_i32(&mut single);
        assert_eq!(single, [42]);
    }

    #[test]
    fn search_i32_finds_every_element() {
        let values: Vec<i32> = (-50..50).map(|x| x * 3).collect();
        for (index, &value) in values.iter().enumerate() {
            assert_eq!(search_i32(&values, value), Some(index));
        }
    }

    #[test]
    fn search_i32_missing_keys() {
        let values = [i32::MIN, -10, 0, 10, i32::MAX];
        for key in [-11, -1, 1, 11, i32::MIN + 1, i32::MAX - 1] {
            assert_eq!(search_i32(&values, key), None, "key {key}");
        }
        assert_eq!(search_i32(&values, i32::MIN), Some(0));
        assert_eq!(search_i32(&values, i32::MAX), Some(4));
    }

    #[test]
    fn search_i32_empty_and_single() {
        assert_eq!(search_i32(&[], 0), None);
        assert_eq!(search_i32(&[7], 7), Some(0));
        assert_eq!(search_i32(&[7], 8), None);
    }

    #[test]
    fn search_i32_duplicates_returns_a_matching_index() {
        let values = [1, 2, 2, 2, 2, 3];
        let index = search_i32(&values, 2).expect("2 is present");
        assert_eq!(values[index], 2);
    }

    #[test]
    fn search_i32_on_subslice_returns_subslice_index() {
        let values = [0, 1, 2, 3, 4, 5];
        assert_eq!(search_i32(&values[2..], 4), Some(2));
        assert_eq!(search_i32(&values[2..], 1), None);
    }

    #[test]
    fn sort_then_search_round_trip() {
        let mut values = [9, -3, 27, 0, 14, -8];
        sort_i32(&mut values);
        for &value in &[9, -3, 27, 0, 14, -8] {
            let index = search_i32(&values, value).expect("value is present");
            assert_eq!(values[index], value);
        }
    }

    #[test]
    fn sort_strs_byte_wise() {
        let mut words = [
            "pear", "Zebra", "apple", "", "app", "éclair", "apple", "a b", "a",
        ];
        let mut expected = words;
        expected.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        sort_strs(&mut words);
        assert_eq!(words, expected);
        assert_eq!(
            words,
            [
                "", "Zebra", "a", "a b", "app", "apple", "apple", "pear", "éclair"
            ]
        );
    }

    #[test]
    fn sort_strs_preserves_borrowed_data() {
        let owned: Vec<String> = (0..200).rev().map(|n| format!("item-{n:03}")).collect();
        let mut words: Vec<&str> = owned.iter().map(String::as_str).collect();
        sort_strs(&mut words);
        assert!(words.is_sorted());
        let expected: Vec<String> = (0..200).map(|n| format!("item-{n:03}")).collect();
        assert_eq!(words, expected);
    }

    #[test]
    fn sort_strs_empty_and_single() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        let mut single = ["only"];
        sort_strs(&mut single);
        assert_eq!(single, ["only"]);
    }
}
