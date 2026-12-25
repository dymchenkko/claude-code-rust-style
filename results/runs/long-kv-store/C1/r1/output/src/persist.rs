//! The on-disk snapshot format and the errors that loading it can produce.
//!
//! # Format (version 1)
//!
//! All integers are little-endian.
//!
//! ```text
//! file    := magic version payload_len payload checksum
//! magic   := b"KVLT"
//! version := u8                      (currently 1)
//! payload_len := u64                 (length of `payload` in bytes)
//! payload := count entry*            (exactly `count` entries)
//! count   := u64
//! entry   := key_len key value_len value expiry
//! key_len := u64,  key   := key_len bytes of UTF-8
//! value_len := u64, value := value_len raw bytes
//! expiry  := 0u8                     (never expires)
//!          | 1u8 remaining_millis:u64
//! checksum := u32                    (CRC-32/IEEE of every preceding byte)
//! ```
//!
//! Keys and values are length-prefixed, so they may contain any bytes. The
//! explicit payload length lets a short file be reported as truncated rather
//! than corrupt, and the checksum catches damage anywhere in the file.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::io;

const MAGIC: &[u8; 4] = b"KVLT";
const VERSION: u8 = 1;
/// Magic, version, and payload length.
const HEADER_LEN: usize = MAGIC.len() + 1 + 8;
const CHECKSUM_LEN: usize = 4;

const EXPIRY_NEVER: u8 = 0;
const EXPIRY_TTL: u8 = 1;

/// A key, its value, and its remaining time-to-live in milliseconds (`None`
/// for a value that never expires).
pub(crate) type Record = (String, Vec<u8>, Option<u64>);

/// An error returned by [`Store::load`](crate::Store::load).
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file does not exist.
    NotFound,
    /// The file could not be read for a reason other than not existing.
    Io(io::Error),
    /// The file ends before the data it describes, e.g. because a write was
    /// cut short.
    Truncated,
    /// The file was written by an incompatible version of this library.
    UnsupportedVersion(u8),
    /// The file is not a valid snapshot: it is not in this format or its
    /// contents are damaged.
    Corrupt(Corruption),
}

/// Why a file was judged to be corrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Corruption {
    /// The file does not start with the expected magic bytes.
    BadMagic,
    /// The file is longer than its header says.
    TrailingData,
    /// The stored checksum does not match the file's contents.
    ChecksumMismatch,
    /// The checksum matched but the contents are structurally invalid.
    Malformed,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "snapshot file not found"),
            Self::Io(err) => write!(f, "failed to read snapshot file: {err}"),
            Self::Truncated => write!(f, "snapshot file is truncated"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported snapshot format version {version}")
            }
            Self::Corrupt(corruption) => write!(f, "snapshot file is corrupt: {corruption}"),
        }
    }
}

impl Error for LoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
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

impl fmt::Display for Corruption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let description = match self {
            Self::BadMagic => "not a kvlite snapshot",
            Self::TrailingData => "unexpected data after end of snapshot",
            Self::ChecksumMismatch => "checksum mismatch",
            Self::Malformed => "malformed contents",
        };
        f.write_str(description)
    }
}

/// Serializes `records` into a complete snapshot file.
pub(crate) fn encode<'a>(
    records: impl ExactSizeIterator<Item = (&'a str, &'a [u8], Option<u64>)>,
) -> Vec<u8> {
    let mut payload = Vec::new();
    put_u64(&mut payload, records.len() as u64);
    for (key, value, remaining_millis) in records {
        put_bytes(&mut payload, key.as_bytes());
        put_bytes(&mut payload, value);
        match remaining_millis {
            None => payload.push(EXPIRY_NEVER),
            Some(millis) => {
                payload.push(EXPIRY_TTL);
                put_u64(&mut payload, millis);
            }
        }
    }

    let mut file = Vec::with_capacity(HEADER_LEN + payload.len() + CHECKSUM_LEN);
    file.extend_from_slice(MAGIC);
    file.push(VERSION);
    put_u64(&mut file, payload.len() as u64);
    file.extend_from_slice(&payload);
    let checksum = crc32(&file);
    file.extend_from_slice(&checksum.to_le_bytes());
    file
}

