//! Tests for `summarize_files`.

use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use logsum::{Filter, Level, Summary, summarize_files};

fn threads(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

/// Creates `count` files of varying content and size under a directory
/// unique to `name`, and returns their paths.
fn make_files(name: &str, count: usize) -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("files-{name}"));
    fs::create_dir_all(&dir).unwrap();
    (0..count)
        .map(|i| {
            let mut text = String::new();
            // Uneven sizes, levels and targets so mistakes in combining show.
            for j in 0..(i * 7 % 23) {
                let level = Level::ALL[(i + j) % Level::ALL.len()];
                writeln!(text, "t{j} {level} svc{}::part{}: msg {i}", i % 4, j % 3).unwrap();
            }
            if i % 5 == 0 {
                text.push_str("malformed line\n\n");
            }
            let path = dir.join(format!("{i}.log"));
            fs::write(&path, text).unwrap();
            path
        })
        .collect()
}

/// Summarizes `paths` one after another on the current thread.
fn sequential(paths: &[PathBuf], filter: &Filter) -> Summary {
    let mut summary = Summary::with_filter(filter.clone());
    for path in paths {
        summary.add_text(&fs::read_to_string(path).unwrap());
    }
    summary
}

#[test]
fn parallel_result_matches_sequential_for_any_thread_count() {
    let paths = make_files("thread-count", 40);
    let expected = sequential(&paths, &Filter::new());
    assert!(expected.records() > 0 && expected.malformed() > 0);
    for n in [1, 2, 3, 8, 40, 100] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert!(errors.is_empty());
        assert_eq!(summary, expected, "{n} threads");
    }
}

#[test]
fn filter_applies_to_every_file() {
    let paths = make_files("filter", 20);
    let filter = Filter::new().min_level(Level::Warn).target_prefix("svc1");
    let (summary, errors) = summarize_files(&paths, &filter, threads(4));
    assert!(errors.is_empty());
    assert_eq!(summary, sequential(&paths, &filter));
    assert!(summary.targets().all(|(t, _)| t.starts_with("svc1")));
    assert_eq!(summary.count(Level::Info), 0);
}

#[test]
fn no_files_gives_empty_summary() {
    let (summary, errors) = summarize_files::<PathBuf>(&[], &Filter::new(), threads(4));
    assert_eq!(summary, Summary::new());
    assert!(errors.is_empty());
}

#[test]
fn repeated_path_is_counted_each_time() {
    let path = make_files("repeat", 2).pop().unwrap();
    let once = sequential(std::slice::from_ref(&path), &Filter::new());
    let (twice, _) = summarize_files(&[&path, &path], &Filter::new(), threads(2));
    assert_eq!(twice.records(), 2 * once.records());
}

#[test]
fn unreadable_files_are_skipped_and_reported_in_order() {
    let mut paths = make_files("errors", 10);
    let readable = paths.clone();
    let dir = paths[0].parent().unwrap().to_owned();
    let missing = dir.join("missing.log");
    paths.insert(7, missing.clone());
    paths.insert(3, dir.clone()); // A directory opens but cannot be read.
    paths.insert(0, dir.join("also-missing.log"));

    for n in [1, 4, 16] {
        let (summary, errors) = summarize_files(&paths, &Filter::new(), threads(n));
        assert_eq!(
            summary,
            sequential(&readable, &Filter::new()),
            "{n} threads"
        );
        let failed: Vec<_> = errors.iter().map(|e| e.path().to_owned()).collect();
        assert_eq!(
            failed,
            [dir.join("also-missing.log"), dir.clone(), missing.clone()]
        );
        assert_eq!(errors[0].io_error().kind(), ErrorKind::NotFound);
    }
}

#[test]
fn read_error_names_path_and_reason() {
    let (_, errors) = summarize_files(&["/no/such/dir/x.log"], &Filter::new(), threads(1));
    let message = errors[0].to_string();
    assert!(
        message.starts_with("cannot read /no/such/dir/x.log: "),
        "{message}"
    );
    assert!(message.len() > "cannot read /no/such/dir/x.log: ".len());
}
