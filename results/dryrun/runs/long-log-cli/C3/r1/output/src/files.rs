use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::summary::Summary;

/// Summarizes many log files in parallel into one combined [`Summary`].
///
/// Up to `threads` worker threads (never more than there are files) each
/// take the next unprocessed file from `paths`, so a few large files do not
/// hold up the rest. Every file is summarized with `filter`, and the results
/// are merged; the combined counts are the same as summarizing the files one
/// after another.
///
/// A file that cannot be opened or read does not stop the others. It is left
/// out of the summary entirely, even if part of it was read before the error,
/// and reported as a [`ReadError`]. Errors are returned in the order their
/// paths appear in `paths`, regardless of which thread hit them.
///
/// Pass [`std::thread::available_parallelism`] as `threads` to use all cores.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroUsize;
/// use logsum::{Filter, summarize_files};
///
/// let dir = std::env::temp_dir().join(format!("logsum-doc-{}", std::process::id()));
/// std::fs::create_dir_all(&dir)?;
/// std::fs::write(dir.join("a.log"), "ts INFO db: ok\n")?;
/// std::fs::write(dir.join("b.log"), "ts ERROR db: down\ngarbage\n")?;
///
/// let paths = [dir.join("a.log"), dir.join("b.log"), dir.join("missing.log")];
/// let threads = NonZeroUsize::new(2).unwrap();
/// let (summary, errors) = summarize_files(&paths, &Filter::new(), threads);
///
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(errors.len(), 1);
/// assert_eq!(errors[0].path(), dir.join("missing.log"));
/// # std::fs::remove_dir_all(&dir)?;
/// # Ok::<(), std::io::Error>(())
/// ```
///
/// # Panics
///
/// Re-raises the panic of a worker thread, which would indicate a bug.
pub fn summarize_files<P>(
    paths: &[P],
    filter: &Filter,
    threads: NonZeroUsize,
) -> (Summary, Vec<ReadError>)
where
    P: AsRef<Path> + Sync,
{
    // Index of the next file to process, shared by all workers.
    let next = AtomicUsize::new(0);
    let workers = threads.get().min(paths.len());

    let results: Vec<WorkerResult> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| run_worker(paths, filter, &next)))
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

    let mut summary = Summary::with_filter(filter.clone());
    let mut errors = Vec::new();
    for result in results {
        summary.merge(result.summary);
        errors.extend(result.errors);
    }
    errors.sort_by_key(|(index, _)| *index);
    (
        summary,
        errors.into_iter().map(|(_, error)| error).collect(),
    )
}

/// What one worker thread produced.
struct WorkerResult {
    summary: Summary,
    /// Failures tagged with the index of their path, for stable ordering.
    errors: Vec<(usize, ReadError)>,
}

/// Processes files until none are left, claiming them via `next`.
fn run_worker<P: AsRef<Path>>(paths: &[P], filter: &Filter, next: &AtomicUsize) -> WorkerResult {
    let mut result = WorkerResult {
        summary: Summary::with_filter(filter.clone()),
        errors: Vec::new(),
    };
    loop {
        // Relaxed is enough: the counter only hands out unique indices and
        // guards no other memory; results are passed back through `join`.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return result;
        };
        let path = path.as_ref();
        match summarize_file(path, filter) {
            Ok(summary) => result.summary.merge(summary),
            Err(source) => result.errors.push((
                index,
                ReadError {
                    path: path.to_path_buf(),
                    source,
                },
            )),
        }
    }
}

/// Summarizes one file on its own, so a failed read leaves no partial counts.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::with_filter(filter.clone());
    summary.add_reader(BufReader::new(File::open(path)?))?;
    Ok(summary)
}

/// A log file that could not be opened or read.
///
/// Displays as `cannot read <path>: <reason>`.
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

// `source()` is deliberately not overridden: `Display` already includes the
// I/O error, and reporting it again as the source would print it twice in
// error chains.
impl std::error::Error for ReadError {}
