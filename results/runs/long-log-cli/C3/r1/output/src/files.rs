//! Parallel summarizing of many log files.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// A log file that could not be opened or read.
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

    /// Returns the underlying I/O error.
    #[must_use]
    pub fn io_error(&self) -> &io::Error {
        &self.source
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for ReadError {}

/// Summarizes the files at `paths` on up to `threads` threads and combines the results.
///
/// Every file is summarized with `filter`. Files are handed out to worker
/// threads one at a time, so many files of uneven size still keep all
/// threads busy; a single file is never split between threads. No more
/// threads are started than there are files.
///
/// The result is the same as summarizing all files one after another: a
/// path given twice is counted twice.
///
/// A file that cannot be opened, or that fails while being read,
/// contributes nothing to the summary, not even the lines read before the
/// failure. Instead, it is reported in the returned errors, which are in the
/// same order as `paths`.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroUsize;
/// use logsum::{Filter, summarize_files};
///
/// let threads = NonZeroUsize::new(4).unwrap();
/// let (summary, errors) = summarize_files(&["/no/such/file.log"], &Filter::new(), threads);
/// assert_eq!(summary.records(), 0);
/// assert_eq!(errors.len(), 1);
/// assert!(errors[0].to_string().starts_with("cannot read /no/such/file.log: "));
/// ```
#[must_use]
pub fn summarize_files<P>(
    paths: &[P],
    filter: &Filter,
    threads: NonZeroUsize,
) -> (Summary, Vec<ReadError>)
where
    P: AsRef<Path> + Sync,
{
    let threads = threads.get().min(paths.len());
    // Index of the next file to hand out; each worker claims files from it.
    let next = AtomicUsize::new(0);

    let results: Vec<(Summary, Vec<(usize, ReadError)>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| scope.spawn(|| summarize_claimed(paths, filter, &next)))
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });

    let mut summary = Summary::with_filter(filter.clone());
    let mut errors = Vec::new();
    for (partial, worker_errors) in results {
        summary.merge(partial);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    (summary, errors.into_iter().map(|(_, e)| e).collect())
}

/// Worker loop: claims files from `next` until none are left.
///
/// Returns the worker's combined summary and its errors, tagged with the
/// index of the failing path.
fn summarize_claimed<P: AsRef<Path>>(
    paths: &[P],
    filter: &Filter,
    next: &AtomicUsize,
) -> (Summary, Vec<(usize, ReadError)>) {
    let mut summary = Summary::with_filter(filter.clone());
    let mut errors = Vec::new();
    loop {
        // `Relaxed` suffices: the counter only needs to hand out each index
        // once; the results are synchronized by joining the threads.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return (summary, errors);
        };
        let path = path.as_ref();
        // Summarize into a fresh summary so a failing file adds nothing.
        let mut file_summary = Summary::with_filter(filter.clone());
        match File::open(path).and_then(|file| file_summary.add_reader(BufReader::new(file))) {
            Ok(()) => summary.merge(file_summary),
            Err(source) => errors.push((
                index,
                ReadError {
                    path: path.to_owned(),
                    source,
                },
            )),
        }
    }
}
