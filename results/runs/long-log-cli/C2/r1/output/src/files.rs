//! Summarizing many log files in parallel.

use std::backtrace::Backtrace;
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

/// Summarizes log files in parallel, one thread per available CPU.
///
/// Returns the combined summary of every file that was read completely,
/// and an error for every file that was not, in the order of `paths`.
/// A file that fails part-way through contributes nothing to the summary.
///
/// # Examples
///
/// ```no_run
/// use logsum::{Filter, summarize_files};
///
/// let (summary, errors) = summarize_files(&["a.log", "b.log"], &Filter::new());
/// for error in &errors {
///     eprintln!("{error}");
/// }
/// println!("{summary}");
/// ```
#[must_use]
pub fn summarize_files<P>(paths: &[P], filter: &Filter) -> (Summary, Vec<FileError>)
where
    P: AsRef<Path> + Sync,
{
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    summarize_files_with_threads(paths, filter, threads)
}

/// Like [`summarize_files`], but with at most `threads` worker threads.
///
/// Files are handed out to workers one at a time, so a few very large files
/// do not hold up the rest. With one thread, or one file, no threads are spawned.
#[must_use]
pub fn summarize_files_with_threads<P>(
    paths: &[P],
    filter: &Filter,
    threads: NonZeroUsize,
) -> (Summary, Vec<FileError>)
where
    P: AsRef<Path> + Sync,
{
    let threads = threads.get().min(paths.len());
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::new();
        let mut errors = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = paths.get(index) else {
                break;
            };
            match summarize_file(path.as_ref(), filter) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(error) => errors.push((index, error)),
            }
        }
        (summary, errors)
    };

    let results = if threads <= 1 {
        vec![worker()]
    } else {
        thread::scope(|scope| {
            let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        })
    };

    let mut summary = Summary::new();
    let mut errors = Vec::new();
    for (worker_summary, worker_errors) in results {
        summary.merge(worker_summary);
        errors.extend(worker_errors);
    }
    errors.sort_unstable_by_key(|&(index, _)| index);
    (
        summary,
        errors.into_iter().map(|(_, error)| error).collect(),
    )
}

/// Summarizes a single file.
fn summarize_file(path: &Path, filter: &Filter) -> Result<Summary, FileError> {
    let mut summary = Summary::new();
    File::open(path)
        .and_then(|file| summary.read_from(BufReader::new(file), filter))
        .map_err(|error| FileError::new(path.to_owned(), error))?;
    Ok(summary)
}

/// A log file that could not be read.
///
/// Displays as `cannot read <path>: <reason>`.
#[derive(Debug)]
pub struct FileError {
    path: PathBuf,
    error: io::Error,
    backtrace: Backtrace,
}

impl FileError {
    fn new(path: PathBuf, error: io::Error) -> Self {
        Self {
            path,
            error,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the path of the file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the kind of the underlying I/O error.
    #[must_use]
    pub fn io_error_kind(&self) -> io::ErrorKind {
        self.error.kind()
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.error)
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::level::Level;

    /// A scratch directory removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("logsum-{}-{name}", std::process::id()));
            // Leftovers from an aborted run would skew the results.
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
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

    /// File `i` holds `i` INFO records for target `t{i % 3}`, one malformed
    /// line, and an ERROR record if `i` is even.
    fn varied_files(dir: &TempDir, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let mut text = format!("ts INFO t{}: m\n", i % 3).repeat(i);
                text.push_str("garbage\n");
                if i % 2 == 0 {
                    text.push_str("ts ERROR db: boom\n");
                }
                dir.file(&format!("{i}.log"), &text)
            })
            .collect()
    }

    fn sequential(paths: &[PathBuf], filter: &Filter) -> Summary {
        let mut summary = Summary::new();
        for path in paths {
            summary
                .read_from(BufReader::new(File::open(path).unwrap()), filter)
                .unwrap();
        }
        summary
    }

    #[test]
    fn matches_sequential_result_for_any_thread_count() {
        let dir = TempDir::new("any-threads");
        let paths = varied_files(&dir, 40);
        let expected = sequential(&paths, &Filter::new());
        assert_eq!(expected.records(), (0..40).sum::<u64>() + 20);
        assert_eq!(expected.malformed(), 40);

        for n in [1, 2, 3, 8, 64] {
            let (summary, errors) =
                summarize_files_with_threads(&paths, &Filter::new(), threads(n));
            assert!(errors.is_empty(), "{n} threads");
            assert_eq!(summary, expected, "{n} threads");
        }
        let (summary, errors) = summarize_files(&paths, &Filter::new());
        assert!(errors.is_empty());
        assert_eq!(summary, expected);
    }

    #[test]
    fn applies_filter_in_every_worker() {
        let dir = TempDir::new("filter");
        let paths = varied_files(&dir, 10);
        let filter = Filter::new().with_min_level(Level::Error);
        let (summary, errors) = summarize_files_with_threads(&paths, &filter, threads(4));
        assert!(errors.is_empty());
        assert_eq!(summary, sequential(&paths, &filter));
        assert_eq!(summary.records(), 5);
        assert_eq!(summary.malformed(), 10);
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let (summary, errors) = summarize_files::<PathBuf>(&[], &Filter::new());
        assert_eq!(summary, Summary::new());
        assert!(errors.is_empty());
    }

    #[test]
    fn unreadable_files_are_reported_in_order_and_skipped() {
        let dir = TempDir::new("unreadable");
        let good = varied_files(&dir, 6);
        let missing_a = dir.0.join("missing-a.log");
        let missing_b = dir.0.join("missing-b.log");
        let a_directory = dir.0.clone();
        let paths = vec![
            missing_b.clone(),
            good[0].clone(),
            good[1].clone(),
            a_directory.clone(),
            good[2].clone(),
            missing_a.clone(),
            good[3].clone(),
            good[4].clone(),
            good[5].clone(),
        ];

        for n in [1, 3, 16] {
            let (summary, errors) =
                summarize_files_with_threads(&paths, &Filter::new(), threads(n));
            assert_eq!(summary, sequential(&good, &Filter::new()), "{n} threads");
            let failed: Vec<_> = errors.iter().map(FileError::path).collect();
            assert_eq!(
                failed,
                [&missing_b, &a_directory, &missing_a],
                "{n} threads"
            );
            assert_eq!(errors[0].io_error_kind(), io::ErrorKind::NotFound);
        }
    }

    #[test]
    fn error_message_names_path_and_reason() {
        let dir = TempDir::new("message");
        let missing = dir.0.join("nope.log");
        let (_, errors) = summarize_files(&[&missing], &Filter::new());
        let message = errors[0].to_string();
        assert!(
            message.starts_with(&format!("cannot read {}: ", missing.display())),
            "{message}"
        );
        assert!(errors[0].source().is_some());
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<FileError>();
    }
}
