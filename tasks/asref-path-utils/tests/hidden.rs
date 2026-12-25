#[macro_use]
mod support;

use std::path::{Path, PathBuf};

use pathkit::{count_lines, has_extension, relative_to};

#[test]
fn extensions() {
    assert!(has_extension(Path::new("report.TXT"), "txt"));
    assert!(has_extension(Path::new("dir/archive.tar.gz"), "gz"));
    assert!(!has_extension(Path::new("README"), "md"));
    assert!(!has_extension(Path::new("notes.md"), "txt"));
    let owned = PathBuf::from("a/b/photo.JPeG");
    let ext = String::from("jpeg");
    assert!(has_extension(&owned, &ext));
}

#[test]
fn relative_paths() {
    assert_eq!(relative_to(Path::new("/srv/app/logs/a.log"), Path::new("/srv/app")), Some(PathBuf::from("logs/a.log")));
    assert_eq!(relative_to(Path::new("/srv/application"), Path::new("/srv/app")), None);
    assert_eq!(relative_to(Path::new("/srv/app"), Path::new("/srv/app")), Some(PathBuf::new()));
    let p = PathBuf::from("x/y/z");
    let base = PathBuf::from("x");
    assert_eq!(relative_to(&p, &base), Some(PathBuf::from("y/z")));
}

fn temp_file(name: &str, contents: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pathkit-hidden-{}-{name}", std::process::id()));
    std::fs::write(&path, contents).expect("write temp file");
    path
}

#[test]
fn counting_lines() {
    let p = temp_file("three", "a\nb\nc\n");
    assert_eq!(v!(count_lines(&p)), 3);
    let p = temp_file("no-trailing", "a\nb");
    assert_eq!(v!(count_lines(&p)), 2);
    let p = temp_file("empty", "");
    assert_eq!(v!(count_lines(p.as_path())), 0);
}

#[test]
fn counting_lines_of_missing_file_fails() {
    let missing = std::env::temp_dir().join("pathkit-hidden-definitely-missing-file");
    assert!(failed!(count_lines(&missing)));
}
