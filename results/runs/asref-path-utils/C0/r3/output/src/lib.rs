//! Filesystem path helpers.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`,
/// compared ignoring ASCII case (`report.TXT` has extension `txt`).
///
/// `ext` is given without the leading dot. A path with no extension never
/// matches, and an empty `ext` never matches (so `"file."` does not match `""`).
/// Dotfiles such as `.bashrc` have no extension.
pub fn has_extension<P: AsRef<Path>>(path: P, ext: &str) -> bool {
    if ext.is_empty() {
        return false;
    }
    match path.as_ref().extension() {
        Some(actual) => actual.as_encoded_bytes().eq_ignore_ascii_case(ext.as_bytes()),
        None => false,
    }
}

/// Reads the file at `path` and returns its number of lines.
///
/// A final line without a trailing newline still counts; an empty file has
/// 0 lines. Lines are delimited by `\n` (so `\r\n` files count correctly).
/// The file need not be valid UTF-8 and is streamed rather than loaded whole.
///
/// # Errors
///
/// Returns any I/O error encountered opening or reading the file.
pub fn count_lines<P: AsRef<Path>>(path: P) -> io::Result<usize> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut lines = 0;
    let mut last_byte = None;
    loop {
        let buf = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if buf.is_empty() {
            break;
        }
        lines += buf.iter().filter(|&&b| b == b'\n').count();
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    if matches!(last_byte, Some(b) if b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// If `path` is inside `base`, returns the remainder of `path` after `base`.
///
/// Comparison is component by component with no filesystem access, so
/// `/srv/application` is *not* inside `/srv/app`, and redundant separators
/// or `.` components are ignored. `..` is not resolved. A path relative to
/// itself is the empty path. Returns `None` if `path` is not inside `base`.
pub fn relative_to<P: AsRef<Path>, B: AsRef<Path>>(path: P, base: B) -> Option<PathBuf> {
    path.as_ref()
        .strip_prefix(base.as_ref())
        .ok()
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::io::Write;

    #[test]
    fn extension_matches_ignoring_case() {
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TXT"));
        assert!(has_extension("/a/b/report.Txt", "tXt"));
        assert!(has_extension("archive.tar.gz", "gz"));
        assert!(!has_extension("archive.tar.gz", "tar.gz"));
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", ".txt"));
    }

    #[test]
    fn no_extension_never_matches() {
        assert!(!has_extension("Makefile", ""));
        assert!(!has_extension("Makefile", "makefile"));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("file.", ""));
        assert!(!has_extension("", ""));
        assert!(!has_extension("dir.d/", "x"));
        assert!(has_extension("dir.d/", "d"));
    }

    #[test]
    fn accepts_many_path_forms() {
        let s = String::from("a.rs");
        let pb = PathBuf::from("a.rs");
        let os = OsString::from("a.rs");
        assert!(has_extension(&s, "rs"));
        assert!(has_extension(s.as_str(), "rs"));
        assert!(has_extension(&pb, "rs"));
        assert!(has_extension(pb.as_path(), "rs"));
        assert!(has_extension(&os, "rs"));
        assert!(has_extension(pb, "rs"));
        let ext = String::from("RS");
        assert!(has_extension("a.rs", &ext));
    }

    #[cfg(unix)]
    #[test]
    fn extension_on_non_utf8_path() {
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(std::ffi::OsStr::from_bytes(b"\xff\xfe.LOG"));
        assert!(has_extension(p, "log"));
        let p = Path::new(std::ffi::OsStr::from_bytes(b"x.\xff"));
        assert!(!has_extension(p, "log"));
    }

    fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pathkit-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        File::create(&path).unwrap().write_all(contents).unwrap();
        path
    }

    #[test]
    fn counts_lines() {
        let cases: &[(&str, &[u8], usize)] = &[
            ("empty", b"", 0),
            ("one-nl", b"a\n", 1),
            ("one-no-nl", b"a", 1),
            ("two", b"a\nb\n", 2),
            ("two-no-nl", b"a\nb", 2),
            ("blank", b"\n", 1),
            ("blanks", b"\n\n\n", 3),
            ("crlf", b"a\r\nb\r\n", 2),
            ("binary", b"\xff\x00\n\xfe", 2),
        ];
        for (name, contents, expected) in cases {
            let path = temp_file(name, contents);
            assert_eq!(count_lines(&path).unwrap(), *expected, "case {name}");
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn counts_lines_in_large_file() {
        let mut data = b"line\n".repeat(100_000);
        data.extend_from_slice(b"tail");
        let path = temp_file("large", &data);
        assert_eq!(count_lines(&path).unwrap(), 100_001);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn count_lines_reports_errors() {
        let err = count_lines("/definitely/does/not/exist.txt").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(count_lines(std::env::temp_dir()).is_err());
    }

    #[test]
    fn relative_inside_base() {
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log"))
        );
        assert_eq!(relative_to("/srv/app/", "/srv"), Some(PathBuf::from("app")));
        assert_eq!(relative_to("a/b/c", "a"), Some(PathBuf::from("b/c")));
        assert_eq!(relative_to("/srv//app/./x", "/srv/app/"), Some(PathBuf::from("x")));
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("/srv/app/", "/srv/app"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_outside_base() {
        assert_eq!(relative_to("/srv/application/x", "/srv/app"), None);
        assert_eq!(relative_to("/srv", "/srv/app"), None);
        assert_eq!(relative_to("/other/app", "/srv/app"), None);
        assert_eq!(relative_to("srv/app/x", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app/x", "srv/app"), None);
    }

    #[test]
    fn relative_accepts_mixed_forms() {
        let base = PathBuf::from("/srv/app");
        let path = String::from("/srv/app/logs");
        assert_eq!(relative_to(&path, &base), Some(PathBuf::from("logs")));
        assert_eq!(relative_to(Path::new("/srv/app/logs"), "/srv/app"), Some(PathBuf::from("logs")));
    }
}
