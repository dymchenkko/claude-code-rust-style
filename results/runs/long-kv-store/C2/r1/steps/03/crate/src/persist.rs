//! On-disk format used by [`Store::save`](crate::Store::save) and
//! [`Store::load`](crate::Store::load).
//!
//! The format is documented in the crate-level docs (`lib.rs`).

use std::backtrace::Backtrace;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: [u8; 4] = *b"KVLT";
const VERSION: u16 = 1;
const HEADER_LEN: usize = 22;
/// Bytes covered by `header_crc`: everything in the header before it.
const HEADER_CRC_OFFSET: usize = 18;

/// An entry as stored in a file: key, value, and remaining time-to-live.
pub(crate) type Record = (String, Vec<u8>, Option<u64>);

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Why [`Store::load`](crate::Store::load) failed.
///
/// Use the `is_*` methods to tell the cases apart. Exactly one of them
/// returns `true` for any given error.
///
/// # Examples
///
/// ```
/// use kvlite::Store;
/// use kvlite::clock::SystemClock;
///
/// match Store::load("does-not-exist.kvlite", SystemClock) {
///     Ok(store) => println!("loaded {} keys", store.len()),
///     Err(e) if e.is_not_found() => println!("no saved data yet; starting empty"),
///     Err(e) => panic!("cannot load store: {e}"),
/// }
/// ```
#[derive(Debug)]
pub struct LoadError {
    kind: LoadErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum LoadErrorKind {
    NotFound(io::Error),
    Io(io::Error),
    Truncated,
    Corrupt(&'static str),
    UnsupportedVersion(u16),
}

impl LoadError {
    fn new(kind: LoadErrorKind) -> Self {
        Self { kind, backtrace: Backtrace::capture() }
    }

    fn corrupt(reason: &'static str) -> Self {
        Self::new(LoadErrorKind::Corrupt(reason))
    }

    fn from_io(err: io::Error) -> Self {
        if err.kind() == io::ErrorKind::NotFound {
            Self::new(LoadErrorKind::NotFound(err))
        } else {
            Self::new(LoadErrorKind::Io(err))
        }
    }

    /// Returns `true` if the file does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, LoadErrorKind::NotFound(_))
    }

    /// Returns `true` if reading the file failed for a reason other than it
    /// not existing, such as missing permissions.
    ///
    /// The underlying [`io::Error`] is available through
    /// [`Error::source`](std::error::Error::source).
    #[must_use]
    pub fn is_io(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Io(_))
    }

