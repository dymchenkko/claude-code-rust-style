//! On-disk snapshot format and its errors.
//!
//! # Format (version 1)
//!
//! All integers are little-endian.
//!
//! ```text
//! header:
//!   magic        7 bytes   b"KVLITE\0"
//!   version      u8        1
//!   payload_len  u64       number of payload bytes that follow the header
//!   checksum     u64       FNV-1a 64 of the payload bytes
//! payload:
//!   count        u64       number of records
//!   record × count:
//!     key_len    u64
//!     key        key_len bytes, UTF-8
//!     value_len  u64
//!     value      value_len bytes, arbitrary
//!     ttl_tag    u8        0 = never expires, 1 = expires
//!     ttl_ms     u64       remaining milliseconds; present only if ttl_tag == 1
//! ```
//!
//! Keys and values are length-prefixed, so any bytes/characters are allowed.
//! The checksum detects accidental corruption; it is not a security measure.

use std::fmt;
use std::io;

const MAGIC: &[u8; 7] = b"KVLITE\0";
const VERSION: u8 = 1;
const HEADER_LEN: usize = MAGIC.len() + 1 + 8 + 8;

/// Why a [`Store::save`](crate::Store::save) or
/// [`Store::load`](crate::Store::load) failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum PersistError {
    /// The file (or, when saving, its parent directory) does not exist.
    NotFound(io::Error),
    /// Any other I/O failure (permissions, disk full, path is a directory, …).
    Io(io::Error),
    /// The file ends before the data it declares. Typically an interrupted
    /// copy or a partially written file.
    Truncated,
    /// The file is not a valid snapshot: wrong magic bytes, checksum
    /// mismatch, trailing garbage, or malformed records.
    Corrupt(String),
    /// The file is a kvlite snapshot written in a format version this build
    /// does not understand.
    UnsupportedVersion(u8),
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(e) => write!(f, "snapshot file not found: {e}"),
            Self::Io(e) => write!(f, "snapshot I/O error: {e}"),
            Self::Truncated => f.write_str("snapshot file is truncated"),
            Self::Corrupt(why) => write!(f, "snapshot file is corrupt: {why}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported snapshot version {v}"),
        }
    }
}

impl std::error::Error for PersistError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NotFound(e) | Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for PersistError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound { Self::NotFound(e) } else { Self::Io(e) }
    }
}

/// One saved key. `ttl_ms` is the *remaining* lifetime, `None` = forever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub key: String,
    pub value: Vec<u8>,
    pub ttl_ms: Option<u64>,
}

