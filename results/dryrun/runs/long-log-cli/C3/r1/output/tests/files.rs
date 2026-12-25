//! Tests for `summarize_files`.

mod common;

use std::num::NonZeroUsize;
use std::path::PathBuf;

use common::{TempDir, generated_log};
use logsum::{Filter, Level, Summary, summarize_files};

fn threads(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

/// Writes `count` generated logs and returns their paths and concatenated text.
fn write_logs(dir: &TempDir, count: usize) -> (Vec<PathBuf>, String) {
    let mut all = String::new();
    let paths = (0..count)
        .map(|i| {
            let text = generated_log(i);
            all.push_str(&text);
            dir.write(&format!("{i}.log"), text)
        })
        .collect();
    (paths, all)
}

#[test]
fn matches_sequential_summary_for_any_thread_count() {
    let dir = TempDir::new("files-threads");
    let (paths, all) = write_logs(&dir, 40);
    let mut expected = Summary::new();
    expected.add_text(&all);

    for n in [1, 2, 3, 8, 64] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert!(errors.is_empty(), "threads {n}: {errors:?}");
        assert_eq!(summary, expected, "threads {n}");
    }
}

#[test]
fn applies_filter_in_every_file() {
    let dir = TempDir::new("files-filter");
    let (paths, all) = write_logs(&dir, 20);
    let filter = Filter::new().min_level(Level::Warn).target_prefix("http.");
    let mut expected = Summary::with_filter(filter.clone());
    expected.add_text(&all);

    let (summary, errors) = summarize_files(&paths, &filter, threads(4));
    assert!(errors.is_empty());
    assert_eq!(summary, expected);
    assert!(
        summary.malformed() > 0,
        "malformed lines must survive filtering"
    );
}

#[test]
fn no_files_gives_empty_summary() {
    let paths: [PathBuf; 0] = [];
    let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(4));
    assert_eq!(summary, Summary::new());
    assert!(errors.is_empty());
}

#[test]
fn unreadable_files_are_reported_in_input_order_and_skipped() {
    let dir = TempDir::new("files-errors");
    let good = dir.write("good.log", "ts INFO db: ok\nts WARN db: slow\n");
    let missing_a = dir.path().join("missing-a.log");
    let missing_b = dir.path().join("missing-b.log");
    let paths = [missing_b.clone(), good.clone(), missing_a.clone(), good];

    let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(4));

    assert_eq!(
        summary.records(),
        4,
        "the readable file counts once per mention"
    );
    let failed: Vec<_> = errors.iter().map(|e| e.path().to_path_buf()).collect();
    assert_eq!(failed, [missing_b, missing_a]);
    for error in &errors {
        assert_eq!(error.io_error().kind(), std::io::ErrorKind::NotFound);
    }
}

#[test]
fn read_error_displays_path_and_reason() {
    let dir = TempDir::new("files-display");
    let missing = dir.path().join("nope.log");
    let (_, errors) = summarize_files(&[&missing], &Filter::new(), threads(1));
    let message = errors[0].to_string();
    let expected_prefix = format!("cannot read {}: ", missing.display());
    assert!(message.starts_with(&expected_prefix), "{message}");
    assert!(
        message.len() > expected_prefix.len(),
        "reason missing: {message}"
    );
}

#[test]
fn file_failing_after_open_contributes_nothing() {
    // On Unix a directory opens fine but fails on read; elsewhere it fails to
    // open. Either way it must be reported and must not add counts.
    let dir = TempDir::new("files-dir");
    let good = dir.write("good.log", "ts INFO db: ok\n");
    let (summary, errors) = summarize_files(&[dir.path(), &good], &Filter::new(), threads(2));
    assert_eq!(summary.records(), 1);
    assert_eq!(summary.malformed(), 0);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path(), dir.path());
}
