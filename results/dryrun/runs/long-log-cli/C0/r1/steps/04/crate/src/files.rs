//! Summarizing log files from disk, in parallel.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::summary::Summary;

/// Summarizes one file, reading it line by line.
///
/// Invalid UTF-8 is replaced rather than rejected, so a few bad bytes don't
/// prevent summarizing the rest of the file. If reading fails part-way, the
/// error is returned and nothing from the file is counted.
pub fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut summary = Summary::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        summary.add_line_filtered(&String::from_utf8_lossy(&buf), filter);
    }
    Ok(summary)
}

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    pub path: PathBuf,
    pub error: io::Error,
}

/// The result of summarizing several files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// Combined summary of every file that was read successfully.
    pub summary: Summary,
    /// Files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// A sensible default number of worker threads: the available parallelism,
/// or 1 if it cannot be determined.
pub fn default_threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

/// Summarizes `paths` using up to `threads` worker threads and combines the
/// results.
///
/// Workers take the next unprocessed file from a shared counter, so large and
/// small files balance out across threads. The combined summary does not
/// depend on the number of threads or on scheduling, and errors are reported
/// in the order of `paths`. A path listed twice is counted twice.
pub fn summarize_files(paths: &[PathBuf], filter: &Filter, threads: NonZeroUsize) -> FilesSummary {
    let workers = threads.get().min(paths.len());
    if workers <= 1 {
        return summarize_range(paths, filter, &AtomicUsize::new(0)).into_result();
    }

    let next = AtomicUsize::new(0);
    let partials: Vec<Partial> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| summarize_range(paths, filter, &next)))
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(partial) => partial,
                // A panic is a bug, not a bad file: propagate it.
                Err(payload) => std::panic::resume_unwind(payload),
            })
            .collect()
    });

    let mut combined = Partial::default();
    for partial in partials {
        combined.summary.merge(&partial.summary);
        combined.errors.extend(partial.errors);
    }
    combined.into_result()
}

/// What a single worker produced. Errors carry the index of their path so
/// they can be put back in command-line order.
#[derive(Default)]
struct Partial {
    summary: Summary,
    errors: Vec<(usize, FileError)>,
}

impl Partial {
    fn into_result(mut self) -> FilesSummary {
        self.errors.sort_by_key(|(index, _)| *index);
        FilesSummary {
            summary: self.summary,
            errors: self.errors.into_iter().map(|(_, e)| e).collect(),
        }
    }
}

/// Processes files from `paths`, claiming indices from `next` until none are
/// left.
fn summarize_range(paths: &[PathBuf], filter: &Filter, next: &AtomicUsize) -> Partial {
    let mut partial = Partial::default();
    loop {
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(path) = paths.get(index) else {
            return partial;
        };
        match summarize_file(path, filter) {
            Ok(summary) => partial.summary.merge(&summary),
            Err(error) => partial.errors.push((
                index,
                FileError {
                    path: path.clone(),
                    error,
                },
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::Level;
    use std::fs;

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    /// Creates `count` log files with varying contents in a fresh directory.
    fn make_files(test: &str, count: usize) -> Vec<PathBuf> {
        let dir = std::env::temp_dir()
            .join(format!("logsum-files-test-{}", std::process::id()))
            .join(test);
        fs::create_dir_all(&dir).unwrap();
        (0..count)
            .map(|i| {
                let mut text = String::new();
                for j in 0..(i % 7) * 10 {
                    let level = Level::ALL[(i + j) % 5];
                    text.push_str(&format!("ts {level} target{}: line {j}\n", j % 3));
                }
                if i % 4 == 0 {
                    text.push_str("garbage\n\n");
                }
                let path = dir.join(format!("{i}.log"));
                fs::write(&path, text).unwrap();
                path
            })
            .collect()
    }

    fn sequential(paths: &[PathBuf], filter: &Filter) -> Summary {
        let mut total = Summary::new();
        for path in paths {
            if let Ok(s) = summarize_file(path, filter) {
                total.merge(&s);
            }
        }
        total
    }

    #[test]
    fn no_files() {
        let result = summarize_files(&[], &Filter::default(), threads(8));
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn result_does_not_depend_on_thread_count() {
        let paths = make_files("thread_count", 40);
        let filter = Filter::default();
        let expected = sequential(&paths, &filter);
        assert!(expected.total_records() > 0 && expected.malformed() > 0);
        for n in [1, 2, 3, 8, 64] {
            let result = summarize_files(&paths, &filter, threads(n));
            assert_eq!(result.summary, expected, "threads = {n}");
            assert!(result.errors.is_empty());
        }
    }

    #[test]
    fn applies_filter() {
        let paths = make_files("filter", 20);
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("target1".into()),
        };
        let result = summarize_files(&paths, &filter, threads(4));
        assert_eq!(result.summary, sequential(&paths, &filter));
        assert_eq!(result.summary.level_count(Level::Info), 0);
    }

    #[test]
    fn errors_are_collected_in_argument_order() {
        let mut paths = make_files("errors", 10);
        let dir = paths[0].parent().unwrap().to_owned();
        paths.insert(7, dir.join("missing-b.log"));
        paths.insert(2, dir.join("missing-a.log"));
        paths.push(dir.clone()); // a directory cannot be read as a file

        let readable: Vec<_> = paths.iter().filter(|p| p.is_file()).cloned().collect();
        for n in [1, 4, 16] {
            let result = summarize_files(&paths, &Filter::default(), threads(n));
            let failed: Vec<_> = result.errors.iter().map(|e| e.path.clone()).collect();
            assert_eq!(
                failed,
                vec![
                    dir.join("missing-a.log"),
                    dir.join("missing-b.log"),
                    dir.clone()
                ],
                "threads = {n}"
            );
            assert_eq!(result.summary, sequential(&readable, &Filter::default()));
        }
    }

    #[test]
    fn duplicate_paths_are_counted_twice() {
        let paths = make_files("duplicates", 3);
        let once = summarize_files(&paths, &Filter::default(), threads(2)).summary;
        let doubled: Vec<_> = paths.iter().chain(&paths).cloned().collect();
        let twice = summarize_files(&doubled, &Filter::default(), threads(2)).summary;
        let mut expected = once.clone();
        expected.merge(&once);
        assert_eq!(twice, expected);
    }
}
