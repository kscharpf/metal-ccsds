//! A decoded frame checked against the configured channels (732.0-B-5 §4.3.5.4, §4.3.6.3;
//! AOS-010, AOS-016, API-016).

use ccsds_core::{Check, Checked, Error, ErrorKind, Rejection};

use crate::config::{VcConfig, VcTable};
use crate::field;
use crate::view::AosFrame;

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