pub(crate) fn encode(records: &[Record]) -> Vec<u8> {
    let mut payload = Vec::new();
    put_u64(&mut payload, records.len() as u64);
    for r in records {
        put_u64(&mut payload, r.key.len() as u64);
        payload.extend_from_slice(r.key.as_bytes());
        put_u64(&mut payload, r.value.len() as u64);
        payload.extend_from_slice(&r.value);
        match r.ttl_ms {
            None => payload.push(0),
            Some(ms) => {
                payload.push(1);
                put_u64(&mut payload, ms);
            }
        }
    }

    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    put_u64(&mut out, payload.len() as u64);
    put_u64(&mut out, fnv1a64(&payload));
    out.extend_from_slice(&payload);
    out
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Vec<Record>, PersistError> {
    // Magic: a short file that is a prefix of the magic is truncated;
    // anything else that doesn't match is not our file.
    let n = bytes.len().min(MAGIC.len());
    if bytes[..n] != MAGIC[..n] {
        return Err(corrupt("not a kvlite snapshot (bad magic)"));
    }
    if bytes.len() < HEADER_LEN {
        // Report a bad version even if the rest of the header is cut off.
        if let Some(&v) = bytes.get(MAGIC.len())
            && v != VERSION
        {
            return Err(PersistError::UnsupportedVersion(v));
        }
        return Err(PersistError::Truncated);
    }

    let mut header = Reader::new(&bytes[MAGIC.len()..HEADER_LEN]);
    let version = header.u8()?;
    if version != VERSION {
        return Err(PersistError::UnsupportedVersion(version));
    }
    let payload_len = header.u64()?;
    let checksum = header.u64()?;

    let rest = &bytes[HEADER_LEN..];
    let payload_len = usize::try_from(payload_len).map_err(|_| PersistError::Truncated)?;
    if rest.len() < payload_len {
        return Err(PersistError::Truncated);
    }
    if rest.len() > payload_len {
        return Err(corrupt("trailing bytes after payload"));
    }
    if fnv1a64(rest) != checksum {
        return Err(corrupt("checksum mismatch"));
    }

    // The checksum matched, so from here on any inconsistency means the file
    // was written wrongly (or deliberately crafted), never truncated.
    let mut r = Reader::new(rest);
    let bad = |_| corrupt("malformed payload");
    let count = r.u64().map_err(bad)?;
    let mut records = Vec::new();
    for _ in 0..count {
        let key_len = r.u64().map_err(bad)?;
        let key = r.bytes(key_len).map_err(bad)?;
        let key = std::str::from_utf8(key).map_err(|_| corrupt("key is not valid UTF-8"))?;
        let value_len = r.u64().map_err(bad)?;
        let value = r.bytes(value_len).map_err(bad)?.to_vec();
        let ttl_ms = match r.u8().map_err(bad)? {
            0 => None,
            1 => Some(r.u64().map_err(bad)?),
            t => return Err(corrupt(&format!("unknown ttl tag {t}"))),
        };
        records.push(Record { key: key.to_owned(), value, ttl_ms });
    }
    if !r.is_empty() {
        return Err(corrupt("payload longer than its records"));
    }
    Ok(records)
}

fn corrupt(why: &str) -> PersistError {
    PersistError::Corrupt(why.to_owned())
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn fnv1a64(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Bounds-checked cursor; every read fails with `Truncated` if short.
struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    fn bytes(&mut self, len: u64) -> Result<&'a [u8], PersistError> {
        let len = usize::try_from(len).map_err(|_| PersistError::Truncated)?;
        if len > self.buf.len() {
            return Err(PersistError::Truncated);
        }
        let (head, tail) = self.buf.split_at(len);
        self.buf = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, PersistError> {
        Ok(self.bytes(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, PersistError> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Record> {
        vec![
            Record { key: String::new(), value: Vec::new(), ttl_ms: None },
            Record { key: "héllo\0\n🦀".into(), value: (0..=255).collect(), ttl_ms: Some(10_000) },
            Record { key: "k".into(), value: b"v".to_vec(), ttl_ms: Some(u64::MAX) },
        ]
    }

    #[test]
    fn round_trip() {
        assert_eq!(decode(&encode(&sample())).unwrap(), sample());
        assert_eq!(decode(&encode(&[])).unwrap(), vec![]);
    }

    #[test]
    fn every_truncation_is_reported_as_truncated() {
        let bytes = encode(&sample());
        for len in 0..bytes.len() {
            let err = decode(&bytes[..len]).unwrap_err();
            assert!(matches!(err, PersistError::Truncated), "len {len}: {err:?}");
        }
    }

    #[test]
    fn every_single_byte_flip_is_rejected() {
        let bytes = encode(&sample());
        for i in 0..bytes.len() {
            let mut b = bytes.clone();
            b[i] ^= 0x01;
            assert!(decode(&b).is_err(), "flip at byte {i} was accepted");
        }
    }

    #[test]
    fn payload_flip_is_corrupt() {
        let mut bytes = encode(&sample());
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        assert!(matches!(decode(&bytes), Err(PersistError::Corrupt(_))));
    }

    #[test]
    fn trailing_garbage_is_corrupt() {
        let mut bytes = encode(&sample());
        bytes.push(0);
        assert!(matches!(decode(&bytes), Err(PersistError::Corrupt(_))));
    }

    #[test]
    fn foreign_file_is_corrupt() {
        assert!(matches!(decode(b"hello world, not ours"), Err(PersistError::Corrupt(_))));
        assert!(matches!(decode(b"{"), Err(PersistError::Corrupt(_))));
    }

    #[test]
    fn future_version_is_unsupported() {
        let mut bytes = encode(&sample());
        bytes[MAGIC.len()] = 2;
        assert!(matches!(decode(&bytes), Err(PersistError::UnsupportedVersion(2))));
        assert!(matches!(decode(&bytes[..MAGIC.len() + 1]), Err(PersistError::UnsupportedVersion(2))));
    }

    /// Builds a file with a valid header around a hand-made payload, to
    /// exercise payload validation that the checksum would otherwise mask.
    fn with_header(payload: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.push(VERSION);
        put_u64(&mut out, payload.len() as u64);
        put_u64(&mut out, fnv1a64(payload));
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn malformed_payload_with_valid_checksum_is_corrupt() {
        let mut huge_count = Vec::new();
        put_u64(&mut huge_count, u64::MAX); // claims 2^64 records, has none
        assert!(matches!(decode(&with_header(&huge_count)), Err(PersistError::Corrupt(_))));

        let mut huge_key = Vec::new();
        put_u64(&mut huge_key, 1);
        put_u64(&mut huge_key, u64::MAX); // key length far beyond the file
        assert!(matches!(decode(&with_header(&huge_key)), Err(PersistError::Corrupt(_))));

        let mut bad_utf8 = Vec::new();
        put_u64(&mut bad_utf8, 1);
        put_u64(&mut bad_utf8, 1);
        bad_utf8.push(0xff);
        put_u64(&mut bad_utf8, 0);
        bad_utf8.push(0);
        assert!(matches!(decode(&with_header(&bad_utf8)), Err(PersistError::Corrupt(_))));

        let mut bad_tag = Vec::new();
        put_u64(&mut bad_tag, 1);
        put_u64(&mut bad_tag, 0);
        put_u64(&mut bad_tag, 0);
        bad_tag.push(7);
        assert!(matches!(decode(&with_header(&bad_tag)), Err(PersistError::Corrupt(_))));

        let mut extra = Vec::new();
        put_u64(&mut extra, 0);
        extra.push(0);
        assert!(matches!(decode(&with_header(&extra)), Err(PersistError::Corrupt(_))));
    }
}
