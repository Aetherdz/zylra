//! Streaming file checksums (SHA-256, SHA-1, MD5).
//!
//! Large downloads are hashed in fixed-size chunks, so memory use stays flat
//! no matter how big the file is. MD5 is implemented locally per RFC 1321 to
//! avoid pulling in another crate solely for a legacy digest.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::errors::raise;

const READ_BUFFER: usize = 64 * 1024;

/// Supported checksum algorithms, serialized as lowercase keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha1,
    Md5,
}

impl ChecksumAlgorithm {
    /// Uppercase label used in user-facing mismatch messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sha256 => "SHA-256",
            Self::Sha1 => "SHA-1",
            Self::Md5 => "MD5",
        }
    }

    /// Parses a setting value. Empty, `auto` and `any` mean "infer from the
    /// digest length"; anything else must name a supported algorithm.
    pub fn parse(raw: &str) -> Result<Option<Self>, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "auto" | "any" => Ok(None),
            "sha256" | "sha-256" => Ok(Some(Self::Sha256)),
            "sha1" | "sha-1" => Ok(Some(Self::Sha1)),
            "md5" => Ok(Some(Self::Md5)),
            _ => Err(raise(
                "checksum.invalid",
                format!("unknown checksum algorithm: {}", trimmed),
            )),
        }
    }
}

/// A parsed expected checksum: algorithm plus lowercase hex digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedChecksum {
    pub algorithm: ChecksumAlgorithm,
    pub digest: String,
}

/// Parses an expected digest and optional algorithm hint.
///
/// The hint is validated first even when no digest is supplied. An empty
/// digest returns `Ok(None)`; otherwise the digest must be ASCII hex with a
/// length matching a supported algorithm, and a non-auto hint must agree with
/// that inferred algorithm.
pub fn parse_expected(raw: &str, hint: &str) -> Result<Option<ExpectedChecksum>, String> {
    let hinted = ChecksumAlgorithm::parse(hint)?;

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let lower = trimmed.to_ascii_lowercase();
    if !lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(raise(
            "checksum.invalid",
            "checksum must contain only hexadecimal digits",
        ));
    }

    let inferred = match lower.len() {
        64 => ChecksumAlgorithm::Sha256,
        40 => ChecksumAlgorithm::Sha1,
        32 => ChecksumAlgorithm::Md5,
        other => {
            return Err(raise(
                "checksum.invalid",
                format!(
                    "checksum length {other} does not match SHA-256 (64), SHA-1 (40) or MD5 (32)"
                ),
            ))
        }
    };

    if let Some(hinted) = hinted {
        if hinted != inferred {
            return Err(raise(
                "checksum.invalid",
                format!(
                    "checksum length matches {}, but {} was selected",
                    inferred.label(),
                    hinted.label()
                ),
            ));
        }
    }

    Ok(Some(ExpectedChecksum {
        algorithm: inferred,
        digest: lower,
    }))
}

/// Hashes `bytes` and returns the lowercase hex digest (tests and fixtures;
/// production paths stream files through [`hash_file`]).
#[cfg(test)]
pub fn hash_bytes(algorithm: ChecksumAlgorithm, bytes: &[u8]) -> String {
    match algorithm {
        ChecksumAlgorithm::Sha256 => {
            let mut hasher = Sha256::new();
            hasher.update(bytes);
            hex_lower(&hasher.finalize())
        }
        ChecksumAlgorithm::Sha1 => {
            let mut hasher = Sha1::new();
            hasher.update(bytes);
            hex_lower(&hasher.finalize())
        }
        ChecksumAlgorithm::Md5 => {
            let mut hasher = Md5::new();
            hasher.update(bytes);
            hex_lower(&hasher.finalize())
        }
    }
}

/// Streams `path` through the selected algorithm and returns lowercase hex.
pub fn hash_file(path: &Path, algorithm: ChecksumAlgorithm) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("cannot read file for checksum: {error}"))?;
    let mut buffer = [0u8; READ_BUFFER];

    match algorithm {
        ChecksumAlgorithm::Sha256 => {
            let mut hasher = Sha256::new();
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| format!("cannot read file for checksum: {error}"))?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
            Ok(hex_lower(&hasher.finalize()))
        }
        ChecksumAlgorithm::Sha1 => {
            let mut hasher = Sha1::new();
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| format!("cannot read file for checksum: {error}"))?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
            Ok(hex_lower(&hasher.finalize()))
        }
        ChecksumAlgorithm::Md5 => {
            let mut hasher = Md5::new();
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| format!("cannot read file for checksum: {error}"))?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
            Ok(hex_lower(&hasher.finalize()))
        }
    }
}

