//! Summarizing many files in parallel.

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::summary::{Filter, Summary};

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    /// The path as it was given.
    pub path: PathBuf,
    /// Why the file could not be opened or read.
    pub error: io::Error,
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

/// The result of summarizing several files.
#[derive(Debug)]
pub struct FilesSummary {
    /// The combined summary of every file that was read successfully.
    ///
    /// A file that fails part-way through contributes nothing, not even the
    /// lines read before the failure.
    pub summary: Summary,
    /// The files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Summarizes `paths` in parallel, using one thread per available CPU (but
/// never more threads than files).
///
/// See [`summarize_files_with_threads`].
pub fn summarize_files<P>(paths: &[P], filter: &Filter) -> FilesSummary
where
    P: AsRef<Path> + Sync,
{
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    summarize_files_with_threads(paths, filter, threads)
}

/// Summarizes `paths` using up to `threads` threads, counting only records
/// that match `filter`.
///
/// Files are handed out to threads one at a time as threads become free, so
/// a few large files do not hold up the rest. Unreadable files do not stop
/// the others from being processed; they are reported in
/// [`FilesSummary::errors`]. A path given more than once is counted once per
/// occurrence.
pub fn summarize_files_with_threads<P>(
    paths: &[P],
    filter: &Filter,
    threads: NonZeroUsize,
) -> FilesSummary
where
    P: AsRef<Path> + Sync,
{
    let (summary, errors) = summarize_each(paths, threads, |path| {
        let mut summary = Summary::new();
        let file = File::open(path)?;
        summary.add_reader(BufReader::new(file), filter)?;
        Ok(summary)
    });
    let errors = errors
        .into_iter()
        .map(|(index, error)| FileError {
            path: paths[index].as_ref().to_path_buf(),
            error,
        })
        .collect();
    FilesSummary { summary, errors }
}

/// Runs `summarize` on every item using up to `threads` threads and merges
/// the successful results.
///
/// Returns the merged summary and the failures as `(index, error)` pairs,
/// sorted by index.
fn summarize_each<T, F>(
    items: &[T],
    threads: NonZeroUsize,
    summarize: F,
) -> (Summary, Vec<(usize, io::Error)>)
where
    T: Sync,
    F: Fn(&T) -> io::Result<Summary> + Sync,
{
    let threads = threads.get().min(items.len());
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::new();
        let mut errors = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                return (summary, errors);
            };
            match summarize(item) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(error) => errors.push((index, error)),
            }
        }
    };

    let results = thread::scope(|scope| {
        // The current thread is one of the workers. If spawning a thread
        // fails (e.g. a resource limit), the remaining workers simply take on
        // its share of the files.
        let handles: Vec<_> = (1..threads)
            .filter_map(|_| thread::Builder::new().spawn_scoped(scope, worker).ok())
            .collect();
        let mut results = vec![worker()];
        for handle in handles {
            match handle.join() {
                Ok(result) => results.push(result),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        results
    });

    let mut summary = Summary::new();
    let mut errors = Vec::new();
    for (worker_summary, worker_errors) in results {
        summary.merge(worker_summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    (summary, errors)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::record::Level;

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    fn texts(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| {
                let level = Level::ALL[i % Level::ALL.len()];
                format!("ts {level} target{}: m\nts INFO common: m\nbad {i}\n", i % 3)
            })
            .collect()
    }

    fn from_text(text: &String) -> io::Result<Summary> {
        Ok(Summary::from_text(text))
    }

    #[test]
    fn result_does_not_depend_on_thread_count() {
        let texts = texts(50);
        let expected = Summary::from_text(&texts.concat());
        for n in [1, 2, 3, 8, 64] {
            let (summary, errors) = summarize_each(&texts, threads(n), from_text);
            assert_eq!(summary, expected, "threads = {n}");
            assert!(errors.is_empty());
        }
    }

    #[test]
    fn no_items_gives_empty_summary() {
        let (summary, errors) = summarize_each::<String, _>(&[], threads(4), from_text);
        assert_eq!(summary, Summary::new());
        assert!(errors.is_empty());
    }

    #[test]
    fn failures_are_skipped_and_reported_in_order() {
        let texts = texts(20);
        let failing = [3, 7, 19];
        let (summary, errors) = summarize_each(&texts, threads(4), |text| {
            let index = texts.iter().position(|t| std::ptr::eq(t, text)).unwrap();
            if failing.contains(&index) {
                Err(io::Error::other(format!("failure {index}")))
            } else {
                Ok(Summary::from_text(text))
            }
        });

        let readable: String = texts
            .iter()
            .enumerate()
            .filter(|(i, _)| !failing.contains(i))
            .map(|(_, t)| t.as_str())
            .collect();
        assert_eq!(summary, Summary::from_text(&readable));
        let reported: Vec<_> = errors
            .iter()
            .map(|(i, e)| (*i, e.to_string()))
            .collect();
        assert_eq!(
            reported,
            [
                (3, "failure 3".to_owned()),
                (7, "failure 7".to_owned()),
                (19, "failure 19".to_owned()),
            ],
        );
    }

    #[test]
    fn items_are_processed_concurrently() {
        // Each item waits until every item has started. This only succeeds
        // (rather than timing out) if the items run at the same time.
        const ITEMS: usize = 4;
        let started = AtomicUsize::new(0);
        let timed_out = AtomicBool::new(false);
        let items = [(); ITEMS];
        summarize_each(&items, threads(ITEMS), |()| {
            started.fetch_add(1, Ordering::SeqCst);
            let deadline = Instant::now() + Duration::from_secs(10);
            while started.load(Ordering::SeqCst) < ITEMS {
                if Instant::now() > deadline {
                    timed_out.store(true, Ordering::SeqCst);
                    break;
                }
                thread::yield_now();
            }
            Ok(Summary::new())
        });
        assert!(!timed_out.load(Ordering::SeqCst));
    }

    #[test]
    fn summarize_files_reports_unreadable_files() {
        let dir = std::env::temp_dir().join(format!("logsum-files-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.log");
        std::fs::write(&good, "ts INFO app: hi\nts ERROR app: oops\nbad\n").unwrap();
        let missing = dir.join("missing.log");

        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        let result = summarize_files(&[&missing, &good, &good], &filter);

        assert_eq!(result.summary.level_count(Level::Error), 2);
        assert_eq!(result.summary.level_count(Level::Info), 0);
        assert_eq!(result.summary.malformed(), 2);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].path, missing);
        assert_eq!(result.errors[0].error.kind(), io::ErrorKind::NotFound);
        assert!(
            result.errors[0]
                .to_string()
                .starts_with(&format!("cannot read {}: ", missing.display())),
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
