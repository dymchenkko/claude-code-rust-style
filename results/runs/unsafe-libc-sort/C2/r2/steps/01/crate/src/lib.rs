//! Sorting and searching through the platform C library.
//!
//! These functions offer safe wrappers around the C library's `qsort` and
//! `bsearch`, so sorting and searching behaves the same as in the existing C
//! codebase. Callers never need to write `unsafe` code.
//!
//! # Examples
//!
//! ```
//! let mut values = [3, 1, 2];
//! csort::sort_i32(&mut values);
//! assert_eq!(values, [1, 2, 3]);
//! assert_eq!(csort::search_i32(&values, 2), Some(1));
//!
//! let mut words = ["pear", "apple", "fig"];
//! csort::sort_strs(&mut words);
//! assert_eq!(words, ["apple", "fig", "pear"]);
//! ```

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs, clippy::undocumented_unsafe_blocks)]

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts a Rust [`Ordering`] into the C comparator convention.
const fn ordering_to_c(ordering: Ordering) -> c_int {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Generic C comparator for any `T: Ord`.
///
/// It must never unwind: unwinding out of an `extern "C"` function aborts the
/// process. `Ord` for the types used here (`i32` and `&str`) cannot panic.
///
/// # Safety
///
/// `a` and `b` must each point to a valid, initialized `T` (alignment is not
/// required; values are read with `read_unaligned`). `T` must be `Copy` so
/// reading it out by value doesn't duplicate ownership.
unsafe extern "C" fn compare<T: Ord + Copy>(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: The caller (qsort/bsearch, driven by our wrappers) passes
    // pointers to `T` values: either elements of the slice we handed over, or
    // the key we passed. `read_unaligned` avoids relying on the C library
    // keeping elements aligned if it ever copies them into scratch storage.
    // `T: Copy`, so a bitwise read is a valid copy.
    let (a, b) = unsafe { (a.cast::<T>().read_unaligned(), b.cast::<T>().read_unaligned()) };
    ordering_to_c(a.cmp(&b))
}

/// Sorts `values` with the C library's `qsort` using `T`'s `Ord`.
///
/// Restricted to `Copy` types: `qsort` moves elements by copying their bytes,
/// which is only sound for types with no drop glue or ownership.
fn qsort_slice<T: Ord + Copy>(values: &mut [T]) {
    if values.len() < 2 || size_of::<T>() == 0 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed, initialized slice of
    // `values.len()` elements of `size_of::<T>()` bytes each. `T: Copy`, so
    // the bitwise moves `qsort` performs produce valid values and no drop is
    // skipped or duplicated. `compare::<T>` matches the element type, is a
    // total order (from `Ord`), and cannot unwind.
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
/// Like `qsort`, the sort is not stable; for `i32` this is not observable.
///
/// # Examples
///
/// ```
/// let mut values = [5, -1, 3, i32::MIN, i32::MAX];
/// csort::sort_i32(&mut values);
/// assert_eq!(values, [i32::MIN, -1, 3, 5, i32::MAX]);
/// ```
pub fn sort_i32(values: &mut [i32]) {
    qsort_slice(values);
}

/// Sorts string slices in byte-wise ascending order using the C library's
/// `qsort`.
///
/// Strings are compared lexicographically by their UTF-8 bytes, so for
/// example `"B"` sorts before `"a"`, and a prefix sorts before any longer
/// string that extends it. The sort is not stable, but equal `&str` values
/// are indistinguishable by content.
///
/// # Examples
///
/// ```
/// let mut words = ["b", "a", "B", "ab", ""];
/// csort::sort_strs(&mut words);
/// assert_eq!(words, ["", "B", "a", "ab", "b"]);
/// ```
pub fn sort_strs(values: &mut [&str]) {
    qsort_slice(values);
}

/// Searches a slice sorted in ascending order for `key` using the C
/// library's `bsearch`, returning the index of a matching element.
///
/// Returns `None` if `key` is not present. If `key` occurs more than once,
/// the index of any one of the matching elements may be returned.
///
/// If `values` is not sorted in ascending order the result is unspecified
/// (it may be `None` or an arbitrary matching index), but it is never
/// undefined behavior.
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
    let base = values.as_ptr();
    // SAFETY: `key` lives on the stack for the duration of the call and
    // `base` points to `values.len()` initialized `i32`s that are only read.
    // `compare::<i32>` matches the element and key types and cannot unwind.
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
    // Compute the index from addresses rather than `offset_from`, so a
    // misbehaving C library cannot cause undefined behavior here; we verify
    // the result lies within the slice instead.
    let byte_offset = (found as usize).checked_sub(base as usize)?;
    let index = byte_offset / size_of::<i32>();
    (byte_offset % size_of::<i32>() == 0 && index < values.len()).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic PRNG so tests don't need external crates.
    fn xorshift(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    #[test]
    fn sort_i32_empty_and_single() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        let mut one = [42];
        sort_i32(&mut one);
        assert_eq!(one, [42]);
    }

    #[test]
    fn sort_i32_extremes_do_not_overflow() {
        let mut values = [i32::MAX, 0, i32::MIN, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut values);
        assert_eq!(values, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
    }

    #[test]
    fn sort_i32_matches_std_sort() {
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for len in [2, 3, 10, 100, 1000] {
            #[expect(clippy::cast_possible_truncation, reason = "truncation is intended for test data")]
            let mut values: Vec<i32> = (0..len).map(|_| xorshift(&mut state) as i32).collect();
            let mut expected = values.clone();
            expected.sort_unstable();
            sort_i32(&mut values);
            assert_eq!(values, expected);
        }
    }

    #[test]
    fn sort_i32_already_sorted_and_reversed() {
        let mut ascending: Vec<i32> = (0..500).collect();
        let expected = ascending.clone();
        sort_i32(&mut ascending);
        assert_eq!(ascending, expected);

        let mut descending: Vec<i32> = (0..500).rev().collect();
        sort_i32(&mut descending);
        assert_eq!(descending, expected);
    }

    #[test]
    fn search_i32_empty() {
        assert_eq!(search_i32(&[], 0), None);
    }

    #[test]
    fn search_i32_finds_every_element() {
        let values: Vec<i32> = (-50..50).map(|x| x * 3).collect();
        for (i, &v) in values.iter().enumerate() {
            assert_eq!(search_i32(&values, v), Some(i));
        }
    }

    #[test]
    fn search_i32_missing() {
        let values = [i32::MIN, -10, 0, 10, i32::MAX];
        for key in [-11, -9, -1, 1, 9, 11, i32::MIN + 1, i32::MAX - 1] {
            assert_eq!(search_i32(&values, key), None);
        }
        assert_eq!(search_i32(&values, i32::MIN), Some(0));
        assert_eq!(search_i32(&values, i32::MAX), Some(4));
    }

    #[test]
    fn search_i32_duplicates_returns_a_matching_index() {
        let values = [1, 2, 2, 2, 3];
        let index = search_i32(&values, 2).expect("2 is present");
        assert_eq!(values[index], 2);
    }

    #[test]
    fn search_i32_on_subslice() {
        let values = [1, 2, 3, 4, 5, 6];
        assert_eq!(search_i32(&values[2..], 5), Some(2));
        assert_eq!(search_i32(&values[2..], 1), None);
    }

    #[test]
    fn search_i32_unsorted_input_is_safe() {
        let values = [5, 1, 4, 2, 3];
        if let Some(i) = search_i32(&values, 4) {
            assert_eq!(values[i], 4);
        }
    }

    #[test]
    fn sort_strs_empty_and_single() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        let mut one = ["only"];
        sort_strs(&mut one);
        assert_eq!(one, ["only"]);
    }

    #[test]
    fn sort_strs_bytewise_order() {
        let mut values = ["banana", "Apple", "apple", "", "app", "é", "z", "apple"];
        sort_strs(&mut values);
        assert_eq!(values, ["", "Apple", "app", "apple", "apple", "banana", "z", "é"]);
    }

    #[test]
    fn sort_strs_handles_interior_nul() {
        // Strings aren't treated as C strings; NUL bytes and lengths are honoured.
        let mut values = ["a\0c", "a", "a\0b"];
        sort_strs(&mut values);
        assert_eq!(values, ["a", "a\0b", "a\0c"]);
    }

    #[test]
    fn sort_strs_matches_std_sort() {
        let mut state = 0xDEAD_BEEF_CAFE_F00D;
        let owned: Vec<String> = (0..500)
            .map(|_| {
                let len = xorshift(&mut state) % 8;
                (0..len)
                    .map(|_| char::from(b'a' + (xorshift(&mut state) % 4) as u8))
                    .collect()
            })
            .collect();
        let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
        let mut expected = values.clone();
        expected.sort_unstable();
        sort_strs(&mut values);
        assert_eq!(values, expected);
    }
}
