//! Managed parameters of the Space Packet Protocol (133.0 §5.2 Table 5-1; SPP-005, SPP-006,
//! GEN-060, RS-012).
//!
//! The per-APID secondary header contents are not kept here: the caller looks them up and
//! passes a [`SecondaryHeaderLayout`](crate::secondary::SecondaryHeaderLayout) to
//! [`SpacePacket::split`](crate::view::SpacePacket::split) (OI-30).

use ccsds_core::{Error, ErrorDetail, ErrorKind, Result};

use crate::field;
use crate::header::{MAX_PACKET_LEN, MIN_PACKET_LEN, PacketFields, invalid, len_u64};

/// The managed parameter Maximum Packet Length (133.0 Table 5-1, SPP-006).
///
/// Immutable after construction (GEN-061):
/// ```compile_fail
/// use ccsds_spp::SppConfig;
/// let mut cfg = SppConfig::DEFAULT;
/// cfg.max_packet_len = 0;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SppConfig {
    max_packet_len: usize,
}

impl Default for SppConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl SppConfig {
    /// The largest packet 133.0 allows, 65 542 octets (133.0 §4.1.2.2, SPP-006).
    pub const DEFAULT: Self = Self {
        max_packet_len: MAX_PACKET_LEN,
    };

    /// A configuration with packets of at most `max_packet_len` octets (SPP-006, GEN-060).
    ///
    /// # Errors
    /// `InvalidConfig` (`max_packet_len`) outside 7–65 542 (133.0 §4.1.2.2).
    pub const fn new(max_packet_len: usize) -> Result<Self> {
        if max_packet_len < MIN_PACKET_LEN || max_packet_len > MAX_PACKET_LEN {
            return Err(Error::new(ErrorKind::InvalidConfig).with_field(field::MAX_PACKET_LEN));
        }
        Ok(Self { max_packet_len })
    }

    /// Maximum Packet Length in octets (133.0 §5.2 Table 5-1, SPP-006).
    #[must_use]
    pub const fn max_packet_len(&self) -> usize {
        self.max_packet_len
    }

    /// The length `total` as a [`PacketLen`] proof, or `OutOfRange` (`packet_len`) if a packet
    /// of `total` octets is longer than the maximum (SPP-006, RS-020).
    pub(crate) fn check_len(self, total: usize) -> Result<PacketLen> {
        if total > self.max_packet_len {
            return Err(Error::out_of_range(
                field::PACKET_LEN,
                len_u64(self.max_packet_len),
                len_u64(total),
            ));
        }
        Ok(PacketLen(total))
    }
}

/// A total packet length that [`SppConfig::check_len`] accepted (SPP-006, RS-020). Only that
/// function builds one, so code that takes it need not compare against the maximum again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) struct PacketLen(usize);

impl PacketLen {
    /// The checked length in octets.
    pub(crate) const fn get(self) -> usize {
        self.0
    }
}

/// A Packet Data Field length that [`check_parts`] accepted: non-empty, and without a secondary
/// header for an Idle Packet (SPP-005, RS-020). Only `check_parts` builds one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) struct CheckedParts {
    data_len: usize,
}

impl CheckedParts {
    /// The checked Packet Data Field length in octets (secondary header plus user data).
    pub(crate) const fn data_len(self) -> usize {
        self.data_len
    }
}

/// The 133.0 checks on a packet's parts that need no configuration (SPP-005); the proof carries
/// the checked data field length.
pub(crate) const fn check_parts(
    fields: PacketFields,
    secondary_len: usize,
    data_len: usize,
) -> Result<CheckedParts> {
    if data_len == 0 {
        return Err(
            invalid(field::DATA_FIELD).with_detail(ErrorDetail::Expected {
                expected: 1,
                found: 0,
            }),
        );
    }
    if fields.apid.is_idle() && secondary_len != 0 {
        return Err(invalid(field::SECONDARY_HEADER_FLAG));
    }
    Ok(CheckedParts { data_len })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::SppConfig;
    use crate::field;
    use crate::header::{PacketFields, PacketType, SequenceFlags};
    use crate::writer::encode;
    use ccsds_core::ids::{Apid, SeqCount};
    use ccsds_core::{ErrorDetail, ErrorKind};

    fn fields(apid: u16) -> PacketFields {
        PacketFields {
            packet_type: PacketType::Telemetry,
            apid: Apid::new(apid).unwrap(),
            sequence_flags: SequenceFlags::Unsegmented,
            sequence_count: SeqCount::default(),
        }
    }

    #[test]
    fn max_packet_len_is_range_checked() {
        // req: SPP-006, GEN-060
        assert_eq!(SppConfig::default(), SppConfig::DEFAULT);
        assert_eq!(SppConfig::DEFAULT.max_packet_len(), 65_542);
        assert_eq!(SppConfig::new(7).unwrap().max_packet_len(), 7);
        for bad in [0, 6, 65_543] {
            let e = SppConfig::new(bad).unwrap_err();
            assert_eq!(
                (e.kind(), e.field()),
                (ErrorKind::InvalidConfig, Some(field::MAX_PACKET_LEN))
            );
        }
    }

    #[test]
    fn packets_are_checked() {
        // req: SPP-005, SPP-006, SPP-004
        let cfg = SppConfig::new(10).unwrap();
        let mut out = [0_u8; 16];
        assert_eq!(encode(&cfg, fields(1), &[1], &[2, 3, 4], &mut out), Ok(10));
        let e = encode(&cfg, fields(1), &[], &[], &mut out).unwrap_err();
        assert_eq!(
            (e.kind(), e.field()),
            (ErrorKind::InvalidField, Some(field::DATA_FIELD))
        );
        assert_eq!(
            e.detail(),
            ErrorDetail::Expected {
                expected: 1,
                found: 0
            }
        );
        let e = encode(&cfg, fields(0x7FF), &[1], &[], &mut out).unwrap_err();
        assert_eq!(e.field(), Some(field::SECONDARY_HEADER_FLAG));
        assert_eq!(encode(&cfg, fields(0x7FF), &[], &[0], &mut out), Ok(7));
        let e = encode(&cfg, fields(1), &[], &[0; 5], &mut out).unwrap_err();
        assert_eq!(
            (e.kind(), e.detail()),
            (
                ErrorKind::OutOfRange,
                ErrorDetail::Expected {
                    expected: 10,
                    found: 11
                }
            )
        );
    }
}