/// Parses a complete snapshot file.
pub(crate) fn decode(file: &[u8]) -> Result<Vec<Record>, LoadError> {
    // A file that is a strict prefix of the magic is a cut-off snapshot;
    // anything else that doesn't start with the magic isn't a snapshot.
    let magic_len = file.len().min(MAGIC.len());
    if file[..magic_len] != MAGIC[..magic_len] {
        return Err(LoadError::Corrupt(Corruption::BadMagic));
    }
    let mut header = Reader::new(file);
    header.take(MAGIC.len())?;
    let version = header.u8()?;
    if version != VERSION {
        return Err(LoadError::UnsupportedVersion(version));
    }
    let payload_len = header.u64()?;

    let body_len = file.len() - HEADER_LEN;
    let expected_body_len = payload_len.saturating_add(CHECKSUM_LEN as u64);
    match (body_len as u64).cmp(&expected_body_len) {
        std::cmp::Ordering::Less => return Err(LoadError::Truncated),
        std::cmp::Ordering::Greater => return Err(LoadError::Corrupt(Corruption::TrailingData)),
        std::cmp::Ordering::Equal => {}
    }

    let (checked, stored_checksum) = file.split_at(file.len() - CHECKSUM_LEN);
    let stored_checksum = u32::from_le_bytes(stored_checksum.try_into().unwrap());
    if crc32(checked) != stored_checksum {
        return Err(LoadError::Corrupt(Corruption::ChecksumMismatch));
    }

    // The checksum matched, so any problem from here on means the file was
    // written wrongly rather than damaged; report it all as malformed.
    decode_payload(&checked[HEADER_LEN..]).ok_or(LoadError::Corrupt(Corruption::Malformed))
}

fn decode_payload(payload: &[u8]) -> Option<Vec<Record>> {
    let mut reader = Reader::new(payload);
    let count = reader.u64().ok()?;
    // Don't trust `count` for preallocation; grow as entries actually parse.
    let mut records = Vec::new();
    let mut seen_keys = HashSet::new();
    for _ in 0..count {
        let key = std::str::from_utf8(reader.bytes().ok()?).ok()?.to_owned();
        let value = reader.bytes().ok()?.to_vec();
        let remaining_millis = match reader.u8().ok()? {
            EXPIRY_NEVER => None,
            EXPIRY_TTL => Some(reader.u64().ok()?),
            _ => return None,
        };
        if !seen_keys.insert(key.clone()) {
            return None;
        }
        records.push((key, value, remaining_millis));
    }
    reader.is_empty().then_some(records)
}

fn put_u64(out: &mut Vec<u8>, n: u64) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u64(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// A cursor over a byte slice whose reads fail with [`LoadError::Truncated`]
/// when the slice runs out.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], LoadError> {
        if len > self.rest.len() {
            return Err(LoadError::Truncated);
        }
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

    /// Reads a `u64` length followed by that many bytes.
    fn bytes(&mut self) -> Result<&'a [u8], LoadError> {
        let len = usize::try_from(self.u64()?).map_err(|_| LoadError::Truncated)?;
        self.take(len)
    }
}

