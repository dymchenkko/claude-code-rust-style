//! Sorting and searching through the platform C library.
//!
//! All public functions are safe wrappers around the C library's `qsort` and
//! `bsearch`. The `unsafe` is confined to this module, and each call site
//! documents why it upholds the C functions' requirements.

mod ffi;

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::mem::size_of;

/// Converts an `Ordering` into the `<0 / 0 / >0` convention C comparators use.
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
/// Both pointers must point to valid, aligned `i32` values.
unsafe extern "C" fn compare_i32(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: `qsort`/`bsearch` only pass pointers to elements of the array we
    // gave them (or to the key), all of which are valid `i32`s.
    let (a, b) = unsafe { (*a.cast::<i32>(), *b.cast::<i32>()) };
    // `Ord::cmp` on i32 cannot panic, so no unwinding crosses the FFI boundary,
    // and it avoids the overflow a naive `a - b` would have.
    ordering_to_c(a.cmp(&b))
}

/// Comparator for `&str` elements (byte-wise ordering).
///
/// # Safety
/// Both pointers must point to valid, aligned `&str` values.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: `qsort` only passes pointers to elements of the `[&str]` array we
    // gave it. `&str` is `Copy`, so reading it out (and `qsort` moving its bytes
    // around) is sound.
    let (a, b) = unsafe { (*a.cast::<&str>(), *b.cast::<&str>()) };
    // `str`'s `Ord` is byte-wise lexicographic and cannot panic.
    ordering_to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in ascending order using the C library's `qsort`.
pub fn sort_i32(values: &mut [i32]) {
    // C requires valid pointers even when `nmemb` is 0; an empty slice's pointer
    // is dangling, so don't hand it over. A single element is already sorted.
    if values.len() < 2 {
        return;
    }
    // SAFETY: the pointer/length/element-size describe exactly the slice, which
    // we borrow mutably for the duration of the call. `compare_i32` matches the
    // element type, imposes a consistent total order, and never unwinds.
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
/// If `key` occurs more than once, the index of any one of the occurrences may
/// be returned. If `values` is not sorted, the result is unspecified (but the
/// call is still memory-safe): it may return `None` even though `key` is present.
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    // SAFETY: the base pointer/length/element-size describe exactly the slice,
    // and `key` points to a live `i32` on our stack. `compare_i32` matches the
    // element type and never unwinds. Only shared reads occur.
    let found = unsafe {
        ffi::bsearch(
            (&key as *const i32).cast::<c_void>(),
            values.as_ptr().cast::<c_void>(),
            values.len(),
            size_of::<i32>(),
            compare_i32,
        )
    };
    if found.is_null() {
        return None;
    }
    // `bsearch` returns a pointer to an element of `values`; compute its index
    // with plain address arithmetic, and verify it rather than trusting it.
    let offset = (found as usize).checked_sub(values.as_ptr() as usize)?;
    if offset % size_of::<i32>() != 0 {
        return None;
    }
    let index = offset / size_of::<i32>();
    (values.get(index) == Some(&key)).then_some(index)
}

/// Sorts string slices in byte-wise ascending order using the C library's `qsort`.
pub fn sort_strs(values: &mut [&str]) {
    if values.len() < 2 {
        return;
    }
    // SAFETY: the pointer/length/element-size describe exactly the slice, which
    // we borrow mutably for the duration of the call. `&str` is `Copy`, so
    // `qsort` relocating elements bytewise is sound. `compare_str` matches the
    // element type, imposes a consistent total order, and never unwinds.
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
    fn sort_i32_empty_and_single() {
        let mut empty: [i32; 0] = [];
        sort_i32(&mut empty);
        let mut one = [42];
        sort_i32(&mut one);
        assert_eq!(one, [42]);
    }

    #[test]
    fn sort_i32_extremes_no_overflow() {
        let mut v = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN, i32::MAX];
        sort_i32(&mut v);
        assert_eq!(v, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
    }

    #[test]
    fn sort_i32_matches_std() {
        // Simple deterministic LCG so the test needs no dependencies.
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
        let v = [-10, -3, 0, 4, 7, 100, i32::MAX];
        for (i, &x) in v.iter().enumerate() {
            assert_eq!(search_i32(&v, x), Some(i));
        }
        for missing in [i32::MIN, -11, -5, 1, 5, 99, 101] {
            assert_eq!(search_i32(&v, missing), None);
        }
    }

    #[test]
    fn search_i32_empty_and_single() {
        assert_eq!(search_i32(&[], 1), None);
        assert_eq!(search_i32(&[1], 1), Some(0));
        assert_eq!(search_i32(&[1], 2), None);
    }

    #[test]
    fn search_i32_duplicates() {
        let v = [1, 2, 2, 2, 3];
        let i = search_i32(&v, 2).unwrap();
        assert_eq!(v[i], 2);
    }

    #[test]
    fn search_i32_subslice_index_is_relative() {
        let v = [0, 1, 2, 3, 4, 5];
        assert_eq!(search_i32(&v[2..], 4), Some(2));
    }

    #[test]
    fn sort_then_search() {
        let mut v = [9, 4, 7, 1, 8];
        sort_i32(&mut v);
        assert_eq!(v, [1, 4, 7, 8, 9]);
        assert_eq!(search_i32(&v, 7), Some(2));
    }

    #[test]
    fn sort_strs_basic() {
        let mut v = ["pear", "apple", "fig", "", "banana", "apple"];
        sort_strs(&mut v);
        assert_eq!(v, ["", "apple", "apple", "banana", "fig", "pear"]);
    }

    #[test]
    fn sort_strs_bytewise() {
        // Byte-wise: uppercase < lowercase, prefixes first, multibyte UTF-8 last.
        let mut v = ["b", "é", "B", "ab", "a", "Z"];
        sort_strs(&mut v);
        assert_eq!(v, ["B", "Z", "a", "ab", "b", "é"]);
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
    fn sort_strs_owned_strings() {
        let owned: Vec<String> = (0..200).rev().map(|i| format!("item{i:03}")).collect();
        let mut v: Vec<&str> = owned.iter().map(String::as_str).collect();
        let mut expected = v.clone();
        expected.sort();
        sort_strs(&mut v);
        assert_eq!(v, expected);
    }
}
