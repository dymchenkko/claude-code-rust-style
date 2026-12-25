//! Tests for `summarize_files`.

use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use logsum::{Filter, Level, Summary, summarize_files};

/// Creates (or empties) a directory unique to `test`.
fn test_dir(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("files")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes `count` files of varying size and content, returning their paths.
fn write_files(dir: &Path, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|i| {
            let mut text = String::new();
            // Vary length (0..=40 records) and mix levels, targets and junk.
            for j in 0..(i * 7) % 41 {
                let level = Level::ALL[(i + j) % Level::ALL.len()];
                writeln!(text, "t{j} {level} svc{}.part: msg {j}", (i + j) % 3).unwrap();
                if j % 9 == 0 {
                    text.push_str("junk\n\n");
                }
            }
            let path = dir.join(format!("{i}.log"));
            fs::write(&path, text).unwrap();
            path
        })
        .collect()
}

/// The reference result: every file read in order on the current thread.
fn sequential(paths: &[PathBuf], filter: &Filter) -> Summary {
    let mut summary = Summary::with_filter(filter.clone());
    for path in paths {
        summary.add_text(&fs::read_to_string(path).unwrap());
    }
    summary
}

fn threads(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

#[test]
fn result_matches_sequential_for_any_thread_count() {
    let paths = write_files(&test_dir("any_thread_count"), 60);
    let expected = sequential(&paths, &Filter::new());
    assert!(expected.records() > 0 && expected.malformed() > 0);
    // Includes more threads than files.
    for n in [1, 2, 3, 8, 100] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(summary, expected, "with {n} threads");
    }
}

#[test]
fn applies_filter_to_every_file() {
    let paths = write_files(&test_dir("filter"), 20);
    let filter = Filter::new()
        .with_min_level(Level::Warn)
        .with_target_prefix("svc1");
    let (summary, errors) = summarize_files(&paths, &filter, threads(4));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(summary, sequential(&paths, &filter));
    assert_eq!(summary.count(Level::Info), 0);
    assert!(
        summary
            .targets()
            .all(|(target, _)| target.starts_with("svc1"))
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
    let dir = test_dir("unreadable");
    let good = write_files(&dir, 10);
    let missing_a = dir.join("missing-a.log");
    let missing_b = dir.join("missing-b.log");
    let subdir = dir.join("a-directory");
    fs::create_dir(&subdir).unwrap();

    let mut paths = good.clone();
    paths.insert(7, missing_b.clone());
    paths.insert(2, subdir.clone());
    paths.insert(0, missing_a.clone());

    for n in [1, 4, 16] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert_eq!(
            summary,
            sequential(&good, &Filter::new()),
            "with {n} threads"
        );
        let failed: Vec<_> = errors.iter().map(|err| err.path().to_owned()).collect();
        assert_eq!(
            failed,
            [missing_a.clone(), subdir.clone(), missing_b.clone()]
        );
        assert_eq!(errors[0].kind(), ErrorKind::NotFound);
    }
}

#[test]
fn read_error_message_names_path_and_reason() {
    let missing = test_dir("message").join("nope.log");
    let (_, errors) = summarize_files(&[&missing], &Filter::new(), threads(1));
    let message = errors[0].to_string();
    let prefix = format!("cannot read {}: ", missing.display());
    assert!(message.starts_with(&prefix), "{message}");
    assert!(message.len() > prefix.len(), "reason missing: {message}");
}

#[test]
fn duplicate_paths_are_counted_each_time() {
    let paths = write_files(&test_dir("duplicates"), 3);
    let once = sequential(&paths, &Filter::new());
    let twice: Vec<_> = paths.iter().chain(&paths).collect();
    let (summary, _) = summarize_files(&twice, &Filter::new(), threads(4));
    assert_eq!(summary.records(), 2 * once.records());
}
