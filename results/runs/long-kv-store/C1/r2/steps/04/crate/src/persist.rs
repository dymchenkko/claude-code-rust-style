//! The on-disk snapshot format and the errors reported when reading it.
//!
//! A snapshot is a fixed 28-byte header followed by a body. All integers are
//! little-endian.
//!
//! Header (its layout is the same in every format version, so that a reader
//! can always tell a damaged file from one written by a newer version):
//!
//! | Field        | Type     | Meaning                                    |
//! |--------------|----------|--------------------------------------------|
//! | `magic`      | 8 bytes  | [`MAGIC`]                                  |
//! | `version`    | `u32`    | Body format version, currently 1           |
//! | `body_len`   | `u64`    | Length of the body in bytes                |
//! | `body_crc`   | `u32`    | CRC-32 (IEEE) of the body                  |
//! | `header_crc` | `u32`    | CRC-32 (IEEE) of the preceding 24 bytes    |
//!
//! Version 1 body: an entry count (`u64`), then that many entries, each:
//!
//! | Field       | Type                | Meaning                            |
//! |-------------|---------------------|------------------------------------|
//! | `key_len`   | `u64`               | Length of the key in bytes         |
//! | `key`       | `key_len` bytes     | The key, UTF-8                     |
//! | `value_len` | `u64`               | Length of the value in bytes       |
//! | `value`     | `value_len` bytes   | The value                          |
//! | `ttl_tag`   | `u8`                | 0: never expires; 1: TTL follows   |
//! | `ttl`       | `u64`, if tag is 1  | Remaining milliseconds, nonzero    |
//!
//! Lengths are explicit, so keys and values may contain any bytes.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies a kvlite snapshot. The leading non-ASCII byte and the line
/// ending catch files that were mangled by text-mode transfers.
const MAGIC: [u8; 8] = *b"\x89KVLT\r\n\x1a";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 28;
/// Length of the header fields covered by `header_crc`.
const HEADER_CRC_COVERED_LEN: usize = 24;

const TTL_TAG_NONE: u8 = 0;
const TTL_TAG_SOME: u8 = 1;

/// The reason [`Store::load`](crate::Store::load) failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file does not exist.
    NotFound,
    /// Reading the file failed for a reason other than it not existing.
    Io(io::Error),
    /// The file ends before the snapshot does, for example because a copy
    /// or write was cut short.
    Truncated,
    /// The file is not a kvlite snapshot, or its contents are damaged. The
    /// string describes what was wrong.
    Corrupt(&'static str),
    /// The file is a kvlite snapshot written in a format version this build
    /// cannot read.
    UnsupportedVersion(u32),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "snapshot file not found"),
            Self::Io(err) => write!(f, "failed to read snapshot file: {err}"),
            Self::Truncated => write!(f, "snapshot file is truncated"),
            Self::Corrupt(reason) => write!(f, "snapshot file is corrupt: {reason}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported snapshot format version {version}")
            }
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for LoadError {
    fn from(err: io::Error) -> Self {
        if err.kind() == io::ErrorKind::NotFound {
            Self::NotFound
        } else {
            Self::Io(err)
        }
    }
}

/// One live entry in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record<K, V> {
    pub(crate) key: K,
    pub(crate) value: V,
    /// Milliseconds until the entry expires, or `None` if it never expires.
    /// Never `Some(0)`.
    pub(crate) remaining_millis: Option<u64>,
}

/// Serializes `records` into a complete snapshot file image.
pub(crate) fn encode(records: &[Record<&str, &[u8]>]) -> Vec<u8> {
    let mut buf = vec![0; HEADER_LEN];
    put_u64(&mut buf, records.len() as u64);
    for record in records {
        debug_assert_ne!(record.remaining_millis, Some(0));
        put_bytes(&mut buf, record.key.as_bytes());
        put_bytes(&mut buf, record.value);
        match record.remaining_millis {
            None => buf.push(TTL_TAG_NONE),
            Some(millis) => {
                buf.push(TTL_TAG_SOME);
                put_u64(&mut buf, millis);
            }
        }
    }
    write_header(&mut buf, VERSION);
    buf
}

/// Parses a snapshot file image produced by [`encode`].
pub(crate) fn decode(bytes: &[u8]) -> Result<Vec<Record<String, Vec<u8>>>, LoadError> {
    let body = check_frame(bytes)?;
    let mut reader = Reader { rest: body };
    let count = reader.u64()?;
    // Each entry takes at least 17 bytes, which bounds a sane preallocation.
    let capacity = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(body.len() / 17);
    let mut records = Vec::with_capacity(capacity);
    for _ in 0..count {
        let key = String::from_utf8(reader.bytes()?.to_vec())
            .map_err(|_| LoadError::Corrupt("key is not valid UTF-8"))?;
        let value = reader.bytes()?.to_vec();
        let remaining_millis = match reader.u8()? {
            TTL_TAG_NONE => None,
            TTL_TAG_SOME => match reader.u64()? {
                0 => return Err(LoadError::Corrupt("entry has a zero time-to-live")),
                millis => Some(millis),
            },
            _ => return Err(LoadError::Corrupt("unknown time-to-live tag")),
        };
        records.push(Record {
            key,
            value,
            remaining_millis,
        });
    }
    if !reader.rest.is_empty() {
        return Err(LoadError::Corrupt("unexpected data after the last entry"));
    }
    Ok(records)
}

