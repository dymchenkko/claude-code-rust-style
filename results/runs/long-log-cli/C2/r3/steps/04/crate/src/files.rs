//! Summarizing log files from disk, in parallel.

use std::error::Error;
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

/// Summarizes one file, counting only the records accepted by `filter`.
///
/// The file is read line by line, so its size does not matter.
///
/// # Errors
///
/// Returns a [`ReadError`] if the file cannot be opened or read. Lines
/// read before the error are discarded, so a file is either counted in
/// full or not at all.
pub fn summarize_file(path: &Path, filter: &Filter) -> Result<Summary, ReadError> {
    let read_error = |source| ReadError {
        path: path.to_path_buf(),
        source,
    };
    let file = File::open(path).map_err(read_error)?;
    let mut summary = Summary::new();
    summary
        .read_filtered(BufReader::new(file), filter)
        .map_err(read_error)?;
    Ok(summary)
}

/// Summarizes several files in parallel and combines the results.
///
/// Files are distributed over a pool of threads, one per available CPU
/// (see [`thread::available_parallelism`]) but never more than there are
/// files. Each thread opens one file at a time, so the number of open
/// files stays bounded however many paths are given.
///
/// A file that cannot be read does not stop the others: its error is
/// recorded and the combined summary covers only the files that were read
/// completely. The result is the same as summarizing the files one after
/// another; the order in which threads finish does not affect it.
///
/// # Examples
///
/// ```no_run
/// use logsum::{Filter, summarize_files};
///
/// let result = summarize_files(&["a.log".into(), "b.log".into()], &Filter::new());
/// for error in result.errors() {
///     eprintln!("logsum: {error}");
/// }
/// println!("{} records", result.summary().record_count());
/// ```
#[must_use]
pub fn summarize_files(files: &[PathBuf], filter: &Filter) -> FilesSummary {
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    summarize_files_with_threads(files, filter, threads)
}

/// Like [`summarize_files`], with an explicit upper bound on the number of
/// threads.
fn summarize_files_with_threads(
    files: &[PathBuf],
    filter: &Filter,
    max_threads: NonZeroUsize,
) -> FilesSummary {
    let threads = max_threads.get().min(files.len());
    let next = AtomicUsize::new(0);
    // Each worker repeatedly claims the next unprocessed file. This balances
    // the load when file sizes differ widely, unlike a fixed split.
    let work = || {
        let mut partial = Partial::default();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = files.get(index) else {
                return partial;
            };
            match summarize_file(path, filter) {
                Ok(summary) => partial.summary.merge(&summary),
                Err(error) => partial.errors.push((index, error)),
            }
        }
    };

    let partials: Vec<Partial> = if threads <= 1 {
        vec![work()]
    } else {
        thread::scope(|scope| {
            let handles: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|payload| panic::resume_unwind(payload))
                })
                .collect()
        })
    };

    let mut summary = Summary::new();
    let mut errors = Vec::new();
    for partial in partials {
        summary.merge(&partial.summary);
        errors.extend(partial.errors);
    }
    // Report errors in the order the files were given, not completion order.
    errors.sort_by_key(|&(index, _)| index);
    FilesSummary {
        summary,
        errors: errors.into_iter().map(|(_, error)| error).collect(),
    }
}

/// The results gathered by one worker thread.
#[derive(Default)]
struct Partial {
    summary: Summary,
    /// Errors paired with the index of their file in the input.
    errors: Vec<(usize, ReadError)>,
}

/// The result of [`summarize_files`]: a combined summary of the readable
/// files and the errors for the others.
#[derive(Debug)]
pub struct FilesSummary {
    summary: Summary,
    errors: Vec<ReadError>,
}

impl FilesSummary {
    /// Returns the combined summary of every file that was read completely.
    #[must_use]
    pub const fn summary(&self) -> &Summary {
        &self.summary
    }

    /// Returns one error per file that could not be read, in the order the
    /// files were given.
    #[must_use]
    pub fn errors(&self) -> &[ReadError] {
        &self.errors
    }

    /// Splits the result into the summary and the errors.
    #[must_use]
    pub fn into_parts(self) -> (Summary, Vec<ReadError>) {
        (self.summary, self.errors)
    }
}

