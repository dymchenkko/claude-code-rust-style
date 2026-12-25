//! Small text helpers.
//!
//! Reference solution following the Microsoft Pragmatic Rust Guidelines (M-IMPL-ASREF).

/// Turns `text` into a lowercase, dash-separated slug.
pub fn slugify(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut slug = String::with_capacity(text.len());
    let mut pending_dash = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    slug
}

/// Number of whitespace-separated words.
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// True if `word` occurs in `text` as a whole alphanumeric word, ignoring ASCII case.
pub fn contains_word(text: impl AsRef<str>, word: impl AsRef<str>) -> bool {
    let word = word.as_ref();
    text.as_ref()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// Uppercased first character of each whitespace-separated part.
pub fn initials(name: impl AsRef<str>) -> String {
    name.as_ref()
        .split_whitespace()
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}