/// Verifies `path` against `expected`, returning the lowercase hex digest on
/// match or a tagged `checksum.mismatch` error.
pub fn verify_file(path: &Path, expected: &ExpectedChecksum) -> Result<String, String> {
    let actual = hash_file(path, expected.algorithm)?;
    if actual.eq_ignore_ascii_case(expected.digest.trim()) {
        Ok(actual)
    } else {
        Err(raise(
            "checksum.mismatch",
            format!(
                "expected {} {}, got {}",
                expected.algorithm.label(),
                expected.digest,
                actual
            ),
        ))
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

// ---------------------------------------------------------------------------
// MD5 (RFC 1321), std-only streaming implementation
// ---------------------------------------------------------------------------

const MD5_SHIFTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, //
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, //
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, //
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

struct Md5 {
    state: [u32; 4],
    buffer: [u8; 64],
    buffered: usize,
    total: u64,
}

impl Md5 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            buffer: [0; 64],
            buffered: 0,
            total: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);

        if self.buffered > 0 {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                md5_compress(&mut self.state, &block);
                self.buffered = 0;
            }
        }

        while data.len() >= 64 {
            let block: [u8; 64] = data[..64].try_into().expect("slice is 64 bytes");
            md5_compress(&mut self.state, &block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 16] {
        let bit_len = self.total.wrapping_mul(8);

        self.buffer[self.buffered] = 0x80;
        self.buffered += 1;

        if self.buffered > 56 {
            for byte in &mut self.buffer[self.buffered..] {
                *byte = 0;
            }
            let block = self.buffer;
            md5_compress(&mut self.state, &block);
            self.buffered = 0;
        }

        for byte in &mut self.buffer[self.buffered..56] {
            *byte = 0;
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_le_bytes());
        let block = self.buffer;
        md5_compress(&mut self.state, &block);

        let mut out = [0u8; 16];
        for (chunk, word) in out.chunks_exact_mut(4).zip(self.state.iter()) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        out
    }
}

