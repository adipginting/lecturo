//! RFC 9562 version 7 UUIDs.
//!
//! Pinned by `spec/fixtures/uuidv7.json`.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// A 16-byte UUIDv7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UuidV7([u8; 16]);

impl UuidV7 {
    /// Build a UUIDv7 from a Unix millisecond timestamp and 10 random bytes.
    ///
    /// The 48-bit big-endian timestamp occupies bytes 0..6. Bytes 6..16 take
    /// the random bytes, with version nibble `7` in byte 6 and the RFC variant
    /// `10xx` in byte 8.
    pub fn from_parts(unix_millis: u64, random10: [u8; 10]) -> Self {
        let mut bytes = [0u8; 16];
        let millis = unix_millis & 0x0000_ffff_ffff_ffff;
        let timestamp = millis.to_be_bytes();
        bytes[0] = timestamp[2];
        bytes[1] = timestamp[3];
        bytes[2] = timestamp[4];
        bytes[3] = timestamp[5];
        bytes[4] = timestamp[6];
        bytes[5] = timestamp[7];
        bytes[6..16].copy_from_slice(&random10);
        bytes[6] = (bytes[6] & 0x0f) | 0x70;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Self(bytes)
    }

    /// Generate a UUIDv7 for the current time with operating-system randomness.
    pub fn generate() -> Self {
        Self::try_generate().expect("operating system randomness is unavailable")
    }

    /// Fallible form of [`UuidV7::generate`].
    pub fn try_generate() -> Result<Self, getrandom::Error> {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        let mut random10 = [0u8; 10];
        getrandom::getrandom(&mut random10)?;
        Ok(Self::from_parts(millis, random10))
    }

    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// The 48-bit Unix millisecond timestamp.
    pub fn timestamp_millis(&self) -> u64 {
        let mut timestamp = [0u8; 8];
        timestamp[2..8].copy_from_slice(&self.0[0..6]);
        u64::from_be_bytes(timestamp)
    }
}

impl fmt::Display for UuidV7 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = &self.0;
        write!(
            formatter,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            bytes[0], bytes[1], bytes[2], bytes[3],
            bytes[4], bytes[5],
            bytes[6], bytes[7],
            bytes[8], bytes[9],
            bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        )
    }
}

/// Deterministic UUIDv7 from a millisecond timestamp and 10 random bytes.
pub fn uuid_v7_from_parts(unix_millis: u64, random10: [u8; 10]) -> UuidV7 {
    UuidV7::from_parts(unix_millis, random10)
}

/// Random UUIDv7 for the current time.
pub fn new_uuid_v7() -> UuidV7 {
    UuidV7::generate()
}
