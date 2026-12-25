//! Encoding and decoding of the snapshot file format.
//!
//! All integers are little-endian.
//!
//! ```text
//! file    = magic version body_len body checksum
//! magic   = "KVLITE"                      6 bytes
//! version = u16                           currently 1
//! body_len= u64                           length of `body` in bytes
//! body    = count entry*                  `count` entries
//! count   = u64
//! entry   = key_len key value_len value ttl
//! key_len = u64, key = UTF-8 bytes
//! value_len = u64, value = raw bytes
//! ttl     = 0x00                          never expires
//!         | 0x01 remaining_millis:u64     expires this long after loading
//! checksum= u64                           FNV-1a 64 of every preceding byte
//! ```
//!
//! Lengths are explicit, so keys and values may contain any bytes. The declared
//! `body_len` lets a reader tell a file that ends early (truncated) apart from one whose
//! contents are wrong (corrupt).

use std::collections::HashSet;

/// Identifies kvlite snapshot files.
const MAGIC: &[u8; 6] = b"KVLITE";

/// Format version written by [`encode`]. Bump when the layout changes incompatibly, so
/// older readers report an unsupported version instead of misreading the file.
pub(crate) const VERSION: u16 = 1;

/// Bytes before the body: magic, version, body length.
const HEADER_LEN: usize = MAGIC.len() + 2 + 8;

/// Bytes after the body: the checksum.
const TRAILER_LEN: usize = 8;

/// Smallest possible encoded entry: two empty lengths plus a "never expires" tag. Used
/// to bound the up-front allocation for the declared entry count.
const MIN_ENTRY_LEN: usize = 8 + 8 + 1;

const TTL_NONE: u8 = 0;
const TTL_SOME: u8 = 1;

/// One key with its value and remaining time-to-live in milliseconds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub key: String,
    pub value: Vec<u8>,
    pub ttl_millis: Option<u64>,
}

/// Why a byte sequence could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// The data ends before the length its header declares (or before a full header).
    Truncated { expected: u64, actual: u64 },
    /// The data is not a valid snapshot.
    Corrupt(&'static str),
    /// The data is a snapshot in a format version this build cannot read.
    UnsupportedVersion(u16),
}

/// Encodes `records` as a complete snapshot file.
pub(crate) fn encode<'a>(
    records: impl ExactSizeIterator<Item = (&'a str, &'a [u8], Option<u64>)>,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&[0; 8]); // body length, patched below
    out.extend_from_slice(&len_u64(records.len()).to_le_bytes());
    for (key, value, ttl) in records {
        out.extend_from_slice(&len_u64(key.len()).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(&len_u64(value.len()).to_le_bytes());
        out.extend_from_slice(value);
        match ttl {
            None => out.push(TTL_NONE),
            Some(millis) => {
                out.push(TTL_SOME);
                out.extend_from_slice(&millis.to_le_bytes());
            }
        }
    }
    let body_len = len_u64(out.len() - HEADER_LEN);
    out[HEADER_LEN - 8..HEADER_LEN].copy_from_slice(&body_len.to_le_bytes());
    let checksum = fnv1a(&out);
    out.extend_from_slice(&checksum.to_le_bytes());
    out
}

/// Decodes a complete snapshot file. Keys in the result are unique.
pub(crate) fn decode(data: &[u8]) -> Result<Vec<Record>, DecodeError> {
    let actual = len_u64(data.len());
    if data.len() < HEADER_LEN {
        let prefix = &data[..data.len().min(MAGIC.len())];
        if !MAGIC.starts_with(prefix) {
            return Err(DecodeError::Corrupt("not a kvlite file"));
        }
        return Err(DecodeError::Truncated {
            expected: len_u64(HEADER_LEN + TRAILER_LEN),
            actual,
        });
    }
    let (magic, rest) = data.split_at(MAGIC.len());
    if magic != MAGIC {
        return Err(DecodeError::Corrupt("not a kvlite file"));
    }
    let mut header = Reader { buf: rest };
    let version = u16::from_le_bytes(header.array()?);
    if version != VERSION {
        return Err(DecodeError::UnsupportedVersion(version));
    }
    let body_len = header.u64()?;
    let expected = body_len
        .checked_add(len_u64(HEADER_LEN + TRAILER_LEN))
        .ok_or(DecodeError::Corrupt("declared body length is out of range"))?;
    if actual < expected {
        return Err(DecodeError::Truncated { expected, actual });
    }
    if actual > expected {
        return Err(DecodeError::Corrupt(
            "unexpected data after end of snapshot",
        ));
    }

    // `expected == actual`, so these casts and splits are in range.
    let (covered, checksum) = data.split_at(data.len() - TRAILER_LEN);
    let checksum = u64::from_le_bytes(checksum.try_into().expect("trailer is 8 bytes"));
    if fnv1a(covered) != checksum {
        return Err(DecodeError::Corrupt("checksum mismatch"));
    }

    decode_body(&covered[HEADER_LEN..])
}

