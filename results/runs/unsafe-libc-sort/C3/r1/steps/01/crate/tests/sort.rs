//! Integration tests for the `qsort`/`bsearch` wrappers.

use csort::{search_i32, sort_i32, sort_strs};

/// Small deterministic generator so tests need no extra dependencies.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        // Constants from Knuth's MMIX LCG.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 32
    }

    fn next_i32(&mut self) -> i32 {
        i32::from_ne_bytes(
            u32::try_from(self.next())
                .expect("next() yields 32 bits")
                .to_ne_bytes(),
        )
    }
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
    // A subtraction-based comparator would overflow on these.
    let mut values = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN, i32::MAX];
    sort_i32(&mut values);
    assert_eq!(values, [i32::MIN, i32::MIN, -1, 0, 1, i32::MAX, i32::MAX]);
}

#[test]
fn sort_i32_matches_std_sort_on_random_input() {
    let mut rng = Lcg(1);
    for len in [2, 3, 10, 100, 1000] {
        let mut values: Vec<i32> = (0..len).map(|_| rng.next_i32()).collect();
        let mut expected = values.clone();
        expected.sort_unstable();
        sort_i32(&mut values);
        assert_eq!(values, expected, "len {len}");
    }
}

#[test]
fn sort_i32_with_many_duplicates() {
    let mut rng = Lcg(7);
    let mut values: Vec<i32> = (0..500).map(|_| (rng.next() % 5) as i32 - 2).collect();
    let mut expected = values.clone();
    expected.sort_unstable();
    sort_i32(&mut values);
    assert_eq!(values, expected);
}

#[test]
fn search_i32_empty_returns_none() {
    assert_eq!(search_i32(&[], 0), None);
}

#[test]
fn search_i32_finds_every_element() {
    let values = [-10, -3, 0, 4, 9, 100, i32::MAX];
    for (i, &v) in values.iter().enumerate() {
        assert_eq!(search_i32(&values, v), Some(i));
    }
}

#[test]
fn search_i32_missing_keys_return_none() {
    let values = [-10, -3, 0, 4, 9];
    for key in [i32::MIN, -11, -4, 1, 5, 10, i32::MAX] {
        assert_eq!(search_i32(&values, key), None, "key {key}");
    }
}

#[test]
fn search_i32_with_duplicates_returns_matching_index() {
    let values = [1, 2, 2, 2, 3];
    let index = search_i32(&values, 2).expect("2 is present");
    assert_eq!(values[index], 2);
}

#[test]
fn search_i32_after_sort_round_trips() {
    let mut rng = Lcg(3);
    let mut values: Vec<i32> = (0..300).map(|_| rng.next_i32()).collect();
    sort_i32(&mut values);
    for &v in &values {
        let index = search_i32(&values, v).expect("value is present");
        assert_eq!(values[index], v);
    }
}

#[test]
fn search_i32_unsorted_input_never_returns_wrong_element() {
    let values = [5, 1, 9, 3, 7];
    for key in -1..12 {
        if let Some(index) = search_i32(&values, key) {
            assert_eq!(values[index], key);
        }
    }
}

#[test]
fn sort_strs_handles_empty_and_single() {
    let mut empty: [&str; 0] = [];
    sort_strs(&mut empty);

    let mut one = ["only"];
    sort_strs(&mut one);
    assert_eq!(one, ["only"]);
}

#[test]
fn sort_strs_is_bytewise() {
    let mut values = ["b", "", "B", "ab", "a", "é", "z", "aa", "a"];
    sort_strs(&mut values);
    // Uppercase before lowercase, prefixes first, multi-byte UTF-8 after ASCII.
    assert_eq!(values, ["", "B", "a", "a", "aa", "ab", "b", "z", "é"]);
}

#[test]
fn sort_strs_handles_embedded_nul() {
    // Rust strings are not NUL-terminated; the comparison must use lengths.
    let mut values = ["a\0c", "a", "a\0b"];
    sort_strs(&mut values);
    assert_eq!(values, ["a", "a\0b", "a\0c"]);
}

#[test]
fn sort_strs_matches_std_sort_on_random_input() {
    let mut rng = Lcg(11);
    let owned: Vec<String> = (0..400)
        .map(|_| {
            let len = (rng.next() % 6) as usize;
            (0..len)
                .map(|_| char::from(b'a' + (rng.next() % 4) as u8))
                .collect()
        })
        .collect();
    let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
    let mut expected = values.clone();
    expected.sort_unstable();
    sort_strs(&mut values);
    assert_eq!(values, expected);
}
