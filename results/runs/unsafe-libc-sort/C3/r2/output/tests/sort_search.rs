//! Integration tests for the `qsort` / `bsearch` wrappers.

/// Small deterministic xorshift generator, so tests need no dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn next_i32(&mut self) -> i32 {
        i32::from_ne_bytes(self.next().to_ne_bytes()[..4].try_into().unwrap())
    }
}

#[test]
fn sort_i32_handles_trivial_inputs() {
    let mut empty: [i32; 0] = [];
    csort::sort_i32(&mut empty);

    let mut one = [42];
    csort::sort_i32(&mut one);
    assert_eq!(one, [42]);
}

#[test]
fn sort_i32_orders_extremes_without_overflow() {
    // A subtraction-based comparator would overflow on these.
    let mut values = [i32::MAX, i32::MIN, 0, -1, 1, i32::MIN + 1, i32::MAX - 1];
    csort::sort_i32(&mut values);
    assert_eq!(
        values,
        [i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX - 1, i32::MAX]
    );
}

#[test]
fn sort_i32_matches_std_on_random_input() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for len in [2, 3, 10, 100, 1000, 10_000] {
        // Mix in a narrow range so duplicates are common.
        let mut values: Vec<i32> = (0..len)
            .map(|i| {
                if i % 3 == 0 {
                    rng.next_i32() % 8
                } else {
                    rng.next_i32()
                }
            })
            .collect();
        let mut expected = values.clone();
        expected.sort_unstable();
        csort::sort_i32(&mut values);
        assert_eq!(values, expected, "len {len}");
    }
}

#[test]
fn search_i32_on_empty_slice_is_none() {
    assert_eq!(csort::search_i32(&[], 0), None);
}

#[test]
fn search_i32_finds_every_present_key() {
    let values: Vec<i32> = (-500..500).map(|x| x * 3).collect();
    for (index, &key) in values.iter().enumerate() {
        assert_eq!(csort::search_i32(&values, key), Some(index));
    }
}

#[test]
fn search_i32_misses_absent_keys() {
    let values = [i32::MIN, -10, 0, 10, i32::MAX];
    for key in [i32::MIN + 1, -11, -9, -1, 1, 9, 11, i32::MAX - 1] {
        assert_eq!(csort::search_i32(&values, key), None, "key {key}");
    }
    for (index, &key) in values.iter().enumerate() {
        assert_eq!(csort::search_i32(&values, key), Some(index));
    }
}

#[test]
fn search_i32_with_duplicates_returns_a_matching_index() {
    let values = [1, 2, 2, 2, 2, 3];
    let index = csort::search_i32(&values, 2).expect("2 is present");
    assert_eq!(values[index], 2);
}

#[test]
fn search_i32_after_sort_round_trips() {
    let mut rng = Rng(12345);
    let mut values: Vec<i32> = (0..2000).map(|_| rng.next_i32()).collect();
    csort::sort_i32(&mut values);
    for &key in &values {
        let index = csort::search_i32(&values, key).expect("key is present");
        assert_eq!(values[index], key);
    }
}

#[test]
fn search_i32_on_unsorted_input_stays_in_bounds() {
    // Contract violation by the caller: result is unspecified but must be safe.
    let values = [5, 1, 4, 2, 3, 9, 0];
    for key in -1..11 {
        if let Some(index) = csort::search_i32(&values, key) {
            assert_eq!(values[index], key);
        }
    }
}

#[test]
fn sort_strs_handles_trivial_inputs() {
    let mut empty: [&str; 0] = [];
    csort::sort_strs(&mut empty);

    let mut one = ["only"];
    csort::sort_strs(&mut one);
    assert_eq!(one, ["only"]);
}

#[test]
fn sort_strs_is_bytewise() {
    // Uppercase before lowercase, prefixes first, multi-byte UTF-8 last.
    let mut values = ["é", "b", "B", "ab", "a", "", "Z", "a\0", "zz"];
    csort::sort_strs(&mut values);
    assert_eq!(values, ["", "B", "Z", "a", "a\0", "ab", "b", "zz", "é"]);
}

#[test]
fn sort_strs_preserves_borrowed_data() {
    // Strings borrowed from owned storage must still point at it afterwards.
    let owned: Vec<String> = (0..500).rev().map(|i| format!("item-{i:04}")).collect();
    let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
    csort::sort_strs(&mut values);

    let mut expected = values.clone();
    expected.sort_unstable();
    assert_eq!(values, expected);
    for s in &values {
        assert!(owned.iter().any(|o| std::ptr::eq(o.as_str(), *s)));
    }
}

#[test]
fn sort_strs_matches_std_on_random_input() {
    let mut rng = Rng(0xDEAD_BEEF);
    let alphabet = ["a", "b", "A", "ä", "", "0"];
    let owned: Vec<String> = (0..3000)
        .map(|_| {
            let len = usize::try_from(rng.next() % 5).unwrap();
            (0..len)
                .map(|_| alphabet[usize::try_from(rng.next() % 6).unwrap()])
                .collect()
        })
        .collect();
    let mut values: Vec<&str> = owned.iter().map(String::as_str).collect();
    let mut expected = values.clone();
    expected.sort_unstable();
    csort::sort_strs(&mut values);
    assert_eq!(values, expected);
}
