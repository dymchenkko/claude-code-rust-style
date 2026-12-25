//! Summarizing many log files in parallel.

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// Read buffer size per file.
///
/// Larger than `BufReader`'s 8 KiB default to cut the number of read system
/// calls on large log files; 64 KiB per worker thread is negligible memory.
const READ_BUFFER_SIZE: usize = 64 * 1024;

/// Summarizes `paths` on up to `threads` threads and merges the results.
///
/// Each file is summarized with `filter`. Worker threads take the next
/// unprocessed file as soon as they finish one, so uneven file sizes balance
/// out. The combined result is the same as summarizing the files one after
/// another, whatever the thread count.
///
/// Files that cannot be opened or read do not stop the others. They are
/// returned as [`ReadError`]s, in the order the paths were given, and
/// contribute nothing to the summary, not even lines read before the error.
///
/// # Panics
///
/// Re-raises a panic from a worker thread, which would indicate a bug.
///
/// # Examples
///
/// ```no_run
/// use std::num::NonZeroUsize;
/// use logsum::{summarize_files, Filter};
///
/// let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
/// let (summary, errors) = summarize_files(&["a.log", "b.log"], &Filter::new(), threads);
/// for err in &errors {
///     eprintln!("{err}");
/// }
/// println!("{} records", summary.records());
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
    let next = AtomicUsize::new(0);
    let workers = threads.get().min(paths.len());

    let results: Vec<WorkerResult> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| work(paths, filter, &next)))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect()
    });

    let mut summary = Summary::with_filter(filter.clone());
    let mut errors = Vec::new();
    for result in results {
        summary.merge(&result.summary);
        errors.extend(result.errors);
    }
    errors.sort_unstable_by_key(|&(index, _)| index);
    (summary, errors.into_iter().map(|(_, err)| err).collect())
}

/// What one worker thread produced.
struct WorkerResult {
    summary: Summary,
    /// Errors tagged with the index of their path, to restore input order.
    errors: Vec<(usize, ReadError)>,
}

/// Claims and summarizes files until none are left.
fn work<P: AsRef<Path>>(paths: &[P], filter: &Filter, next: &AtomicUsize) -> WorkerResult {
    let mut result = WorkerResult {
        summary: Summary::with_filter(filter.clone()),
        errors: Vec::new(),
    };
    loop {
        // `Relaxed` suffices: the counter only hands out unique indices and
        // guards no other memory; results travel back through `join`.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return result;
        };
        let path = path.as_ref();
        match summarize_file(path, filter) {
            Ok(file_summary) => result.summary.merge(&file_summary),
            Err(error) => result.errors.push((
                index,
                ReadError {
                    path: path.to_owned(),
                    error,
                },
            )),
        }
    }
}

/// Summarizes one file into a fresh summary, so a failed read leaves no partial counts.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let file = File::open(path)?;
    let mut summary = Summary::with_filter(filter.clone());
    summary.add_reader(BufReader::with_capacity(READ_BUFFER_SIZE, file))?;
    Ok(summary)
}

/// A log file that could not be opened or read.
///
/// Displays as `cannot read <path>: <reason>`.
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    error: io::Error,
}

impl ReadError {
    /// Returns the path of the file that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the kind of the underlying I/O error.
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.error.kind()
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.error)
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}
