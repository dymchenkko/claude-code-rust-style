//! Helpers shared by integration tests.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// A temporary directory removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates a fresh directory unique to this process and `name`.
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("logsum-{name}-{}", std::process::id()));
        // Leftovers from an earlier run with a recycled PID would skew counts.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Writes `contents` to `name` inside the directory and returns its path.
    pub fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    // `allow`, not `expect`: each test crate compiles this module separately,
    // and only some of them use this method.
    #[allow(dead_code, reason = "not every test crate uses every helper")]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Deterministic log text for file `i`: `i + 1` records cycling through
/// levels and targets, plus one malformed line when `i` is a multiple of 3.
pub fn generated_log(i: usize) -> String {
    const LEVELS: [&str; 5] = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"];
    const TARGETS: [&str; 3] = ["http.server", "db", "cache"];
    let mut text = String::new();
    for n in 0..=i {
        let level = LEVELS[(i + n) % LEVELS.len()];
        let target = TARGETS[(i * 7 + n) % TARGETS.len()];
        writeln!(
            text,
            "2026-11-21T10:00:{n:02}Z {level} {target}: line {n} of file {i}"
        )
        .unwrap();
    }
    if i % 3 == 0 {
        text.push_str("not a log line\n");
    }
    text
}
