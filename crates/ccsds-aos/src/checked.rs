//! A decoded frame checked against the configured channels (732.0-B-5 §4.3.5.4, §4.3.6.3;
//! AOS-010, AOS-016, API-016).

use ccsds_core::{Check, Checked, Error, ErrorKind, Lenient, Rejection};

use crate::anomaly::AosAnomaly;
use crate::config::{VcConfig, VcTable};
use crate::field;
use crate::view::AosFrame;

/// Decodes `frame` in strict mode against `channels` and checks that its channel is configured
/// (732.0 §4.3.5.4, §4.3.6.3; AOS-010, AOS-016, API-016, API-030).
///
/// Equivalent to `AosFrame::decode(frame, &channels.physical(), channels)?.check(channels)`.
///
/// # Errors
/// Any error from [`AosFrame::decode`] or [`AosFrame::check`].
pub fn check_frame<'a, const N: usize>(
    frame: &'a [u8],
    channels: &VcTable<N>,
) -> ccsds_core::Result<Checked<AosFrame<'a>>> {
    AosFrame::decode(frame, &channels.physical(), channels)?
        .check(channels)
        .map_err(Error::from)
}

/// Decodes `frame` in lenient mode against `channels` and checks that its channel is configured
/// (732.0 §4.3.5.4, §4.3.6.3; AOS-010, AOS-016, API-016, API-030, API-032).
///
/// Equivalent to
/// `AosFrame::decode_lenient(frame, &channels.physical(), channels)?.try_map(|f| f.check(channels))`.
///
/// # Errors
/// Any error from [`AosFrame::decode_lenient`] or [`AosFrame::check`].
pub fn check_frame_lenient<'a, const N: usize>(
    frame: &'a [u8],
    channels: &VcTable<N>,
) -> ccsds_core::Result<Lenient<Checked<AosFrame<'a>>, AosAnomaly>> {
    AosFrame::decode_lenient(frame, &channels.physical(), channels)?
        .try_map(|f| f.check(channels).map_err(Error::from))
}

impl AosFrame<'_> {
    /// Rejects a frame whose channel the table it was decoded with did not hold (732.0
    /// §4.3.5.4, §4.3.6.3; AOS-010, AOS-016, API-016, RS-023).
    ///
    /// Delegates to [`Check::check`] over the table's slots with static dispatch (no `dyn`).
    ///
    /// # Errors
    /// `UnknownChannel` (`spacecraft_id`) for a Spacecraft ID that is not valid on the physical
    /// channel, and (`vc_id`) for a VCID of a valid Spacecraft ID that is not configured.
    pub fn check<const N: usize>(self, table: &VcTable<N>) -> Result<Checked<Self>, Rejection<()>> {
        Check::check(self, &table.vcs[..])
    }
}

/// Rejects a frame whose channel the lookup it was decoded with did not hold (732.0
/// §4.3.5.4, §4.3.6.3; AOS-010, AOS-016, API-016, RS-023): `frame.check(&table)` returns the
/// others as an `ccsds_core::Checked<AosFrame>`, which dereferences to the frame. Holding one
/// is the proof that the frame's Spacecraft ID (an OID frame) or Spacecraft ID and VCID were
/// configured, so the data field, OCF, and SDLS fields were read as the channel says. `vcs`
/// must be the lookup the frame was decoded with.
///
/// The decoder reads such a frame as opaque octets with no OCF and no SDLS fields so that an
/// engine can count it; the Blue Book discards it.
///
/// # Errors
/// `UnknownChannel` (`spacecraft_id`) for a Spacecraft ID that is not valid on the physical
/// channel, and (`vc_id`) for a VCID of a valid Spacecraft ID that is not configured.
impl Check for AosFrame<'_> {
    type Reason = ();
    type Lookup = [Option<VcConfig>];

    fn verify(&self, vcs: &Self::Lookup) -> Result<(), Rejection<()>> {
        let header = self.header();
        let (scid, vcid) = (header.spacecraft_id(), header.vc_id());
        let unknown = if header.is_oid() {
            (!vcs.iter().flatten().any(|v| v.spacecraft_id() == scid))
                .then_some(field::SPACECRAFT_ID)
        } else {
            let has_vc = vcs
                .iter()
                .flatten()
                .any(|v| v.spacecraft_id() == scid && v.vc_id() == vcid);
            (!has_vc).then(|| {
                if vcs.iter().flatten().any(|v| v.spacecraft_id() == scid) {
                    field::VC_ID
                } else {
                    field::SPACECRAFT_ID
                }
            })
        };
        match unknown {
            Some(field) => Err(Error::new(ErrorKind::UnknownChannel)
                .with_field(field)
                .into()),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use ccsds_core::ErrorKind;
    use ccsds_core::ids::{SpacecraftId, VcId};

    use super::{check_frame, check_frame_lenient};
    use crate::anomaly::AosAnomaly;
    use crate::config::{AosEdition, DataFieldContent, PhysicalChannelConfig, VcConfig, VcTable};

    #[test]
    fn check_frame_runs_strict_and_lenient_in_one_call() {
        // req: AOS-010, AOS-016, API-016, API-030, API-032
        let scid = SpacecraftId::<10>::new(0x15).unwrap();
        let vcid = VcId::<6>::new(1).unwrap();
        let pc =
            PhysicalChannelConfig::new(16, false, 0, false, AosEdition::Issue4Compatible).unwrap();
        let vc = VcConfig::new(scid, vcid, DataFieldContent::Mpdu).unwrap();
        let table = VcTable::<1>::new(pc, &[vc]).unwrap();

        // Issue 4 frame: version 01, SCID 0x15, VCID 1, signaling 0x00, M_PDU header 0x0000.
        let mut bytes = [0_u8; 16];
        bytes[0] = 0x40 | (0x15 >> 2);
        bytes[1] = ((0x15 & 0x03) << 6) | 1;
        let checked = check_frame(&bytes, &table).unwrap();
        assert_eq!(checked.vc_id(), vcid);

        // Set Issue 4 reserved spare bits in Primary Header (bits 42–43): strict rejects, lenient flags.
        bytes[5] = 0x30;
        assert!(check_frame(&bytes, &table).is_err());
        let lenient = check_frame_lenient(&bytes, &table).unwrap();
        assert!(lenient.anomalies().contains(AosAnomaly::Issue4SpareSet));
        assert_eq!(lenient.vc_id(), vcid);

        // Unconfigured VCID fails in both strict and lenient modes; bad length fails lenient decode.
        assert_eq!(
            check_frame_lenient(&bytes[..4], &table).unwrap_err().kind(),
            ErrorKind::LengthMismatch
        );
        bytes[5] = 0x00;
        bytes[1] = ((0x15 & 0x03) << 6) | 2;
        assert_eq!(
            check_frame(&bytes, &table).unwrap_err().kind(),
            ErrorKind::UnknownChannel
        );
        assert_eq!(
            check_frame_lenient(&bytes, &table).unwrap_err().kind(),
            ErrorKind::UnknownChannel
        );
    }
}
