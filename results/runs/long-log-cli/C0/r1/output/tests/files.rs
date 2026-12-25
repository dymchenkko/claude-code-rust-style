//! Tests for parallel summarizing of real files on disk.

use std::fs;
use std::path::PathBuf;

use logsum::{Filter, Level, Summary, summarize_files, summarize_files_with_threads};

/// Writes `count` log files with varied contents into a fresh directory and
/// returns their paths along with the concatenation of all their text.
fn write_files(name: &str, count: usize) -> (Vec<PathBuf>, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let levels = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"];
    let mut paths = Vec::new();
    let mut all = String::new();
    for i in 0..count {
        let mut text = String::new();
        // Files of very different sizes, so threads finish at different times.
        for j in 0..(i * 37 % 500) {
            let level = levels[(i + j) % levels.len()];
            text.push_str(&format!(
                "t{j} {level} svc{}.part{}: msg {j}\n",
                i % 7,
                j % 3
            ));
            if j % 50 == 0 {
                text.push_str("garbage line\n\n");
            }
        }
        let path = dir.join(format!("{i}.log"));
        fs::write(&path, &text).unwrap();
        paths.push(path);
        all.push_str(&text);
    }
    (paths, all)
}

#[test]
fn parallel_result_equals_sequential_and_whole_text() {
    let (paths, all) = write_files("parallel_equals_sequential", 150);
    let expected = Summary::from_text(&all);
    assert!(expected.records() > 10_000);

    for threads in [1, 2, 3, 8, 64, 1000] {
        let report = summarize_files_with_threads(&paths, &Filter::default(), threads);
        assert!(report.errors.is_empty());
        assert_eq!(report.summary, expected, "threads = {threads}");
    }
    assert_eq!(
        summarize_files(&paths, &Filter::default()).summary,
        expected
    );
}

#[test]
fn parallel_applies_filter() {
    let (paths, all) = write_files("parallel_filter", 40);
    let filter = Filter {
        min_level: Some(Level::Warn),
        target_prefix: Some("svc3.".into()),
    };
    let mut expected = Summary::new();
    expected.add_text_filtered(&all, &filter);
    let report = summarize_files_with_threads(&paths, &filter, 4);
    assert_eq!(report.summary, expected);
    assert_eq!(report.summary.level_count(Level::Info), 0);
}

#[test]
fn errors_are_in_input_order_and_other_files_still_count() {
    let (mut paths, _) = write_files("errors_in_order", 20);
    let good = paths.clone();
    let dir = paths[0].parent().unwrap().to_path_buf();
    paths.insert(15, dir.join("missing-c.log"));
    paths.insert(5, dir.join("missing-b.log"));
    paths.insert(0, dir.join("missing-a.log"));
    paths.push(dir.clone()); // a directory can be opened on Unix but not read

    let report = summarize_files_with_threads(&paths, &Filter::default(), 8);
    let failed: Vec<_> = report.errors.iter().map(|e| e.path.clone()).collect();
    assert_eq!(
        failed,
        vec![
            dir.join("missing-a.log"),
            dir.join("missing-b.log"),
            dir.join("missing-c.log"),
            dir.clone(),
        ]
    );
    assert_eq!(
        report.summary,
        summarize_files_with_threads(&good, &Filter::default(), 1).summary
    );
}