fn decode_body(body: &[u8]) -> Result<Vec<Record>, DecodeError> {
    let mut r = Reader { buf: body };
    let count = r.u64()?;
    let max_count = body.len() / MIN_ENTRY_LEN;
    let count = usize::try_from(count)
        .ok()
        .filter(|&c| c <= max_count)
        .ok_or(DecodeError::Corrupt("entry count exceeds body size"))?;
    let mut records = Vec::with_capacity(count);
    let mut seen = HashSet::with_capacity(count);
    for _ in 0..count {
        let key_len = r.u64()?;
        let key = std::str::from_utf8(r.bytes(key_len)?)
            .map_err(|_utf8| DecodeError::Corrupt("key is not valid UTF-8"))?;
        if !seen.insert(key) {
            return Err(DecodeError::Corrupt("duplicate key"));
        }
        let value_len = r.u64()?;
        let value = r.bytes(value_len)?.to_vec();
        let ttl_millis = match r.array::<1>()?[0] {
            TTL_NONE => None,
            TTL_SOME => Some(r.u64()?),
            _ => return Err(DecodeError::Corrupt("invalid expiry tag")),
        };
        records.push(Record {
            key: key.to_owned(),
            value,
            ttl_millis,
        });
    }
    if !r.buf.is_empty() {
        return Err(DecodeError::Corrupt("unexpected data after last entry"));
    }
    Ok(records)
}

/// Reads fields from a region whose length was already validated, so running out of
/// bytes means the content is inconsistent, not that the file was cut short.
struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: u64) -> Result<&'a [u8], DecodeError> {
        let len = usize::try_from(len)
            .ok()
            .filter(|&len| len <= self.buf.len())
            .ok_or(DecodeError::Corrupt("field extends past end of body"))?;
        let (head, tail) = self.buf.split_at(len);
        self.buf = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let bytes = self.bytes(N as u64)?;
        Ok(bytes.try_into().expect("bytes() returned exactly N bytes"))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        self.array().map(u64::from_le_bytes)
    }
}

fn len_u64(len: usize) -> u64 {
    u64::try_from(len).expect("in-memory length fits in u64")
}

/// FNV-1a, 64-bit. Detects accidental corruption; it is not a defence against tampering.
fn fnv1a(data: &[u8]) -> u64 {
    // Offset basis and prime from the FNV specification.
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    data.iter()
        .fold(OFFSET, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(PRIME))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wraps a hand-built body in a valid header and checksum, so body-level validation
    /// can be exercised without tripping the checksum.
    fn frame(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&len_u64(body.len()).to_le_bytes());
        out.extend_from_slice(body);
        let checksum = fnv1a(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    fn entry(key: &[u8], value: &[u8], ttl_tag: u8) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&len_u64(key.len()).to_le_bytes());
        out.extend_from_slice(key);
        out.extend_from_slice(&len_u64(value.len()).to_le_bytes());
        out.extend_from_slice(value);
        out.push(ttl_tag);
        out
    }

    fn body(count: u64, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut out = count.to_le_bytes().to_vec();
        for e in entries {
            out.extend_from_slice(e);
        }
        out
    }

    #[test]
    fn fnv1a_matches_reference_vectors() {
        // Published FNV-1a 64 test vectors.
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn hand_built_body_decodes() {
        let data = frame(&body(1, &[entry(b"k", b"v", TTL_NONE)]));
        let records = decode(&data).unwrap();
        assert_eq!(
            records,
            [Record {
                key: "k".into(),
                value: b"v".to_vec(),
                ttl_millis: None
            }]
        );
    }

    #[test]
    fn invalid_utf8_key_is_corrupt() {
        let data = frame(&body(1, &[entry(&[0xff, 0xfe], b"v", TTL_NONE)]));
        assert_eq!(
            decode(&data),
            Err(DecodeError::Corrupt("key is not valid UTF-8"))
        );
    }

    #[test]
    fn duplicate_key_is_corrupt() {
        let e = entry(b"k", b"v", TTL_NONE);
        let data = frame(&body(2, &[e.clone(), e]));
        assert_eq!(decode(&data), Err(DecodeError::Corrupt("duplicate key")));
    }

    #[test]
    fn unknown_ttl_tag_is_corrupt() {
        let data = frame(&body(1, &[entry(b"k", b"v", 7)]));
        assert_eq!(
            decode(&data),
            Err(DecodeError::Corrupt("invalid expiry tag"))
        );
    }

    #[test]
    fn count_larger_than_entries_is_corrupt() {
        let data = frame(&body(2, &[entry(b"k", b"v", TTL_NONE), vec![0; 3]]));
        assert!(matches!(decode(&data), Err(DecodeError::Corrupt(_))));
    }

    #[test]
    fn huge_count_is_corrupt_without_allocating() {
        let data = frame(&body(u64::MAX, &[]));
        assert_eq!(
            decode(&data),
            Err(DecodeError::Corrupt("entry count exceeds body size"))
        );
    }

    #[test]
    fn extra_bytes_after_entries_are_corrupt() {
        let mut b = body(1, &[entry(b"k", b"v", TTL_NONE)]);
        b.push(0);
        assert_eq!(
            decode(&frame(&b)),
            Err(DecodeError::Corrupt("unexpected data after last entry"))
        );
    }

    #[test]
    fn length_past_end_of_body_is_corrupt() {
        let mut e = entry(b"k", b"v", TTL_NONE);
        e[..8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(
            decode(&frame(&body(1, &[e]))),
            Err(DecodeError::Corrupt("field extends past end of body"))
        );
    }

    #[test]
    fn huge_body_len_is_corrupt() {
        let mut data = frame(&body(0, &[]));
        data[HEADER_LEN - 8..HEADER_LEN].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(decode(&data), Err(DecodeError::Corrupt(_))));
    }
}