fn md5_compress(state: &mut [u32; 4], block: &[u8; 64]) {
    let mut m = [0u32; 16];
    for (word, chunk) in m.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }

    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];

    for i in 0..64 {
        let (f, g) = match i {
            0..=15 => ((b & c) | (!b & d), i),
            16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let temp = d;
        d = c;
        c = b;
        let sum = a.wrapping_add(f).wrapping_add(MD5_K[i]).wrapping_add(m[g]);
        b = b.wrapping_add(sum.rotate_left(MD5_SHIFTS[i]));
        a = temp;
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(tag: &str, bytes: &[u8]) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "zylra-checksum-{tag}-{}-{nanos}.bin",
            std::process::id()
        ));
        fs::write(&path, bytes).expect("write temp file");
        path
    }

    #[test]
    fn md5_rfc1321_vectors() {
        let vectors = [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("a", "0cc175b9c0f1b6a831c399e269772661"),
            ("abc", "900150983cd24fb0d6963f7d28e17f72"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (
                "abcdefghijklmnopqrstuvwxyz",
                "c3fcd3d76192e4007dfb496cca67e13b",
            ),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ];
        for (input, expected) in vectors {
            assert_eq!(
                hash_bytes(ChecksumAlgorithm::Md5, input.as_bytes()),
                expected
            );
        }
    }

    #[test]
    fn sha_vectors() {
        assert_eq!(
            hash_bytes(ChecksumAlgorithm::Sha1, b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hash_bytes(ChecksumAlgorithm::Sha256, b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn algorithm_parse_keys_case_insensitive() {
        assert_eq!(ChecksumAlgorithm::Sha256.label(), "SHA-256");
        assert_eq!(ChecksumAlgorithm::Sha1.label(), "SHA-1");
        assert_eq!(ChecksumAlgorithm::Md5.label(), "MD5");
        assert_eq!(
            ChecksumAlgorithm::parse("  SHA-256 ").unwrap(),
            Some(ChecksumAlgorithm::Sha256)
        );
        assert_eq!(
            ChecksumAlgorithm::parse("sha1").unwrap(),
            Some(ChecksumAlgorithm::Sha1)
        );
        assert_eq!(
            ChecksumAlgorithm::parse("SHA-1").unwrap(),
            Some(ChecksumAlgorithm::Sha1)
        );
        assert_eq!(
            ChecksumAlgorithm::parse("MD5").unwrap(),
            Some(ChecksumAlgorithm::Md5)
        );
        assert_eq!(ChecksumAlgorithm::parse("").unwrap(), None);
        assert_eq!(ChecksumAlgorithm::parse("auto").unwrap(), None);
        assert_eq!(ChecksumAlgorithm::parse("ANY").unwrap(), None);
        let err = ChecksumAlgorithm::parse("sha512").unwrap_err();
        assert!(err.starts_with("checksum.invalid: "), "{err}");
    }

    #[test]
    fn parse_expected_infers_lengths_and_normalizes() {
        let sha256 = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let parsed = parse_expected(sha256, "auto").unwrap().unwrap();
        assert_eq!(parsed.algorithm, ChecksumAlgorithm::Sha256);
        assert_eq!(parsed.digest, sha256.to_ascii_lowercase());

        let sha1 = "A9993E364706816ABA3E25717850C26C9CD0D89D";
        let parsed = parse_expected(&format!("  {sha1}  "), "").unwrap().unwrap();
        assert_eq!(parsed.algorithm, ChecksumAlgorithm::Sha1);
        assert_eq!(parsed.digest, sha1.to_ascii_lowercase());

        let md5 = "900150983CD24FB0D6963F7D28E17F72";
        let parsed = parse_expected(md5, "any").unwrap().unwrap();
        assert_eq!(parsed.algorithm, ChecksumAlgorithm::Md5);
        assert_eq!(parsed.digest, md5.to_ascii_lowercase());

        // Matching explicit hints are accepted.
        let parsed = parse_expected(md5, "MD5").unwrap().unwrap();
        assert_eq!(parsed.algorithm, ChecksumAlgorithm::Md5);
    }

    #[test]
    fn parse_expected_rejects_bad_input() {
        // Hint mismatch.
        let err = parse_expected("900150983cd24fb0d6963f7d28e17f72", "sha256").unwrap_err();
        assert!(err.starts_with("checksum.invalid: "), "{err}");

        // Invalid hint is an error even with an empty digest.
        let err = parse_expected("", "sha512").unwrap_err();
        assert!(err.starts_with("checksum.invalid: "), "{err}");

        // Bad lengths.
        for bad in ["abc", "aa", &"a".repeat(63), &"a".repeat(65)] {
            let err = parse_expected(bad, "").unwrap_err();
            assert!(err.starts_with("checksum.invalid: "), "{bad}: {err}");
        }

        // Non-hex, including internal whitespace and control characters.
        for bad in [
            "z".repeat(64),
            format!("{} {}", "a".repeat(32), "b".repeat(32)),
            format!("{}\n{}", "a".repeat(32), "b".repeat(32)),
            format!("{}\t{}", "a".repeat(16), "b".repeat(16)),
        ] {
            let err = parse_expected(&bad, "auto").unwrap_err();
            assert!(err.starts_with("checksum.invalid: "), "{bad:?}: {err}");
        }
    }

    #[test]
    fn parse_expected_empty_returns_none() {
        assert_eq!(parse_expected("", "").unwrap(), None);
        assert_eq!(parse_expected("   \n\t", "auto").unwrap(), None);
        assert_eq!(parse_expected("", "sha256").unwrap(), None);
    }

    #[test]
    fn verify_file_match_and_mismatch() {
        let path = temp_file("verify", b"hello zylra");
        let expected = ExpectedChecksum {
            algorithm: ChecksumAlgorithm::Sha256,
            digest: hash_bytes(ChecksumAlgorithm::Sha256, b"hello zylra"),
        };
        let actual = verify_file(&path, &expected).unwrap();
        assert_eq!(actual, expected.digest);

        let wrong = ExpectedChecksum {
            algorithm: ChecksumAlgorithm::Sha256,
            digest: "0".repeat(64),
        };
        let err = verify_file(&path, &wrong).unwrap_err();
        assert!(err.starts_with("checksum.mismatch: "), "{err}");
        assert!(err.contains("SHA-256"), "{err}");
        assert!(err.contains(&"0".repeat(64)), "{err}");
        assert!(err.contains(&actual), "{err}");

        let _ = fs::remove_file(path);
    }

    #[test]
    fn hash_file_missing_returns_plain_error() {
        let path = std::env::temp_dir().join(format!(
            "zylra-checksum-missing-{}-{}.bin",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let err = hash_file(&path, ChecksumAlgorithm::Md5).unwrap_err();
        assert!(err.starts_with("cannot read file for checksum: "), "{err}");
        assert!(crate::errors::parse(&err).is_none(), "{err}");
    }

    #[test]
    fn large_file_streaming_matches_bytes_for_all_algorithms() {
        // >64 KiB so multiple read/hash blocks are exercised, with an awkward
        // length that is not a multiple of 64 bytes.
        let mut data = Vec::with_capacity(150_000);
        for i in 0..150_003u32 {
            data.push((i.wrapping_mul(31) ^ (i >> 3)) as u8);
        }
        let path = temp_file("large", &data);
        for algorithm in [
            ChecksumAlgorithm::Sha256,
            ChecksumAlgorithm::Sha1,
            ChecksumAlgorithm::Md5,
        ] {
            let from_bytes = hash_bytes(algorithm, &data);
            let from_file = hash_file(&path, algorithm).unwrap();
            assert_eq!(from_file, from_bytes, "{algorithm:?}");
        }
        let _ = fs::remove_file(path);
    }
}
