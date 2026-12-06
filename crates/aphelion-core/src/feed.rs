//! Feed identifiers.
//!
//! A feed id is deliberately constrained to the character set accepted by
//! `soroban_sdk::Symbol` (`a-z`, `A-Z`, `0-9`, `_`) and to 32 bytes, so that
//! the same identifier can be used as a storage key on chain, a column value
//! in Postgres, and a path segment in the node's HTTP API without escaping.

use core::fmt;
use core::str::FromStr;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Maximum feed id length, matching `soroban_sdk::Symbol`.
pub const FEED_ID_MAX_LEN: usize = 32;

/// Width of a feed id inside a signed message: fixed so the payload layout is
/// constant-size and offsets never depend on the symbol.
pub const FEED_ID_PADDED_LEN: usize = 32;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FeedIdError {
    #[error("feed id must not be empty")]
    Empty,
    #[error("feed id `{0}` exceeds {FEED_ID_MAX_LEN} bytes")]
    TooLong(String),
    #[error("feed id `{0}` contains a character outside [A-Za-z0-9_]")]
    InvalidChar(String),
    #[error("feed id has a zero byte before its last character; the padding must be a suffix")]
    InteriorNul,
}

/// A canonical feed identifier, e.g. `BTC_USD`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FeedId(String);

impl FeedId {
    pub fn new(s: impl Into<String>) -> Result<Self, FeedIdError> {
        let s = s.into();
        if s.is_empty() {
            return Err(FeedIdError::Empty);
        }
        if s.len() > FEED_ID_MAX_LEN {
            return Err(FeedIdError::TooLong(s));
        }
        if !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(FeedIdError::InvalidChar(s));
        }
        Ok(FeedId(s))
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Number of bytes in this feed id. Always in `1..=FEED_ID_MAX_LEN`.
    #[inline]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Fixed-width encoding used inside the signed payload: the ASCII symbol
    /// followed by zero padding out to [`FEED_ID_PADDED_LEN`].
    pub fn to_padded_bytes(&self) -> [u8; FEED_ID_PADDED_LEN] {
        let mut out = [0u8; FEED_ID_PADDED_LEN];
        out[..self.0.len()].copy_from_slice(self.0.as_bytes());
        out
    }

    /// The inverse of [`Self::to_padded_bytes`].
    ///
    /// Strict about the padding, and deliberately so. The padding must be a
    /// suffix: `BTC\0USD` is rejected rather than read as `BTC`. Two distinct
    /// byte strings that decode to one feed id would mean a signature over one
    /// of them could be presented as a signature over the other, and the byte
    /// string is what the signature actually covers. Every other rule
    /// [`Self::new`] enforces applies here too, so nothing decodes to a feed id
    /// that could not have been constructed.
    pub fn from_padded_bytes(raw: &[u8; FEED_ID_PADDED_LEN]) -> Result<Self, FeedIdError> {
        let end = raw
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(FEED_ID_PADDED_LEN);
        if raw[end..].iter().any(|&b| b != 0) {
            return Err(FeedIdError::InteriorNul);
        }

        let symbol = &raw[..end];
        // Checked before the UTF-8 conversion so that a non-ASCII byte is
        // reported as the character problem it is rather than as an encoding
        // error, and so the conversion below cannot fail.
        if !symbol
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            return Err(FeedIdError::InvalidChar(
                String::from_utf8_lossy(symbol).into_owned(),
            ));
        }

        FeedId::new(core::str::from_utf8(symbol).expect("checked ASCII above"))
    }
}

impl FromStr for FeedId {
    type Err = FeedIdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        FeedId::new(s)
    }
}

impl fmt::Display for FeedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for FeedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FeedId({})", self.0)
    }
}

impl Serialize for FeedId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for FeedId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        FeedId::new(s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_symbol_safe_ids() {
        assert!(FeedId::new("BTC_USD").is_ok());
        assert!(FeedId::new("XLM").is_ok());
    }

    #[test]
    fn len_matches_the_string_length() {
        assert_eq!(FeedId::new("BTC_USD").unwrap().len(), 7);
        assert_eq!(FeedId::new("X").unwrap().len(), 1);
    }

    #[test]
    fn rejects_ids_soroban_symbol_would_reject() {
        assert!(FeedId::new("BTC/USD").is_err());
        assert!(FeedId::new("BTC-USD").is_err());
        assert!(FeedId::new("").is_err());
        assert!(FeedId::new("x".repeat(33)).is_err());
    }

    #[test]
    fn padding_is_right_aligned_with_zeros() {
        let padded = FeedId::new("BTC").unwrap().to_padded_bytes();
        assert_eq!(&padded[..3], b"BTC");
        assert!(padded[3..].iter().all(|&b| b == 0));
    }
}
