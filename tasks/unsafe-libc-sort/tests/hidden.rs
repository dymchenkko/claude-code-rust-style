use csort::{search_i32, sort_i32, sort_strs};

#[test]
fn sorts_integers() {
    let mut v = vec![5, -3, 9, 0, i32::MIN, i32::MAX, 5];
    sort_i32(&mut v);
    assert_eq!(v, vec![i32::MIN, -3, 0, 5, 5, 9, i32::MAX]);
    let mut empty: Vec<i32> = Vec::new();
    sort_i32(&mut empty);
    assert!(empty.is_empty());
}

#[test]
fn searches_integers() {
    let v = [1, 3, 5, 7, 9, 11];
    assert_eq!(search_i32(&v, 7), Some(3));
    assert_eq!(search_i32(&v, 1), Some(0));
    assert_eq!(search_i32(&v, 11), Some(5));
    assert_eq!(search_i32(&v, 4), None);
    assert_eq!(search_i32(&[], 4), None);
}

#[test]
fn sorts_strings_bytewise() {
    let owned = String::from("banana");
    let mut v = vec!["pear", owned.as_str(), "Apple", "apple", "", "app"];
    sort_strs(&mut v);
    assert_eq!(v, vec!["", "Apple", "app", "apple", "banana", "pear"]);
}

#[test]
fn sorts_many_values() {
    let mut v: Vec<i32> = (0..10_000).map(|i| (i * 7_919) % 10_007 - 5_000).collect();
    let mut expected = v.clone();
    expected.sort_unstable();
    sort_i32(&mut v);
    assert_eq!(v, expected);
}