    /// Returns `true` if the file ends before all the data its header
    /// promises, as happens when a write is cut short.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Truncated)
    }

    /// Returns `true` if the file is not a valid store file: it has the wrong
    /// magic bytes, a checksum mismatch, malformed contents, or trailing data.
    #[must_use]
    pub fn is_corrupt(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Corrupt(_))
    }

    /// Returns `true` if the file is a store file written in a format version
    /// this build does not understand, typically by a newer version of the
    /// library.
    #[must_use]
    pub fn is_unsupported_version(&self) -> bool {
        matches!(self.kind, LoadErrorKind::UnsupportedVersion(_))
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// It is only populated if backtraces are enabled, for example with
    /// `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            LoadErrorKind::NotFound(_) => f.write_str("store file not found"),
            LoadErrorKind::Io(_) => f.write_str("failed to read store file"),
            LoadErrorKind::Truncated => f.write_str("store file is truncated"),
            LoadErrorKind::Corrupt(reason) => write!(f, "store file is corrupt: {reason}"),
            LoadErrorKind::UnsupportedVersion(v) => {
                write!(f, "store file has unsupported format version {v} (expected {VERSION})")
            }
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            LoadErrorKind::NotFound(e) | LoadErrorKind::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// Why [`Store::save`](crate::Store::save) failed.
///
/// Saving can only fail because of I/O; the underlying [`io::Error`] is
/// available through [`Error::source`](std::error::Error::source) or
/// [`io_error`](Self::io_error). A failed save leaves any existing file at the
/// target path untouched.
#[derive(Debug)]
pub struct SaveError {
    source: io::Error,
    backtrace: Backtrace,
}

impl SaveError {
    fn new(source: io::Error) -> Self {
        Self { source, backtrace: Backtrace::capture() }
    }

    /// Returns the I/O error that caused the save to fail.
    #[must_use]
    pub fn io_error(&self) -> &io::Error {
        &self.source
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// It is only populated if backtraces are enabled, for example with
    /// `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("failed to write store file")
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Serializes `records` into a complete file image.
pub(crate) fn encode<'a>(
    records: impl Iterator<Item = (&'a str, &'a [u8], Option<u64>)>,
) -> Vec<u8> {
    let mut payload = vec![0u8; 8]; // count, patched below
    let mut count: u64 = 0;
    for (key, value, ttl) in records {
        put_bytes(&mut payload, key.as_bytes());
        put_bytes(&mut payload, value);
        match ttl {
            None => payload.push(0),
            Some(ms) => {
                payload.push(1);
                payload.extend_from_slice(&ms.to_le_bytes());
            }
        }
        count += 1;
    }
    payload[..8].copy_from_slice(&count.to_le_bytes());

    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&crc32(&payload).to_le_bytes());
    let header_crc = crc32(&out);
    out.extend_from_slice(&header_crc.to_le_bytes());
    debug_assert_eq!(out.len(), HEADER_LEN);
    out.extend_from_slice(&payload);
    out
}

fn put_bytes(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Writes `data` to `path` atomically.
///
/// The data goes to a temporary file in the same directory, which is flushed
/// to disk and then renamed over `path`. Readers therefore see either the old
/// file or the complete new one, never a partial write.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), SaveError> {
    let tmp = temp_path(path);
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        // Best effort: the original error is the one worth reporting.
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(SaveError::new)
}

/// Returns a sibling path of `path` that no other save in this process uses.
fn temp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().map(std::ffi::OsStr::to_os_string).unwrap_or_default();
    name.push(format!(".{}.{n}.tmp", std::process::id()));
    path.with_file_name(name)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Reads and validates the file at `path`.
pub(crate) fn read(path: &Path) -> Result<Vec<Record>, LoadError> {
    let data = fs::read(path).map_err(LoadError::from_io)?;
    decode(&data)
}

/// Validates a complete file image and returns its records.
pub(crate) fn decode(data: &[u8]) -> Result<Vec<Record>, LoadError> {
    // Magic. Any prefix of a valid file, including an empty one, is truncated.
    let magic_len = data.len().min(MAGIC.len());
    if data[..magic_len] != MAGIC[..magic_len] {
        return Err(LoadError::corrupt("not a kvlite store file (bad magic bytes)"));
    }
    if data.len() < HEADER_LEN {
        // Check the version first if we have it, so an old reader reports a
        // newer file as unsupported rather than truncated.
        if data.len() >= 6 {
            check_version(data)?;
        }
        return Err(LoadError::new(LoadErrorKind::Truncated));
    }

    let (header, payload) = data.split_at(HEADER_LEN);
    let mut h = Reader::new(header);
    h.skip(MAGIC.len());
    check_version(data)?;
    h.skip(2);
    let payload_len = h.u64().expect("header length checked");
    let payload_crc = h.u32().expect("header length checked");
    let header_crc = h.u32().expect("header length checked");
    if crc32(&header[..HEADER_CRC_OFFSET]) != header_crc {
        return Err(LoadError::corrupt("header checksum mismatch"));
    }

    match (payload.len() as u64).cmp(&payload_len) {
        std::cmp::Ordering::Less => return Err(LoadError::new(LoadErrorKind::Truncated)),
        std::cmp::Ordering::Greater => {
            return Err(LoadError::corrupt("unexpected data after end of store"));
        }
        std::cmp::Ordering::Equal => {}
    }
    if crc32(payload) != payload_crc {
        return Err(LoadError::corrupt("payload checksum mismatch"));
    }

    // The checksums passed, so any structural problem below means the file was
    // written wrongly rather than damaged; it is still reported as corrupt.
    parse_payload(payload).ok_or_else(|| LoadError::corrupt("malformed payload"))
}

fn check_version(data: &[u8]) -> Result<(), LoadError> {
    let version = u16::from_le_bytes([data[4], data[5]]);
    if version == VERSION {
        Ok(())
    } else {
        Err(LoadError::new(LoadErrorKind::UnsupportedVersion(version)))
    }
}

fn parse_payload(payload: &[u8]) -> Option<Vec<Record>> {
    let mut r = Reader::new(payload);
    let count = r.u64()?;
    let mut records = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..count {
        let key = String::from_utf8(r.bytes()?.to_vec()).ok()?;
        let value = r.bytes()?.to_vec();
        let ttl = match r.u8()? {
            0 => None,
            1 => Some(r.u64()?),
            _ => return None,
        };
        if !seen.insert(key.clone()) {
            return None; // duplicate key
        }
        records.push((key, value, ttl));
    }
    r.is_empty().then_some(records)
}

/// A cursor over a byte slice. Every read returns `None` if too few bytes remain.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { rest: data }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.rest.len() {
            return None;
        }
        let (head, tail) = self.rest.split_at(n);
        self.rest = tail;
        Some(head)
    }

    fn skip(&mut self, n: usize) {
        self.rest = &self.rest[n..];
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// Reads a `u64` length followed by that many bytes.
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.u64()?).ok()?;
        self.take(len)
    }

    fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }
}