/// Validates the header and checksums of `bytes` and returns the body.
fn check_frame(bytes: &[u8]) -> Result<&[u8], LoadError> {
    let Some((header, rest)) = bytes.split_first_chunk::<HEADER_LEN>() else {
        let prefix_len = bytes.len().min(MAGIC.len());
        return if bytes[..prefix_len] == MAGIC[..prefix_len] {
            Err(LoadError::Truncated)
        } else {
            Err(LoadError::Corrupt("not a kvlite snapshot"))
        };
    };
    if header[..8] != MAGIC {
        return Err(LoadError::Corrupt("not a kvlite snapshot"));
    }
    let field_u32 = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    if field_u32(24) != crc32(&header[..HEADER_CRC_COVERED_LEN]) {
        return Err(LoadError::Corrupt("header checksum mismatch"));
    }
    let version = field_u32(8);
    if version != VERSION {
        return Err(LoadError::UnsupportedVersion(version));
    }
    let body_len = u64::from_le_bytes(header[12..20].try_into().unwrap());
    match (rest.len() as u64).cmp(&body_len) {
        std::cmp::Ordering::Less => return Err(LoadError::Truncated),
        std::cmp::Ordering::Greater => {
            return Err(LoadError::Corrupt("unexpected data after the snapshot"));
        }
        std::cmp::Ordering::Equal => {}
    }
    if field_u32(20) != crc32(rest) {
        return Err(LoadError::Corrupt("body checksum mismatch"));
    }
    Ok(rest)
}

/// Fills in the header of `buf`, whose body starts at `HEADER_LEN`.
fn write_header(buf: &mut [u8], version: u32) {
    let (header, body) = buf.split_at_mut(HEADER_LEN);
    header[..8].copy_from_slice(&MAGIC);
    header[8..12].copy_from_slice(&version.to_le_bytes());
    header[12..20].copy_from_slice(&(body.len() as u64).to_le_bytes());
    header[20..24].copy_from_slice(&crc32(body).to_le_bytes());
    let header_crc = crc32(&header[..HEADER_CRC_COVERED_LEN]);
    header[24..28].copy_from_slice(&header_crc.to_le_bytes());
}

fn put_u64(buf: &mut Vec<u8>, n: u64) {
    buf.extend_from_slice(&n.to_le_bytes());
}

fn put_bytes(buf: &mut Vec<u8>, bytes: &[u8]) {
    put_u64(buf, bytes.len() as u64);
    buf.extend_from_slice(bytes);
}

/// Reads fields from a body whose checksum has already been verified, so
/// running out of bytes means the writer was faulty, not that the file was
/// truncated.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: u64) -> Result<&'a [u8], LoadError> {
        let len = usize::try_from(len)
            .ok()
            .filter(|&len| len <= self.rest.len())
            .ok_or(LoadError::Corrupt("entry extends past the end of the body"))?;
        let (taken, rest) = self.rest.split_at(len);
        self.rest = rest;
        Ok(taken)
    }

    fn u8(&mut self) -> Result<u8, LoadError> {
        Ok(self.take(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, LoadError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn bytes(&mut self) -> Result<&'a [u8], LoadError> {
        let len = self.u64()?;
        self.take(len)
    }
}

const CRC32_TABLE: [u32; 256] = crc32_table();

const fn crc32_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xEDB8_8320
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

/// Computes the CRC-32 (IEEE 802.3) checksum of `data`.
fn crc32(data: &[u8]) -> u32 {
    let crc = data.iter().fold(!0u32, |crc, &byte| {
        CRC32_TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8)
    });
    !crc
}

/// Replaces the file at `path` with `data` so that a crash leaves either the
/// old file or the complete new one, never a partial write.
pub(crate) fn write_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    let temp_path = temp_path_for(path)?;
    let result = write_and_sync(&temp_path, data).and_then(|()| fs::rename(&temp_path, path));
    if result.is_err() {
        // Best effort: the original error is the one worth reporting.
        let _ = fs::remove_file(&temp_path);
    }
    result?;
    sync_parent_dir(path)
}

fn write_and_sync(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// Returns a unique path in the same directory as `path`, so that renaming
/// it onto `path` is atomic.
fn temp_path_for(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "snapshot path has no file name",
        )
    })?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(
        ".tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    Ok(path.with_file_name(temp_name))
}

