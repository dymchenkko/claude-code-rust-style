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

/// A file that could not be opened or read.
#[derive(Debug)]
pub struct FileError {
    /// The file that could not be read.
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

/// The result of summarizing several files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// The combined summary of every file that was read successfully.
    pub summary: Summary,
    /// The files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Returns the number of worker threads to use by default: the available
/// parallelism of the machine, or 1 if that cannot be determined.
#[must_use]
pub fn default_threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

/// Summarizes `paths` using up to `threads` worker threads and combines the
/// results.
///
/// Files are handed out to workers one at a time, so a few large files do
/// not hold up the rest. A file that cannot be opened, or fails partway
/// through reading, contributes nothing to the summary and is reported in
/// [`FilesSummary::errors`] instead; the other files are still processed.
/// The result does not depend on the number of threads.
#[must_use]
pub fn summarize_files(paths: &[PathBuf], filter: &Filter, threads: NonZeroUsize) -> FilesSummary {
    let workers = threads.get().min(paths.len());
    if workers <= 1 {
        return collect(vec![summarize_queue(paths, filter, &AtomicUsize::new(0))]);
    }

    let next = AtomicUsize::new(0);
    let results = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| summarize_queue(paths, filter, &next)))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            })
            .collect()
    });
    collect(results)
}

/// One worker's share of the work: a partial summary and the errors it hit,
/// each tagged with the index of the failing path.
type WorkerResult = (Summary, Vec<(usize, FileError)>);

/// Repeatedly claims the next unprocessed path from `next` and summarizes
/// it, until all paths are claimed.
fn summarize_queue(paths: &[PathBuf], filter: &Filter, next: &AtomicUsize) -> WorkerResult {
    let mut summary = Summary::new();
    let mut errors = Vec::new();
    loop {
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return (summary, errors);
        };
        match summarize_file(path, filter) {
            Ok(file_summary) => summary.merge(&file_summary),
            Err(source) => errors.push((
                index,
                FileError {
                    path: path.clone(),
                    source,
                },
            )),
        }
    }
}

/// Summarizes a single file. Nothing is returned for the file if any part of
/// it cannot be read.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

/// Combines worker results, putting errors back in command-line order.
fn collect(results: Vec<WorkerResult>) -> FilesSummary {
    let mut combined = FilesSummary::default();
    let mut errors = Vec::new();
    for (summary, worker_errors) in results {
        combined.summary.merge(&summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    combined.errors = errors.into_iter().map(|(_, err)| err).collect();
    combined
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::level::Level;

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    /// A scratch directory for one test, removed when dropped.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("logsum-files-test-{}", std::process::id()))
                .join(name);
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TestDir(dir)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Writes `count` log files where file `i` holds `i + 1` INFO records for
    /// target `t{i % 3}` and one malformed line.
    fn write_logs(dir: &Path, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let mut text = format!("ts INFO t{}: m\n", i % 3).repeat(i + 1);
                text.push_str("garbage\n");
                let path = dir.join(format!("{i}.log"));
                fs::write(&path, text).unwrap();
                path
            })
            .collect()
    }

    fn sequential(paths: &[PathBuf], filter: &Filter) -> Summary {
        let mut total = Summary::new();
        for path in paths {
            total.merge(&summarize_file(path, filter).unwrap());
        }
        total
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let result = summarize_files(&[], &Filter::default(), threads(4));
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn result_is_independent_of_thread_count() {
        let scratch = TestDir::new("thread_count");
        let dir = &scratch.0;
        let paths = write_logs(dir, 40);
        let expected = sequential(&paths, &Filter::default());
        assert_eq!(expected.count(Level::Info), (1..=40).sum::<u64>());
        assert_eq!(expected.malformed(), 40);

        for n in [1, 2, 3, 8, 64] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert_eq!(result.summary, expected, "threads = {n}");
            assert!(result.errors.is_empty());
        }
    }

    #[test]
    fn applies_filter() {
        let scratch = TestDir::new("filter");
        let dir = &scratch.0;
        let paths = write_logs(dir, 10);
        let filter = Filter {
            min_level: None,
            target_prefix: Some("t1".to_owned()),
        };
        let result = summarize_files(&paths, &filter, threads(4));
        assert_eq!(result.summary, sequential(&paths, &filter));
        assert_eq!(result.summary.target_count("t0"), 0);
        assert_eq!(result.summary.malformed(), 10);
    }

    #[test]
    fn unreadable_files_are_reported_in_order_and_skipped() {
        let scratch = TestDir::new("unreadable");
        let dir = &scratch.0;
        let good = write_logs(dir, 6);
        let mut paths = good.clone();
        paths.insert(4, dir.join("missing-b.log"));
        paths.insert(1, dir.join("missing-a.log"));
        paths.push(dir.clone()); // A directory cannot be read as a file.

        for n in [1, 3, 16] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            assert_eq!(result.summary, sequential(&good, &Filter::default()));
            let failed: Vec<_> = result.errors.iter().map(|err| err.path.clone()).collect();
            assert_eq!(
                failed,
                [
                    dir.join("missing-a.log"),
                    dir.join("missing-b.log"),
                    dir.clone()
                ],
                "threads = {n}"
            );
        }
    }

    #[test]
    fn error_message_format() {
        let err = FileError {
            path: PathBuf::from("/var/log/app.log"),
            source: io::Error::new(io::ErrorKind::NotFound, "no such file"),
        };
        assert_eq!(
            err.to_string(),
            "cannot read /var/log/app.log: no such file"
        );
    }
}
