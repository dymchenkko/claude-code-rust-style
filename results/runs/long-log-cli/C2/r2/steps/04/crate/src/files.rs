//! Summarizing many log files in parallel.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// A log file that could not be read.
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

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// The combined result of summarizing several files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// Combined counts from every file that could be read.
    pub summary: Summary,
    /// Files that could not be read, in the order they were given.
    pub errors: Vec<ReadError>,
}

/// Returns the number of worker threads [`summarize_files`] uses by default:
/// the machine's available parallelism, or 1 if that is unknown.
#[must_use]
pub fn default_threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

/// Summarizes `paths` using up to `threads` worker threads and combines the
/// results.
///
/// Each worker repeatedly takes the next unprocessed file, so a few large
/// files do not hold up the rest. A file that cannot be opened or read is
/// recorded in [`FilesSummary::errors`] and the remaining files are still
/// processed; lines read from a file before a read error stay counted, just
/// as if the file had ended there.
///
/// The result does not depend on `threads` or on scheduling: counts are
/// added together and errors are reported in the order of `paths`.
///
/// # Examples
///
/// ```no_run
/// use logsum::{Filter, default_threads, summarize_files};
///
/// let paths = ["app.log", "worker.log"];
/// let result = summarize_files(&paths, &Filter::new(), default_threads());
/// for err in &result.errors {
///     eprintln!("logsum: {err}");
/// }
/// println!("{} records", result.summary.records());
/// ```
pub fn summarize_files<P>(paths: &[P], filter: &Filter, threads: NonZeroUsize) -> FilesSummary
where
    P: AsRef<Path> + Sync,
{
    let workers = threads.get().min(paths.len());
    let next = AtomicUsize::new(0);

    let partials: Vec<(Summary, Vec<(usize, ReadError)>)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| worker(paths, filter, &next)))
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(partial) => partial,
                // Re-raise a worker's panic on the calling thread.
                Err(payload) => std::panic::resume_unwind(payload),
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
    result.errors = errors.into_iter().map(|(_, err)| err).collect();
    result
}

/// Processes files from the shared queue until none are left.
fn worker<P: AsRef<Path>>(
    paths: &[P],
    filter: &Filter,
    next: &AtomicUsize,
) -> (Summary, Vec<(usize, ReadError)>) {
    let mut summary = Summary::new();
    let mut errors = Vec::new();
    loop {
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return (summary, errors);
        };
        let path = path.as_ref();
        let result = File::open(path)
            .and_then(|file| summary.add_reader_filtered(BufReader::new(file), filter));
        if let Err(source) = result {
            let path = path.to_path_buf();
            errors.push((index, ReadError { path, source }));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::Level;

    /// A temporary directory removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("logsum-files-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn file(&self, name: &str, contents: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, contents).expect("write temp file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).expect("non-zero")
    }

    /// Writes `count` files whose contents differ, returning their paths and
    /// the summary of all their text concatenated.
    fn many_files(dir: &TempDir, count: usize) -> (Vec<PathBuf>, Summary) {
        let mut all = String::new();
        let paths = (0..count)
            .map(|i| {
                let level = Level::ALL[i % Level::ALL.len()];
                let mut text = String::new();
                for line in 0..=(i % 7) {
                    let target = i % 3;
                    let _ = writeln!(text, "t{line} {level} target.{target}: m");
                }
                if i % 4 == 0 {
                    text.push_str("malformed\n\n");
                }
                all.push_str(&text);
                dir.file(&format!("{i}.log"), &text)
            })
            .collect();
        (paths, Summary::from_text(&all))
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let paths: [&Path; 0] = [];
        let result = summarize_files(&paths, &Filter::new(), threads(4));
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn result_matches_sequential_for_any_thread_count() {
        let dir = TempDir::new("threads");
        let (paths, expected) = many_files(&dir, 50);
        for n in [1, 2, 3, 8, 64] {
            let result = summarize_files(&paths, &Filter::new(), threads(n));
            assert_eq!(result.summary, expected, "threads = {n}");
            assert!(result.errors.is_empty());
        }
    }

    #[test]
    fn applies_filter() {
        let dir = TempDir::new("filter");
        let (paths, _) = many_files(&dir, 20);
        let filter = Filter::new().with_min_level(Level::Error);
        let result = summarize_files(&paths, &filter, threads(4));
        let summary = &result.summary;
        assert_eq!(summary.records(), summary.level_count(Level::Error));
        assert!(summary.records() > 0);
        assert_eq!(summary.malformed(), 5);
    }

    #[test]
    fn unreadable_files_are_reported_in_order_and_others_still_counted() {
        let dir = TempDir::new("errors");
        let good = dir.file("good.log", "t INFO a: m\nt WARN a: m\n");
        let paths = vec![
            dir.0.join("missing-1.log"),
            good.clone(),
            dir.0.clone(), // a directory cannot be read as a file
            good,
            dir.0.join("missing-2.log"),
        ];
        for n in [1, 4] {
            let result = summarize_files(&paths, &Filter::new(), threads(n));
            assert_eq!(result.summary.records(), 4, "threads = {n}");
            let failed: Vec<&Path> = result.errors.iter().map(ReadError::path).collect();
            assert_eq!(failed, [&paths[0], &paths[2], &paths[4]], "threads = {n}");
        }
    }

    #[test]
    fn read_error_message() {
        let dir = TempDir::new("message");
        let missing = dir.0.join("nope.log");
        let result = summarize_files(&[&missing], &Filter::new(), threads(1));
        let message = result.errors[0].to_string();
        assert!(
            message.starts_with(&format!("cannot read {}: ", missing.display())),
            "{message}"
        );
        assert!(std::error::Error::source(&result.errors[0]).is_some());
    }
}