/// Computes the CRC-32/IEEE checksum (as used by zip, gzip, and PNG).
fn crc32(data: &[u8]) -> u32 {
    const POLYNOMIAL: u32 = 0xEDB8_8320;
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (POLYNOMIAL & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_file() -> Vec<u8> {
        let records: Vec<(&str, &[u8], Option<u64>)> =
            vec![("a", b"one", None), ("b", b"\x00\xff", Some(1_500))];
        encode(records.into_iter())
    }

    /// Re-encodes `payload` with a valid header and checksum, so tests can
    /// reach the structural checks behind the checksum.
    fn wrap_payload(payload: &[u8]) -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.push(VERSION);
        put_u64(&mut file, payload.len() as u64);
        file.extend_from_slice(payload);
        let checksum = crc32(&file);
        file.extend_from_slice(&checksum.to_le_bytes());
        file
    }

    #[test]
    fn crc32_matches_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn decode_round_trips_encode() {
        let records = decode(&sample_file()).unwrap();
        assert_eq!(
            records,
            vec![
                ("a".to_owned(), b"one".to_vec(), None),
                ("b".to_owned(), b"\x00\xff".to_vec(), Some(1_500)),
            ]
        );
    }

    #[test]
    fn every_proper_prefix_is_truncated() {
        let file = sample_file();
        for len in 0..file.len() {
            assert!(
                matches!(decode(&file[..len]), Err(LoadError::Truncated)),
                "prefix of length {len}"
            );
        }
    }

    #[test]
    fn every_single_bit_flip_is_rejected() {
        let file = sample_file();
        for index in 0..file.len() {
            for bit in 0..8 {
                let mut damaged = file.clone();
                damaged[index] ^= 1 << bit;
                let result = decode(&damaged);
                let ok = match index {
                    0..4 => matches!(result, Err(LoadError::Corrupt(Corruption::BadMagic))),
                    4 => matches!(result, Err(LoadError::UnsupportedVersion(_))),
                    // A damaged length field looks like truncation or extra data.
                    5..HEADER_LEN => matches!(
                        result,
                        Err(LoadError::Truncated | LoadError::Corrupt(Corruption::TrailingData))
                    ),
                    _ => matches!(
                        result,
                        Err(LoadError::Corrupt(Corruption::ChecksumMismatch))
                    ),
                };
                assert!(ok, "byte {index} bit {bit}: {result:?}");
            }
        }
    }

    #[test]
    fn trailing_data_is_corrupt() {
        let mut file = sample_file();
        file.push(0);
        assert!(matches!(
            decode(&file),
            Err(LoadError::Corrupt(Corruption::TrailingData))
        ));
    }

    #[test]
    fn foreign_file_is_bad_magic() {
        assert!(matches!(
            decode(b"hello, world"),
            Err(LoadError::Corrupt(Corruption::BadMagic))
        ));
    }

    #[test]
    fn unknown_version_is_unsupported() {
        let mut file = sample_file();
        file[4] = 2;
        assert!(matches!(
            decode(&file),
            Err(LoadError::UnsupportedVersion(2))
        ));
    }

    #[test]
    fn checksummed_but_invalid_payloads_are_malformed() {
        let mut invalid_utf8_key = Vec::new();
        put_u64(&mut invalid_utf8_key, 1);
        put_bytes(&mut invalid_utf8_key, b"\xff");
        put_bytes(&mut invalid_utf8_key, b"v");
        invalid_utf8_key.push(EXPIRY_NEVER);

        let mut bad_expiry_tag = Vec::new();
        put_u64(&mut bad_expiry_tag, 1);
        put_bytes(&mut bad_expiry_tag, b"k");
        put_bytes(&mut bad_expiry_tag, b"v");
        bad_expiry_tag.push(7);

        let mut duplicate_key = Vec::new();
        put_u64(&mut duplicate_key, 2);
        for _ in 0..2 {
            put_bytes(&mut duplicate_key, b"k");
            put_bytes(&mut duplicate_key, b"v");
            duplicate_key.push(EXPIRY_NEVER);
        }

        let mut count_too_high = Vec::new();
        put_u64(&mut count_too_high, u64::MAX);

        let mut leftover_bytes = Vec::new();
        put_u64(&mut leftover_bytes, 0);
        leftover_bytes.push(0);

        for payload in [
            invalid_utf8_key,
            bad_expiry_tag,
            duplicate_key,
            count_too_high,
            leftover_bytes,
        ] {
            assert!(
                matches!(
                    decode(&wrap_payload(&payload)),
                    Err(LoadError::Corrupt(Corruption::Malformed))
                ),
                "payload {payload:?}"
            );
        }
    }

    #[test]
    fn io_errors_map_not_found_separately() {
        let not_found = io::Error::from(io::ErrorKind::NotFound);
        assert!(matches!(LoadError::from(not_found), LoadError::NotFound));
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(matches!(LoadError::from(denied), LoadError::Io(_)));
    }
}
