//! Summarizing many files in parallel.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    pub path: PathBuf,
    pub error: io::Error,
}

/// The result of summarizing a set of files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// Combined counts of every file that was read successfully.
    pub summary: Summary,
    /// Files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Summarizes everything `reader` yields. On error, returns the error and
/// discards the partial counts.
pub fn summarize_reader<R: BufRead>(reader: R, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader(reader, filter)?;
    Ok(summary)
}

/// Summarizes one file; the path `-` means standard input.
pub fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    if path.as_os_str() == "-" {
        summarize_reader(io::stdin().lock(), filter)
    } else {
        summarize_reader(BufReader::new(File::open(path)?), filter)
    }
}

/// The number of worker threads to use by default: one per available CPU.
pub fn default_threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

/// Summarizes `paths` using up to `threads` worker threads.
///
/// Each worker repeatedly takes the next unprocessed path, so a few large
/// files do not hold up the rest. A file that fails to open or fails partway
/// through contributes nothing to the summary and is reported in
/// [`FilesSummary::errors`]; the other files are still processed.
///
/// The result does not depend on the number of threads or on scheduling. A
/// path listed twice is counted twice.
pub fn summarize_files(paths: &[PathBuf], filter: &Filter, threads: NonZeroUsize) -> FilesSummary {
    let workers = threads.get().min(paths.len());
    let next = AtomicUsize::new(0);

    let worker = || {
        let mut summary = Summary::new();
        let mut errors = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = paths.get(i) else {
                return (summary, errors);
            };
            match summarize_file(path, filter) {
                Ok(file_summary) => summary.merge(&file_summary),
                Err(error) => errors.push((i, error)),
            }
        }
    };

    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(worker)).collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });

    let mut out = FilesSummary::default();
    let mut errors = Vec::new();
    for (summary, worker_errors) in results {
        out.summary.merge(&summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(i, _)| i);
    out.errors = errors
        .into_iter()
        .map(|(i, error)| FileError {
            path: paths[i].clone(),
            error,
        })
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Level;

    /// A fresh, empty directory for one test.
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("logsum-files-{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    /// Writes `count` files whose contents differ, returning their paths and
    /// their concatenated text.
    fn write_files(dir: &Path, count: usize) -> (Vec<PathBuf>, String) {
        let mut all = String::new();
        let paths = (0..count)
            .map(|i| {
                let level = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"][i % 5];
                let mut text = String::new();
                for j in 0..=(i % 7) {
                    text.push_str(&format!("ts {level} svc{}: line {j}\n", i % 3));
                }
                if i % 4 == 0 {
                    text.push_str("malformed\n\n");
                }
                let path = dir.join(format!("{i}.log"));
                std::fs::write(&path, &text).unwrap();
                all.push_str(&text);
                path
            })
            .collect();
        (paths, all)
    }

    #[test]
    fn same_result_for_any_thread_count() {
        let dir = test_dir("thread-counts");
        let (paths, all) = write_files(&dir, 50);
        let expected = Summary::from_text(&all);
        for n in [1, 2, 3, 8, 64, 1000] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert_eq!(result.summary, expected, "threads = {n}");
            assert!(result.errors.is_empty());
        }
    }

    #[test]
    fn applies_the_filter() {
        let dir = test_dir("filter");
        let (paths, all) = write_files(&dir, 20);
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("svc1".to_owned()),
        };
        let mut expected = Summary::new();
        expected.add_text_filtered(&all, &filter);
        let result = summarize_files(&paths, &filter, threads(4));
        assert_eq!(result.summary, expected);
    }

    #[test]
    fn no_files() {
        let result = summarize_files(&[], &Filter::default(), threads(4));
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn unreadable_files_are_reported_in_order_and_the_rest_are_counted() {
        let dir = test_dir("errors");
        let (mut paths, _) = write_files(&dir, 6);
        let good = paths.clone();
        let missing_a = dir.join("missing-a.log");
        let missing_b = dir.join("missing-b.log");
        // A directory opens fine on some platforms but fails when read.
        let subdir = dir.join("subdir");
        std::fs::create_dir(&subdir).unwrap();
        paths.insert(1, missing_a.clone());
        paths.insert(4, subdir.clone());
        paths.push(missing_b.clone());

        let expected = summarize_files(&good, &Filter::default(), threads(1)).summary;
        for n in [1, 4, 16] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert_eq!(result.summary, expected, "threads = {n}");
            let failed: Vec<_> = result.errors.iter().map(|e| e.path.clone()).collect();
            assert_eq!(
                failed,
                [missing_a.clone(), subdir.clone(), missing_b.clone()]
            );
            assert_eq!(result.errors[0].error.kind(), io::ErrorKind::NotFound);
        }
    }

    #[test]
    fn a_read_error_partway_through_discards_that_files_counts() {
        /// Yields some valid lines, then fails.
        struct FailsPartway(&'static [u8]);
        impl io::Read for FailsPartway {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.0.is_empty() {
                    return Err(io::Error::other("disk on fire"));
                }
                let n = self.0.len().min(buf.len());
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let reader = BufReader::new(FailsPartway(b"ts INFO a: x\nts INFO a: y\n"));
        let err = summarize_reader(reader, &Filter::default()).unwrap_err();
        assert_eq!(err.to_string(), "disk on fire");
    }

    #[test]
    fn duplicate_paths_are_counted_each_time() {
        let dir = test_dir("duplicates");
        let path = dir.join("a.log");
        std::fs::write(&path, "ts INFO a: x\n").unwrap();
        let result = summarize_files(&[path.clone(), path], &Filter::default(), threads(2));
        assert_eq!(result.summary.count(Level::Info), 2);
    }
}
