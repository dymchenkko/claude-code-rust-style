//! Integration tests for the `qsort`/`bsearch` wrappers.

use csort::{search_i32, sort_i32, sort_strs};

/// Deterministic pseudo-random sequence (xorshift) so tests need no dependencies.
fn pseudo_random(len: usize, mut state: u32) -> Vec<i32> {
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            i32::from_ne_bytes(state.to_ne_bytes())
        })
        .collect()
}

#[test]
fn sort_i32_handles_empty_and_single() {
    let mut empty: [i32; 0] = [];
    sort_i32(&mut empty);
    let mut one = [42];
    sort_i32(&mut one);
    assert_eq!(one, [42]);
}

#[test]
fn sort_i32_handles_extremes_without_overflow() {
    // A subtraction-based comparator would overflow on these values.
    let mut values = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN, i32::MAX];
    sort_i32(&mut values);
    assert_eq!(values, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
}

#[test]
fn sort_i32_matches_std_sort() {
    for len in [2, 3, 10, 100, 1000] {
        let mut values = pseudo_random(len, 0x9E37_79B9 ^ u32::try_from(len).unwrap());
        let mut expected = values.clone();
        expected.sort_unstable();
        sort_i32(&mut values);
        assert_eq!(values, expected, "len {len}");
    }
}

#[test]
fn sort_i32_sorts_subslice_only() {
    let mut values = [9, 3, 2, 1, 0];
    sort_i32(&mut values[1..4]);
    assert_eq!(values, [9, 1, 2, 3, 0]);
}

#[test]
fn search_i32_empty_returns_none() {
    assert_eq!(search_i32(&[], 0), None);
}

#[test]
fn search_i32_finds_every_element() {
    let mut values = pseudo_random(500, 12345);
    values.sort_unstable();
    values.dedup();
    for (index, &value) in values.iter().enumerate() {
        assert_eq!(search_i32(&values, value), Some(index));
    }
}

#[test]
fn search_i32_misses_absent_keys() {
    let values = [-10, -5, 0, 5, 10];
    for key in [i32::MIN, -11, -6, -1, 1, 6, 11, i32::MAX] {
        assert_eq!(search_i32(&values, key), None, "key {key}");
    }
}

#[test]
fn search_i32_with_duplicates_returns_matching_index() {
    let values = [1, 2, 2, 2, 2, 3];
    let index = search_i32(&values, 2).expect("2 is present");
    assert_eq!(values[index], 2);
}

#[test]
fn search_i32_on_unsorted_input_stays_in_bounds() {
    let values = [5, 1, 4, 2, 3];
    for key in 0..7 {
        if let Some(index) = search_i32(&values, key) {
            assert_eq!(values[index], key);
        }
    }
}

#[test]
fn sort_strs_is_bytewise() {
    let mut values = ["b", "B", "a", "", "ab", "A", "é", "z", "aa"];
    sort_strs(&mut values);
    assert_eq!(values, ["", "A", "B", "a", "aa", "ab", "b", "z", "é"]);
}

#[test]
fn sort_strs_matches_std_sort_on_owned_strings() {
    let owned: Vec<String> = pseudo_random(300, 777).iter().map(|n| format!("{n:x}")).collect();
    let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
    let mut expected = values.clone();
    expected.sort_unstable();
    sort_strs(&mut values);
    assert_eq!(values, expected);
}

#[test]
fn sort_strs_handles_empty_and_single() {
    let mut empty: [&str; 0] = [];
    sort_strs(&mut empty);
    let mut one = ["only"];
    sort_strs(&mut one);
    assert_eq!(one, ["only"]);
}