/// Makes the rename that created `path` durable.
#[cfg(unix)]
fn sync_parent_dir(path: &Path) -> io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        encode(&[
            Record {
                key: "a",
                value: b"\x00\xff",
                remaining_millis: None,
            },
            Record {
                key: "b\u{1F600}",
                value: b"",
                remaining_millis: Some(5),
            },
        ])
    }

    /// Builds a file with valid header and checksums around `body`.
    fn frame(body: &[u8]) -> Vec<u8> {
        let mut buf = vec![0; HEADER_LEN];
        buf.extend_from_slice(body);
        write_header(&mut buf, VERSION);
        buf
    }

    fn body_with_one_entry(key: &[u8], ttl_tag: u8, ttl: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        put_u64(&mut body, 1);
        put_bytes(&mut body, key);
        put_bytes(&mut body, b"v");
        body.push(ttl_tag);
        body.extend_from_slice(ttl);
        body
    }

    fn assert_corrupt(result: Result<Vec<Record<String, Vec<u8>>>, LoadError>) {
        match result {
            Err(LoadError::Corrupt(_)) => {}
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn crc32_matches_reference_value() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trips_records() {
        let decoded = decode(&sample()).unwrap();
        assert_eq!(
            decoded,
            vec![
                Record {
                    key: "a".to_string(),
                    value: vec![0, 0xff],
                    remaining_millis: None
                },
                Record {
                    key: "b\u{1F600}".to_string(),
                    value: Vec::new(),
                    remaining_millis: Some(5),
                },
            ]
        );
    }

    #[test]
    fn round_trips_empty_snapshot() {
        assert_eq!(decode(&encode(&[])).unwrap(), Vec::new());
    }

    #[test]
    fn every_proper_prefix_is_truncated() {
        let bytes = sample();
        for len in 0..bytes.len() {
            match decode(&bytes[..len]) {
                Err(LoadError::Truncated) => {}
                other => panic!("prefix of length {len}: expected Truncated, got {other:?}"),
            }
        }
    }

    #[test]
    fn every_single_bit_flip_is_corrupt() {
        let bytes = sample();
        for index in 0..bytes.len() {
            for bit in 0..8 {
                let mut damaged = bytes.clone();
                damaged[index] ^= 1 << bit;
                match decode(&damaged) {
                    Err(LoadError::Corrupt(_)) => {}
                    other => panic!("flip byte {index} bit {bit}: expected Corrupt, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn trailing_data_is_corrupt() {
        let mut bytes = sample();
        bytes.push(0);
        assert_corrupt(decode(&bytes));
    }

    #[test]
    fn short_file_with_wrong_magic_is_corrupt() {
        assert_corrupt(decode(b"hello"));
    }

    #[test]
    fn other_file_type_is_corrupt() {
        assert_corrupt(decode(&[b'x'; 100]));
    }

    #[test]
    fn newer_version_is_unsupported() {
        let mut bytes = sample();
        write_header(&mut bytes, 2);
        match decode(&bytes) {
            Err(LoadError::UnsupportedVersion(2)) => {}
            other => panic!("expected UnsupportedVersion(2), got {other:?}"),
        }
    }

    #[test]
    fn invalid_utf8_key_is_corrupt() {
        assert_corrupt(decode(&frame(&body_with_one_entry(
            b"\xff",
            TTL_TAG_NONE,
            &[],
        ))));
    }

    #[test]
    fn unknown_ttl_tag_is_corrupt() {
        assert_corrupt(decode(&frame(&body_with_one_entry(b"k", 2, &[]))));
    }

    #[test]
    fn zero_ttl_is_corrupt() {
        let ttl = 0u64.to_le_bytes();
        assert_corrupt(decode(&frame(&body_with_one_entry(
            b"k",
            TTL_TAG_SOME,
            &ttl,
        ))));
    }

    #[test]
    fn count_larger_than_entries_is_corrupt() {
        let mut body = body_with_one_entry(b"k", TTL_TAG_NONE, &[]);
        body[..8].copy_from_slice(&2u64.to_le_bytes());
        assert_corrupt(decode(&frame(&body)));
    }

    #[test]
    fn count_smaller_than_entries_is_corrupt() {
        let mut body = body_with_one_entry(b"k", TTL_TAG_NONE, &[]);
        body[..8].copy_from_slice(&0u64.to_le_bytes());
        assert_corrupt(decode(&frame(&body)));
    }

    #[test]
    fn huge_length_is_corrupt_not_a_panic() {
        let mut body = Vec::new();
        put_u64(&mut body, u64::MAX);
        put_u64(&mut body, u64::MAX);
        assert_corrupt(decode(&frame(&body)));
    }

    #[test]
    fn not_found_io_error_maps_to_not_found() {
        let err = LoadError::from(io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(err, LoadError::NotFound));
        let err = LoadError::from(io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(matches!(err, LoadError::Io(e) if e.kind() == io::ErrorKind::PermissionDenied));
    }
}
