//! Tests for `summarize_files`.

use std::fmt::Write;
use std::fs;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use logsum::{Filter, Level, Summary, summarize_files};

/// Creates a fresh directory for one test.
fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes files with differing contents and returns their paths and texts.
fn write_logs(dir: &std::path::Path, count: usize) -> (Vec<PathBuf>, Vec<String>) {
    let levels = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"];
    (0..count)
        .map(|i| {
            let mut text = String::new();
            for j in 0..=(i % 7) {
                let level = levels[(i + j) % levels.len()];
                writeln!(text, "t{j} {level} svc{}: message {i}", j % 3).unwrap();
            }
            if i % 4 == 0 {
                text.push_str("malformed line\n\n");
            }
            let path = dir.join(format!("{i}.log"));
            fs::write(&path, &text).unwrap();
            (path, text)
        })
        .unzip()
}

fn threads(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

#[test]
fn parallel_result_equals_sequential_for_any_thread_count() {
    let dir = test_dir("files_parallel");
    let (paths, texts) = write_logs(&dir, 50);
    let filter = Filter::new().min_level(Level::Debug).target_prefix("svc1");

    let mut expected = Summary::with_filter(filter.clone());
    expected.add_text(&texts.concat());
    assert!(expected.records() > 0);
    assert!(expected.malformed() > 0);

    for n in [1, 2, 3, 8, 64] {
        let (summary, errors) = summarize_files(&paths, &filter, threads(n));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(summary, expected, "threads = {n}");
    }
}

#[test]
fn no_paths_gives_empty_summary() {
    let paths: [PathBuf; 0] = [];
    let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(4));
    assert_eq!(summary, Summary::new());
    assert!(errors.is_empty());
}

#[test]
fn failures_are_excluded_and_reported_in_input_order() {
    let dir = test_dir("files_failures");
    let (good, texts) = write_logs(&dir, 3);
    let missing_a = dir.join("missing-a.log");
    let missing_b = dir.join("missing-b.log");
    // A directory opens fine on Unix but fails when read, i.e. partway.
    let subdir = dir.join("subdir");
    fs::create_dir(&subdir).unwrap();

    let paths = [
        missing_b.clone(),
        good[0].clone(),
        subdir.clone(),
        good[1].clone(),
        missing_a.clone(),
        good[2].clone(),
    ];
    for n in [1, 4] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert_eq!(
            summary,
            Summary::from_text(&texts.concat()),
            "threads = {n}"
        );
        let failed: Vec<_> = errors.iter().map(|err| err.path().to_owned()).collect();
        assert_eq!(
            failed,
            [missing_b.clone(), subdir.clone(), missing_a.clone()]
        );
        let message = errors[0].to_string();
        assert!(
            message.starts_with(&format!("cannot read {}: ", missing_b.display())),
            "{message}"
        );
        assert!(std::error::Error::source(&errors[0]).is_some());
    }
}

#[test]
fn duplicate_paths_are_counted_twice() {
    let dir = test_dir("files_duplicates");
    let (paths, texts) = write_logs(&dir, 1);
    let twice = [paths[0].clone(), paths[0].clone()];
    let (summary, _) = summarize_files(&twice, &Filter::new(), threads(2));
    assert_eq!(summary, Summary::from_text(&texts[0].repeat(2)));
}
