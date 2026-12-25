//! Summarizing log files from disk, in parallel.

use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::summary::Summary;

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    pub path: PathBuf,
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

/// The result of summarizing several files.
#[derive(Debug, Default)]
pub struct Report {
    /// Combined summary of every file that was read completely.
    pub summary: Summary,
    /// Files that could not be read, in the order they were given.
    pub errors: Vec<FileError>,
}

/// Summarizes log text from `reader`, one line at a time.
///
/// Invalid UTF-8 is replaced rather than rejected, so a stray bad byte only
/// affects the line it is on.
pub fn summarize_reader(mut reader: impl BufRead, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            return Ok(summary);
        }
        let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        summary.add_line_filtered(&String::from_utf8_lossy(line), filter);
    }
}

/// Summarizes one file. The file is streamed, not loaded into memory whole.
pub fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    summarize_reader(BufReader::new(File::open(path)?), filter)
}

/// Summarizes `files` in parallel, using as many threads as the machine
/// offers (but never more than there are files).
///
/// A file that cannot be read (or fails partway through) contributes nothing
/// to the summary and is reported in [`Report::errors`]; the other files are
/// still processed.
pub fn summarize_files(files: &[PathBuf], filter: &Filter) -> Report {
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    summarize_files_with_threads(files, filter, threads)
}

/// Like [`summarize_files`], with an explicit upper bound on worker threads
/// (values below 1 are treated as 1).
pub fn summarize_files_with_threads(files: &[PathBuf], filter: &Filter, threads: usize) -> Report {
    let threads = threads.clamp(1, files.len().max(1));
    // Workers repeatedly claim the next unprocessed file, so a few large files
    // don't leave other threads idle.
    let next = AtomicUsize::new(0);

    let worker = || {
        let mut summary = Summary::new();
        let mut errors = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = files.get(index) else {
                return (summary, errors);
            };
            match summarize_file(path, filter) {
                Ok(file_summary) => summary.merge(&file_summary),
                Err(error) => errors.push((
                    index,
                    FileError {
                        path: path.clone(),
                        error,
                    },
                )),
            }
        }
    };

    let results: Vec<_> = if threads == 1 {
        vec![worker()]
    } else {
        thread::scope(|scope| {
            let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        })
    };

    let mut report = Report::default();
    let mut errors = Vec::new();
    for (summary, worker_errors) in results {
        report.summary.merge(&summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    report.errors = errors.into_iter().map(|(_, e)| e).collect();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Level;
    use std::io::{Cursor, Read};

    #[test]
    fn reader_matches_from_text() {
        let text = "ts INFO a: x\r\n\nbad\nts WARN b: y\n   \nts ERROR a: z";
        let s = summarize_reader(Cursor::new(text), &Filter::default()).unwrap();
        assert_eq!(s, Summary::from_text(text));
        assert_eq!(s.records(), 3);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn reader_applies_filter() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: None,
        };
        let s =
            summarize_reader(Cursor::new("ts INFO a: x\nts WARN a: y\nbad\n"), &filter).unwrap();
        assert_eq!(s.records(), 1);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn invalid_utf8_only_spoils_its_line() {
        let bytes = b"ts INFO a: caf\xe9\nts INFO \xff: x\nts WARN b: ok\n".to_vec();
        let s = summarize_reader(Cursor::new(bytes), &Filter::default()).unwrap();
        assert_eq!(s.records(), 3);
        assert_eq!(s.target_count("a"), 1);
        assert_eq!(s.target_count("b"), 1);
    }

    /// A reader that yields some data and then fails.
    struct Failing(Cursor<&'static [u8]>);

    impl Read for Failing {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.0.read(buf)? {
                0 => Err(io::Error::other("disk on fire")),
                n => Ok(n),
            }
        }
    }

    #[test]
    fn reader_error_is_returned() {
        let reader = BufReader::new(Failing(Cursor::new(b"ts INFO a: x\n")));
        let err = summarize_reader(reader, &Filter::default()).unwrap_err();
        assert_eq!(err.to_string(), "disk on fire");
    }

    #[test]
    fn file_error_display() {
        let e = FileError {
            path: "logs/a.log".into(),
            error: io::Error::other("boom"),
        };
        assert_eq!(e.to_string(), "cannot read logs/a.log: boom");
    }

    #[test]
    fn no_files_gives_empty_report() {
        let r = summarize_files(&[], &Filter::default());
        assert_eq!(r.summary, Summary::new());
        assert!(r.errors.is_empty());
    }
}
