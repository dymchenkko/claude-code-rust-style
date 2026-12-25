//! Summarizing many log files in parallel.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::summary::Summary;

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    /// The path as it was given.
    pub path: PathBuf,
    /// Why reading failed.
    pub error: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.error)
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// The result of summarizing several files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// The combined summary of every file that was read successfully.
    pub summary: Summary,
    /// The files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Returns a sensible default number of worker threads for this machine.
pub fn default_threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

/// Summarizes `paths` using up to `threads` worker threads and combines the
/// results.
///
/// Workers take files from a shared queue, so a few large files do not hold
/// up the rest, and at most `threads` files are open at once. A file that
/// cannot be read (including one that fails partway through) contributes
/// nothing to the summary and is reported in [`FilesSummary::errors`]
/// instead; the other files are still processed. The result does not depend
/// on the number of threads. A path given more than once is counted each
/// time.
///
/// # Panics
///
/// If a worker thread panics, the panic is propagated to the caller.
pub fn summarize_files(paths: &[PathBuf], filter: &Filter, threads: NonZeroUsize) -> FilesSummary {
    let threads = threads.get().min(paths.len());
    let next = AtomicUsize::new(0);

    let partials: Vec<(Summary, Vec<(usize, FileError)>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| scope.spawn(|| summarize_queue(paths, filter, &next)))
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect()
    });

    let mut result = FilesSummary::default();
    let mut errors = Vec::new();
    for (summary, worker_errors) in partials {
        result.summary.merge(summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    result.errors = errors.into_iter().map(|(_, error)| error).collect();
    result
}

/// Repeatedly claims the next unprocessed path and summarizes it, until none
/// are left. Errors are tagged with the path's index so they can be put back
/// in command-line order.
fn summarize_queue(
    paths: &[PathBuf],
    filter: &Filter,
    next: &AtomicUsize,
) -> (Summary, Vec<(usize, FileError)>) {
    let mut summary = Summary::new();
    let mut errors = Vec::new();
    loop {
        // Relaxed is enough: the counter only hands out distinct indices, and
        // results are passed back through `join`, which synchronizes.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return (summary, errors);
        };
        match summarize_file(path, filter) {
            Ok(file_summary) => summary.merge(file_summary),
            Err(error) => errors.push((
                index,
                FileError {
                    path: path.clone(),
                    error,
                },
            )),
        }
    }
}

/// Summarizes a single file.
///
/// # Errors
///
/// Returns any error from opening or reading the file.
pub fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader_filtered(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::level::Level;

    /// A directory under the system temp dir, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("logsum-unit-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }

        fn file(&self, name: &str, contents: &str) -> PathBuf {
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

    /// Writes `count` files; file `i` holds `i` INFO records, one WARN record
    /// with target `t<i % 3>`, and one malformed line.
    fn write_files(dir: &TempDir, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let mut text = "t INFO app: m\n".repeat(i);
                text.push_str(&format!("t WARN t{}: m\nbad\n", i % 3));
                dir.file(&format!("{i}.log"), &text)
            })
            .collect()
    }

    #[test]
    fn no_files() {
        let result = summarize_files(&[], &Filter::default(), threads(4));
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn result_is_independent_of_thread_count() {
        let dir = TempDir::new("threads");
        let paths = write_files(&dir, 40);

        let mut sequential = Summary::new();
        for path in &paths {
            sequential.merge(summarize_file(path, &Filter::default()).unwrap());
        }
        assert_eq!(sequential.count(Level::Info), (0..40).sum::<u64>());
        assert_eq!(sequential.count(Level::Warn), 40);
        assert_eq!(sequential.malformed(), 40);

        for n in [1, 2, 3, 8, 40, 100] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert!(result.errors.is_empty(), "{n} threads");
            assert_eq!(result.summary, sequential, "{n} threads");
        }
    }

    #[test]
    fn applies_filter() {
        let dir = TempDir::new("filter");
        let paths = write_files(&dir, 6);
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("t1".to_owned()),
        };
        let result = summarize_files(&paths, &filter, threads(3));
        assert_eq!(result.summary.total_records(), 2);
        assert_eq!(result.summary.target_count("t1"), 2);
        assert_eq!(result.summary.malformed(), 6);
    }

    #[test]
    fn unreadable_files_are_skipped_and_reported_in_order() {
        let dir = TempDir::new("errors");
        let good = write_files(&dir, 4);
        let missing_a = dir.0.join("missing-a.log");
        let missing_b = dir.0.join("missing-b.log");
        let subdir = dir.0.join("subdir");
        fs::create_dir(&subdir).unwrap();
        let paths = [
            missing_b.clone(),
            good[0].clone(),
            subdir.clone(),
            good[1].clone(),
            good[2].clone(),
            missing_a.clone(),
            good[3].clone(),
        ];

        let only_good = summarize_files(&good, &Filter::default(), threads(1)).summary;
        for n in [1, 2, 7] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert_eq!(result.summary, only_good, "{n} threads");
            let failed: Vec<_> = result.errors.iter().map(|e| &e.path).collect();
            assert_eq!(failed, [&missing_b, &subdir, &missing_a], "{n} threads");
        }
    }

    #[test]
    fn error_message_names_the_path() {
        let path = PathBuf::from("/nonexistent/logsum.log");
        let error = summarize_file(&path, &Filter::default()).unwrap_err();
        let message = FileError {
            path,
            error: io::Error::new(error.kind(), "gone"),
        }
        .to_string();
        assert_eq!(message, "cannot read /nonexistent/logsum.log: gone");
    }
}
