//! Helpers shared by unit tests.

/// Asserts that `actual` is within a small relative tolerance of `expected`.
#[track_caller]
pub(crate) fn assert_approx_eq(actual: f64, expected: f64) {
    let tolerance = 1e-9 * expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}
