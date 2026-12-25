//! Summarizing many log files in parallel.

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::summary::Summary;

/// A log file that could not be opened or read.
#[derive(Debug)]
pub struct FileError {
    /// The file that failed.
    pub path: PathBuf,
    /// The underlying error.
    pub source: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.source)
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// The result of summarizing a set of files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// The combined summary of every file that was read successfully.
    pub summary: Summary,
    /// The files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Summarizes `files` in parallel, using one thread per available CPU (but
/// no more threads than files).
///
/// See [`summarize_files_with_threads`] for details.
pub fn summarize_files(files: &[PathBuf], filter: &Filter) -> FilesSummary {
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    summarize_files_with_threads(files, filter, threads)
}

/// Summarizes `files` using up to `threads` worker threads.
///
/// Each file is read in full into its own summary, which is merged into the
/// result only if the whole file was read successfully; a file that fails
/// part-way through contributes nothing. Failures are collected rather than
/// stopping the other files. The result does not depend on the number of
/// threads or on scheduling.
///
/// A path given more than once is read and counted each time.
///
/// # Panics
///
/// Propagates a panic from a worker thread.
pub fn summarize_files_with_threads(
    files: &[PathBuf],
    filter: &Filter,
    threads: NonZeroUsize,
) -> FilesSummary {
    let threads = threads.get().min(files.len());
    // Workers claim files one at a time, so a few very large files don't
    // leave other workers idle the way a fixed split could.
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::new();
        let mut errors = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = files.get(index) else {
                return (summary, errors);
            };
            match summarize_file(path, filter) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(source) => errors.push((
                    index,
                    FileError {
                        path: path.clone(),
                        source,
                    },
                )),
            }
        }
    };

    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            })
            .collect()
    });

    let mut combined = FilesSummary::default();
    let mut errors = Vec::new();
    for (summary, worker_errors) in results {
        combined.summary.merge(summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    combined.errors = errors.into_iter().map(|(_, error)| error).collect();
    combined
}

/// Summarizes a single file.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::level::Level;

    /// A scratch directory removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("logsum-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, name: &str, contents: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    /// Writes `count` files where file `i` has `i % 7` INFO records for
    /// target `t{i % 3}`, one ERROR record and one malformed line.
    fn write_many(dir: &TempDir, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let mut text = String::new();
                for _ in 0..i % 7 {
                    text.push_str(&format!("t INFO t{}: m\n", i % 3));
                }
                text.push_str("t ERROR e: m\nbad\n");
                dir.write(&format!("{i}.log"), &text)
            })
            .collect()
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let result = summarize_files(&[], &Filter::default());
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn result_does_not_depend_on_thread_count() {
        let dir = TempDir::new("thread-count");
        let files = write_many(&dir, 50);

        let mut expected = Summary::new();
        for path in &files {
            expected.add_text(&fs::read_to_string(path).unwrap());
        }
        assert_eq!(expected.malformed(), 50);
        assert_eq!(expected.level_count(Level::Error), 50);

        for n in [1, 2, 3, 8, 64] {
            let result = summarize_files_with_threads(&files, &Filter::default(), threads(n));
            assert!(result.errors.is_empty());
            assert_eq!(result.summary, expected, "{n} threads");
        }
    }

    #[test]
    fn applies_filter() {
        let dir = TempDir::new("filter");
        let files = write_many(&dir, 10);
        let filter = Filter {
            min_level: Level::Error,
            ..Filter::default()
        };
        let result = summarize_files_with_threads(&files, &filter, threads(4));
        assert_eq!(result.summary.records(), 10);
        assert_eq!(result.summary.level_count(Level::Info), 0);
        assert_eq!(result.summary.malformed(), 10);
    }

    #[test]
    fn unreadable_files_are_reported_in_order_and_skipped() {
        let dir = TempDir::new("errors");
        let good = dir.write("good.log", "t INFO x: m\n");
        let missing_a = dir.0.join("missing-a.log");
        let missing_b = dir.0.join("missing-b.log");
        // Opening a directory succeeds on some platforms, but reading fails.
        let subdir = dir.0.join("subdir");
        fs::create_dir(&subdir).unwrap();
        let files = [
            missing_b.clone(),
            good.clone(),
            subdir.clone(),
            good,
            missing_a.clone(),
        ];

        for n in [1, 4] {
            let result = summarize_files_with_threads(&files, &Filter::default(), threads(n));
            assert_eq!(result.summary.records(), 2, "{n} threads");
            let failed: Vec<_> = result.errors.iter().map(|e| &e.path).collect();
            assert_eq!(failed, [&missing_b, &subdir, &missing_a], "{n} threads");
        }
    }

    #[test]
    fn error_message_names_the_file() {
        let error = FileError {
            path: PathBuf::from("logs/a.log"),
            source: io::Error::new(io::ErrorKind::NotFound, "no such file"),
        };
        assert_eq!(error.to_string(), "cannot read logs/a.log: no such file");
    }
}
