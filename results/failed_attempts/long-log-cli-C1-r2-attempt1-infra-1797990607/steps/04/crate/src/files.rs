//! Summarizing many log files in parallel.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::{Filter, Summary};

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    /// The path as given.
    pub path: PathBuf,
    /// Why the file could not be opened or read.
    pub error: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.error)
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// The result of summarizing a set of files.
#[derive(Debug, Default)]
pub struct FilesSummary {
    /// Combined summary of every file that was read successfully.
    pub summary: Summary,
    /// Files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Returns the number of worker threads to use for `file_count` files: one
/// per available CPU, but never more than there are files, and at least one.
pub fn default_threads(file_count: usize) -> usize {
    let cpus = thread::available_parallelism().map_or(1, |n| n.get());
    cpus.min(file_count).max(1)
}

/// Summarizes `paths` using up to `threads` worker threads (zero is treated
/// as one) and combines the results.
///
/// A file that cannot be opened, or fails partway through reading, is
/// reported in [`FilesSummary::errors`] and contributes nothing to the
/// summary; the remaining files are still processed. A path given more than
/// once is counted once per occurrence.
pub fn summarize_files<P>(paths: &[P], filter: &Filter, threads: usize) -> FilesSummary
where
    P: AsRef<Path> + Sync,
{
    let threads = threads.clamp(1, paths.len().max(1));
    // Workers claim files one at a time from this shared index, so large and
    // small files balance across threads.
    let next = AtomicUsize::new(0);

    let results: Vec<(Summary, Vec<(usize, FileError)>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut summary = Summary::new();
                    let mut errors = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(index) else {
                            break;
                        };
                        let path = path.as_ref();
                        match summarize_file(path, filter) {
                            Ok(file_summary) => summary.merge(&file_summary),
                            Err(error) => errors.push((
                                index,
                                FileError {
                                    path: path.to_owned(),
                                    error,
                                },
                            )),
                        }
                    }
                    (summary, errors)
                })
            })
            .collect();
        workers
            .into_iter()
            // A panicking worker is a bug, so propagate the panic.
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|p| std::panic::resume_unwind(p))
            })
            .collect()
    });

    let mut combined = FilesSummary::default();
    let mut indexed_errors = Vec::new();
    for (summary, errors) in results {
        combined.summary.merge(&summary);
        indexed_errors.extend(errors);
    }
    indexed_errors.sort_by_key(|&(index, _)| index);
    combined.errors = indexed_errors.into_iter().map(|(_, err)| err).collect();
    combined
}

/// Summarizes a single file. On error, nothing from the file is kept.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Level;

    /// Creates a fresh directory for one test.
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("logsum-files-{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes `count` files with different contents and returns their paths
    /// along with the text of all of them concatenated.
    fn write_files(dir: &Path, count: usize) -> (Vec<PathBuf>, String) {
        let levels = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"];
        let mut all = String::new();
        let paths = (0..count)
            .map(|i| {
                let mut text = String::new();
                for j in 0..=i % 7 {
                    let level = levels[(i + j) % levels.len()];
                    text.push_str(&format!("t {level} target{}: m\n", j % 3));
                }
                if i % 4 == 0 {
                    text.push_str("malformed\n\n");
                }
                let path = dir.join(format!("{i}.log"));
                std::fs::write(&path, &text).unwrap();
                all.push_str(&text);
                path
            })
            .collect();
        (paths, all)
    }

    #[test]
    fn matches_sequential_summary_for_any_thread_count() {
        let dir = test_dir("thread_counts");
        let (paths, all) = write_files(&dir, 50);
        let expected = Summary::from_text(&all);
        for threads in [0, 1, 2, 3, 8, 64] {
            let result = summarize_files(&paths, &Filter::default(), threads);
            assert!(result.errors.is_empty());
            assert_eq!(result.summary, expected, "threads: {threads}");
        }
    }

    #[test]
    fn applies_filter() {
        let dir = test_dir("filter");
        let (paths, all) = write_files(&dir, 20);
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("target1".to_owned()),
        };
        let mut expected = Summary::new();
        expected.add_text_filtered(&all, &filter);
        assert_eq!(summarize_files(&paths, &filter, 4).summary, expected);
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let result = summarize_files::<PathBuf>(&[], &Filter::default(), 4);
        assert_eq!(result.summary, Summary::new());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn skips_unreadable_files_and_reports_them_in_order() {
        let dir = test_dir("unreadable");
        let (mut paths, all) = write_files(&dir, 10);
        paths.insert(7, dir.join("missing-b.log"));
        paths.insert(2, dir.join("missing-a.log"));
        // A directory can be opened on some platforms but never read.
        paths.push(dir.clone());

        let result = summarize_files(&paths, &Filter::default(), 3);
        assert_eq!(result.summary, Summary::from_text(&all));
        let failed: Vec<_> = result.errors.iter().map(|e| e.path.clone()).collect();
        assert_eq!(
            failed,
            [
                dir.join("missing-a.log"),
                dir.join("missing-b.log"),
                dir.clone()
            ]
        );
    }

    #[test]
    fn counts_repeated_paths_each_time() {
        let dir = test_dir("repeated");
        let path = dir.join("a.log");
        std::fs::write(&path, "t INFO x: m\n").unwrap();
        let result = summarize_files(&[&path, &path], &Filter::default(), 2);
        assert_eq!(result.summary.level_count(Level::Info), 2);
    }

    #[test]
    fn error_message_names_path_and_reason() {
        let err = FileError {
            path: PathBuf::from("logs/a.log"),
            error: io::Error::new(io::ErrorKind::NotFound, "no such file"),
        };
        assert_eq!(err.to_string(), "cannot read logs/a.log: no such file");
    }

    #[test]
    fn default_threads_is_bounded_by_file_count() {
        assert_eq!(default_threads(0), 1);
        assert_eq!(default_threads(1), 1);
        assert!(default_threads(1000) >= 1);
    }
}