// ---------------------------------------------------------------------------
// CRC-32 (IEEE 802.3, reflected, polynomial 0xEDB88320)
// ---------------------------------------------------------------------------

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i: u32 = 0;
    while i < 256 {
        let mut c = i;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i as usize] = c;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, &b| CRC_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        encode(
            [("a", &b"1"[..], None), ("ключ\n\0", &[0u8, 255, 10, 13][..], Some(1_500))]
                .into_iter(),
        )
    }

    #[test]
    fn crc32_matches_reference_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn encode_decode_round_trip() {
        let mut records = decode(&sample()).unwrap();
        records.sort();
        assert_eq!(
            records,
            vec![
                ("a".to_owned(), b"1".to_vec(), None),
                ("ключ\n\0".to_owned(), vec![0, 255, 10, 13], Some(1_500)),
            ]
        );
    }

    #[test]
    fn empty_file_image_round_trips() {
        assert_eq!(decode(&encode(std::iter::empty())).unwrap(), vec![]);
    }

    #[test]
    fn every_proper_prefix_is_truncated() {
        let data = sample();
        for len in 0..data.len() {
            let err = decode(&data[..len]).unwrap_err();
            assert!(err.is_truncated(), "prefix of length {len}: {err}");
        }
    }

    #[test]
    fn every_single_bit_flip_is_detected() {
        let data = sample();
        for i in 0..data.len() {
            for bit in 0..8 {
                let mut bad = data.clone();
                bad[i] ^= 1 << bit;
                let err = decode(&bad).unwrap_err();
                if (4..6).contains(&i) {
                    assert!(err.is_unsupported_version(), "byte {i} bit {bit}: {err}");
                } else {
                    assert!(err.is_corrupt(), "byte {i} bit {bit}: {err}");
                }
            }
        }
    }

    #[test]
    fn trailing_data_is_corrupt() {
        let mut data = sample();
        data.push(0);
        assert!(decode(&data).unwrap_err().is_corrupt());
    }

    #[test]
    fn foreign_file_is_corrupt() {
        assert!(decode(b"hello, world").unwrap_err().is_corrupt());
        assert!(decode(b"{}").unwrap_err().is_corrupt());
    }

    #[test]
    fn newer_version_is_unsupported_even_if_short() {
        let mut data = sample();
        data[4..6].copy_from_slice(&2u16.to_le_bytes());
        let err = decode(&data).unwrap_err();
        assert!(err.is_unsupported_version());
        assert!(err.to_string().contains("version 2"), "{err}");
        assert!(decode(&data[..8]).unwrap_err().is_unsupported_version());
    }

    /// Builds a file with valid header and checksums around `payload`, to
    /// check that structural problems are caught even when checksums pass.
    fn wrap(payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        out.extend_from_slice(&crc32(payload).to_le_bytes());
        let header_crc = crc32(&out);
        out.extend_from_slice(&header_crc.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn entry(key: &[u8], value: &[u8], ttl_tag: u8) -> Vec<u8> {
        let mut e = Vec::new();
        put_bytes(&mut e, key);
        put_bytes(&mut e, value);
        e.push(ttl_tag);
        e
    }

    #[test]
    fn malformed_payloads_with_valid_checksums_are_corrupt() {
        let with_count = |count: u64, entries: &[Vec<u8>]| {
            let mut p = count.to_le_bytes().to_vec();
            for e in entries {
                p.extend_from_slice(e);
            }
            wrap(&p)
        };
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("invalid UTF-8 key", with_count(1, &[entry(&[0xFF, 0xFE], b"v", 0)])),
            ("bad ttl tag", with_count(1, &[entry(b"k", b"v", 7)])),
            ("duplicate key", with_count(2, &[entry(b"k", b"1", 0), entry(b"k", b"2", 0)])),
            ("count too high", with_count(2, &[entry(b"k", b"v", 0)])),
            ("count too low", with_count(0, &[entry(b"k", b"v", 0)])),
            ("huge length", with_count(1, &[u64::MAX.to_le_bytes().to_vec()])),
            ("empty payload", wrap(&[])),
        ];
        for (name, data) in cases {
            let err = decode(&data).unwrap_err();
            assert!(err.is_corrupt(), "{name}: {err}");
        }
    }
}