/// The error returned when a log file cannot be opened or read.
///
/// Its [`Display`](fmt::Display) output has the form
/// `cannot read <path>: <reason>`.
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    source: io::Error,
}

impl ReadError {
    /// Returns the path of the file that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.source)
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;

    use super::*;
    use crate::level::Level;

    /// A scratch directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("logsum-files-test-{name}-{}", std::process::id()));
            // A leftover from an earlier crashed run is fine to replace.
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn file(&self, name: &str, contents: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).expect("write temp file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).expect("non-zero thread count")
    }

    /// Writes `count` files with different contents and returns them along
    /// with the expected combined summary.
    fn many_files(dir: &TempDir, count: usize) -> (Vec<PathBuf>, Summary) {
        let mut expected = Summary::new();
        let files = (0..count)
            .map(|i| {
                let level = Level::ALL[i % Level::ALL.len()];
                let mut text = String::new();
                for line in 0..=i % 7 {
                    writeln!(text, "t{line} {level} target{}: m", i % 3)
                        .expect("writing to a String cannot fail");
                }
                if i % 4 == 0 {
                    text.push_str("malformed\n");
                }
                expected.add_text(&text);
                dir.file(&format!("{i}.log"), &text)
            })
            .collect();
        (files, expected)
    }

    #[test]
    fn parallel_result_matches_sequential_for_any_thread_count() {
        let dir = TempDir::new("threads");
        let (files, expected) = many_files(&dir, 40);
        for n in [1, 2, 3, 8, 40, 100] {
            let result = summarize_files_with_threads(&files, &Filter::new(), threads(n));
            assert!(result.errors().is_empty(), "threads: {n}");
            assert_eq!(result.summary(), &expected, "threads: {n}");
        }
        assert_eq!(summarize_files(&files, &Filter::new()).summary(), &expected);
    }

    #[test]
    fn applies_filter_to_every_file() {
        let dir = TempDir::new("filter");
        let files = [
            dir.file("a.log", "t INFO app: x\nt ERROR app: y\nbad\n"),
            dir.file("b.log", "t WARN db: x\nt DEBUG db: y\n"),
        ];
        let filter = Filter::new().min_level(Level::Warn);
        let result = summarize_files_with_threads(&files, &filter, threads(2));
        assert_eq!(result.summary().record_count(), 2);
        assert_eq!(result.summary().malformed_count(), 1);
    }

    #[test]
    fn unreadable_files_are_reported_and_skipped() {
        let dir = TempDir::new("errors");
        let good_a = dir.file("a.log", "t INFO app: x\n");
        let good_b = dir.file("b.log", "t ERROR app: y\nbad\n");
        let missing = dir.0.join("missing.log");
        let files = vec![
            missing.clone(),
            good_a,
            dir.0.clone(), // a directory cannot be read as a file
            good_b,
        ];
        for n in [1, 4] {
            let result = summarize_files_with_threads(&files, &Filter::new(), threads(n));
            let summary = result.summary();
            assert_eq!(summary.record_count(), 2, "threads: {n}");
            assert_eq!(summary.malformed_count(), 1, "threads: {n}");
            let failed: Vec<_> = result.errors().iter().map(ReadError::path).collect();
            assert_eq!(failed, [missing.as_path(), dir.0.as_path()], "threads: {n}");
        }
    }

    #[test]
    fn error_message_names_path_and_reason() {
        let dir = TempDir::new("message");
        let missing = dir.0.join("missing.log");
        let error = summarize_file(&missing, &Filter::new()).unwrap_err();
        let message = error.to_string();
        let prefix = format!("cannot read {}: ", missing.display());
        assert!(message.starts_with(&prefix), "{message}");
        assert!(message.len() > prefix.len(), "{message}");
        assert!(error.source().is_some());
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let result = summarize_files(&[], &Filter::new());
        assert!(result.summary().is_empty());
        assert!(result.errors().is_empty());
    }

    #[test]
    fn duplicate_paths_are_counted_each_time() {
        let dir = TempDir::new("duplicates");
        let path = dir.file("a.log", "t INFO app: x\n");
        let result =
            summarize_files_with_threads(&[path.clone(), path], &Filter::new(), threads(2));
        assert_eq!(result.summary().record_count(), 2);
    }
}
