//! Parallel summarizing of many log files.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// A file that could not be opened or read to the end.
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    source: io::Error,
}

impl ReadError {
    /// Returns the path of the file that failed.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Display for ReadError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.source)
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// Summarizes `paths` on up to `threads` threads and combines the results.
///
/// Files are handed out one at a time to worker threads, so a few very large
/// files don't hold up the rest. Each file is summarized with `filter`. A
/// file that fails to open or fails partway through contributes nothing to
/// the returned summary, and is reported in the returned errors instead.
/// Errors are listed in the order of `paths`, so output is deterministic. A
/// path given twice is counted twice.
///
/// No more threads are started than there are paths.
///
/// # Panics
///
/// Panics if the operating system fails to start a thread, or if a worker
/// thread panics (which would indicate a bug).
///
/// # Examples
///
/// ```no_run
/// use std::num::NonZeroUsize;
/// use logsum::{Filter, summarize_files};
///
/// let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
/// let (summary, errors) = summarize_files(&["a.log", "b.log"], &Filter::new(), threads);
/// for err in &errors {
///     eprintln!("{err}");
/// }
/// println!("{} records", summary.records());
/// ```
#[must_use]
pub fn summarize_files<P: AsRef<Path> + Sync>(
    paths: &[P],
    filter: &Filter,
    threads: NonZeroUsize,
) -> (Summary, Vec<ReadError>) {
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::with_filter(filter.clone());
        let mut errors = Vec::new();
        loop {
            // Relaxed suffices: the counter only hands out distinct indices,
            // it does not publish any other data.
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = paths.get(index) else {
                return (summary, errors);
            };
            match summarize_file(path.as_ref(), filter) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(err) => errors.push((index, err)),
            }
        }
    };

    let threads = threads.get().min(paths.len());
    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("summary worker thread panicked"))
            .collect()
    });

    let mut summary = Summary::with_filter(filter.clone());
    let mut errors = Vec::new();
    for (worker_summary, worker_errors) in results {
        summary.merge(worker_summary);
        errors.extend(worker_errors);
    }
    errors.sort_unstable_by_key(|&(index, _)| index);
    (summary, errors.into_iter().map(|(_, err)| err).collect())
}

/// Summarizes one file into a fresh summary, so failures leave no counts.
fn summarize_file(path: &Path, filter: &Filter) -> Result<Summary, ReadError> {
    let mut summary = Summary::with_filter(filter.clone());
    File::open(path)
        .and_then(|file| summary.add_reader(BufReader::new(file)))
        .map_err(|source| ReadError {
            path: path.to_owned(),
            source,
        })?;
    Ok(summary)
}
