//! Bounded, versioned memory representation. The host owns atomic disk publication.
use core::fmt;
mod mission;
pub use mission::{MAX_MISSION_BYTES, MAX_MISSION_HISTORY_BYTES};
pub(crate) use mission::{Mission, MissionBudget};

pub const SAVE_VERSION: u16 = 17;
/// Existing independently bounded base and ordinary evidence budget.
pub const MAX_SAVE_BYTES: usize = 65_536;
/// Solar history is decoded in fixed-size chunks, separate from the ordinary base budget.
pub const MAX_SOLAR_HISTORY_BYTES: usize = 8 * 1024 * 1024;
/// Six escorts, each with 120 fixed-size anchors, length bytes, tag and offset.
pub const MAX_ESCORT_HISTORY_BYTES: usize = 6 * (120 * 59 + 1) + 8 + 4;
/// Two G11 meters of up to 256 segments each, contacts, loan and settlement.
pub const MAX_ISOLATION_BYTES: usize = 32_800;
/// Bound untrusted files before allocation. Combat has its own allowance so
/// a long engagement cannot take the commander's return or mission space.
pub const MAX_COMBAT_HISTORY_BYTES: usize = 128 * 1024 * 1024;
/// The save budgets are independent. Unused history cannot enlarge the base.
pub const MAX_SAVE_FILE_BYTES: usize = MAX_SAVE_BYTES
    + MAX_SOLAR_HISTORY_BYTES
    + MAX_ESCORT_HISTORY_BYTES
    + MAX_MISSION_HISTORY_BYTES
    + MAX_COMBAT_HISTORY_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    NoCommander,
    TooLarge,
    Truncated,
    UnsupportedVersion,
    UnsupportedMissiles,
    ContentMismatch,
    ChecksumMismatch,
    InvalidEncoding,
    InvalidState(&'static str),
    SequenceExhausted,
}
impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion => write!(
                f,
                "Unsupported commander save format. This build opens format {SAVE_VERSION}."
            ),
            Self::UnsupportedMissiles => {
                f.write_str("Legacy save format cannot represent missile sessions")
            }
            Self::InvalidState(reason) => write!(f, "invalid saved World: {reason}"),
            other => write!(f, "World save refused: {other:?}"),
        }
    }
}
impl std::error::Error for SaveError {}

pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
    pub(crate) missions: MissionBudget,
}
#[derive(Clone)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

macro_rules! number {
    ($write:ident, $read:ident, $ty:ty, $size:expr) => {
        impl Writer {
            pub(crate) fn $write(&mut self, value: $ty) {
                self.bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        impl Reader<'_> {
            pub(crate) fn $read(&mut self) -> Result<$ty, SaveError> {
                Ok(<$ty>::from_le_bytes(self.fixed::<$size>()?))
            }
        }
    };
}
number!(u16, u16, u16, 2);
number!(u32, u32, u32, 4);
number!(u64, u64, u64, 8);
number!(f32, f32, f32, 4);

impl Writer {
    pub(crate) fn new() -> Self {
        Self {
            bytes: Vec::new(),
            missions: MissionBudget::default(),
        }
    }
    pub(crate) fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }
    pub(crate) fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }
    pub(crate) fn option<T>(&mut self, value: Option<&T>, write: impl FnOnce(&mut Self, &T)) {
        self.bool(value.is_some());
        if let Some(value) = value {
            write(self, value);
        }
    }
}
impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    pub(crate) fn fixed<const N: usize>(&mut self) -> Result<[u8; N], SaveError> {
        let end = self.offset.checked_add(N).ok_or(SaveError::TooLarge)?;
        let value = self
            .bytes
            .get(self.offset..end)
            .ok_or(SaveError::Truncated)?;
        self.offset = end;
        value.try_into().map_err(|_| SaveError::InvalidEncoding)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, SaveError> {
        Ok(self.fixed::<1>()?[0])
    }
    pub(crate) fn consumed(&self) -> usize {
        self.offset
    }
    pub(crate) fn subreader(&mut self, length: usize) -> Result<Self, SaveError> {
        let end = self.offset.checked_add(length).ok_or(SaveError::TooLarge)?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or(SaveError::Truncated)?;
        self.offset = end;
        Ok(Self::new(bytes))
    }
    /// Current mission records contain only the declared bytes. Archived
    /// captures must also prove their entire placeholder was zero.
    pub(crate) fn mission_payload(
        &mut self,
        limit: usize,
        padded: bool,
    ) -> Result<Self, SaveError> {
        let used = usize::from(self.u16()?);
        if used > limit {
            return Err(SaveError::TooLarge);
        }
        let payload = self.subreader(used)?;
        if padded && self.subreader(limit - used)?.bytes.iter().any(|&b| b != 0) {
            return Err(SaveError::InvalidEncoding);
        }
        Ok(payload)
    }
    pub(crate) fn bool(&mut self) -> Result<bool, SaveError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(SaveError::InvalidEncoding),
        }
    }
    pub(crate) fn option<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, SaveError>,
    ) -> Result<Option<T>, SaveError> {
        if self.bool()? {
            Ok(Some(read(self)?))
        } else {
            Ok(None)
        }
    }
    pub(crate) fn array<T, const N: usize>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T, SaveError>,
    ) -> Result<[T; N], SaveError> {
        let mut values = Vec::with_capacity(N);
        for _ in 0..N {
            values.push(read(self)?);
        }
        values.try_into().map_err(|_| SaveError::InvalidEncoding)
    }
    pub(crate) fn starts(&self, tag: &[u8]) -> bool {
        self.bytes[self.offset..].starts_with(tag)
    }
    pub(crate) fn finished(&self) -> bool {
        self.offset == self.bytes.len()
    }
}

/// Corruption detection only. This is not authentication against a party rewriting a whole save.
pub(crate) fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}
