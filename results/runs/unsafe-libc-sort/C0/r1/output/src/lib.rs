//! Sorting and searching through the platform C library.
//!
//! All public functions are safe: the `unsafe` FFI calls are encapsulated here and
//! their preconditions are upheld internally.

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
    // SAFETY: guaranteed by the caller (qsort/bsearch pass pointers to elements of
    // an `[i32]` slice, or to the `i32` key we supply).
    let (a, b) = unsafe { (*a.cast::<i32>(), *b.cast::<i32>()) };
    // Use `cmp` rather than subtraction to avoid overflow.
    ordering_to_c(a.cmp(&b))
}

/// Comparator for `&str` elements (byte-wise ordering).
///
/// # Safety
/// Both pointers must point to valid, properly aligned `&str` values.
unsafe extern "C" fn compare_str(a: *const c_void, b: *const c_void) -> c_int {
    // SAFETY: guaranteed by the caller (qsort passes pointers to elements of a
    // `[&str]` slice). We only read through them; no references outlive this call.
    let (a, b) = unsafe { (*a.cast::<&str>(), *b.cast::<&str>()) };
    // `str`'s `Ord` is lexicographic over the UTF-8 bytes.
    ordering_to_c(a.as_bytes().cmp(b.as_bytes()))
}

/// Sorts `values` in ascending order using the C library's `qsort`.
pub fn sort_i32(values: &mut [i32]) {
    if values.len() < 2 {
        // Nothing to do; also avoids handing a possibly dangling pointer to C.
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed, properly aligned buffer of
    // `values.len()` elements of `size_of::<i32>()` bytes each. `i32` is `Copy`, so
    // qsort relocating elements bytewise is sound. `compare_i32` reads only `i32`s
    // from within that buffer, implements a consistent total order, and cannot panic.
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
/// `bsearch`, returning the index of a matching element if one exists.
///
/// If `values` contains duplicates of `key`, any one of their indices may be
/// returned. If `values` is not sorted, the result is unspecified (but safe).
pub fn search_i32(values: &[i32], key: i32) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    let base = values.as_ptr();
    // SAFETY: `key` lives on the stack for the duration of the call and `base`
    // points to `values.len()` valid, aligned `i32`s. `compare_i32` only reads `i32`s
    // through the pointers it receives and cannot panic.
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
    // bsearch returns a pointer to an element of the array; convert to an index
    // without unsafe pointer arithmetic.
    let offset = (found as usize) - (base as usize);
    let index = offset / size_of::<i32>();
    debug_assert!(offset.is_multiple_of(size_of::<i32>()) && index < values.len());
    Some(index)
}

/// Sorts `values` in byte-wise ascending order using the C library's `qsort`.
pub fn sort_strs(values: &mut [&str]) {
    if values.len() < 2 {
        return;
    }
    // SAFETY: `values` is a valid, exclusively borrowed, properly aligned buffer of
    // `values.len()` elements of `size_of::<&str>()` bytes each. `&str` is `Copy`,
    // so qsort relocating elements bytewise is sound (it only permutes existing
    // values). `compare_str` implements a consistent total order and cannot panic.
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
        let mut v = [5, -3, 9, 0, 2, 2, -100];
        sort_i32(&mut v);
        assert_eq!(v, [-100, -3, 0, 2, 2, 5, 9]);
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
        // Simple deterministic pseudo-random sequence (LCG).
        let mut x: u32 = 12345;
        let mut v: Vec<i32> = (0..1000)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                x as i32
            })
            .collect();
        let mut expected = v.clone();
        expected.sort();
        sort_i32(&mut v);
        assert_eq!(v, expected);
    }

    #[test]
    fn search_i32_found_and_missing() {
        let v = [-10, -3, 0, 4, 7, 20, i32::MAX];
        for (i, &x) in v.iter().enumerate() {
            assert_eq!(search_i32(&v, x), Some(i));
        }
        assert_eq!(search_i32(&v, 5), None);
        assert_eq!(search_i32(&v, -11), None);
        assert_eq!(search_i32(&v, i32::MIN), None);
    }

    #[test]
    fn search_i32_empty() {
        assert_eq!(search_i32(&[], 1), None);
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
    fn sort_strs_basic() {
        let mut v = ["pear", "apple", "Banana", "", "apple", "app", "zebra"];
        sort_strs(&mut v);
        assert_eq!(v, ["", "Banana", "app", "apple", "apple", "pear", "zebra"]);
    }

    #[test]
    fn sort_strs_bytewise_utf8() {
        let mut v = ["é", "z", "e", "\u{10000}", "ß"];
        let mut expected = v;
        expected.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        sort_strs(&mut v);
        assert_eq!(v, expected);
        assert_eq!(v, ["e", "z", "ß", "é", "\u{10000}"]);
    }

    #[test]
    fn sort_strs_owned_strings() {
        let owned: Vec<String> = (0..200).rev().map(|i| format!("item{i:03}")).collect();
        let mut v: Vec<&str> = owned.iter().map(String::as_str).collect();
        sort_strs(&mut v);
        let mut expected: Vec<&str> = owned.iter().map(String::as_str).collect();
        expected.sort();
        assert_eq!(v, expected);
    }

    #[test]
    fn sort_strs_empty_and_single() {
        let mut empty: [&str; 0] = [];
        sort_strs(&mut empty);
        let mut one = ["x"];
        sort_strs(&mut one);
        assert_eq!(one, ["x"]);
    }
}
