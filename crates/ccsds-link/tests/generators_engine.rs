//! Configuration, refusals, reconfiguration, bounds, and round trips of the `AccessGenerator`
//! and the `BitstreamGenerator` on the shared link types (LNK-002, LNK-003, LNK-020, LNK-021,
//! LNK-074, LNK-075, LNK-078, API-052, API-056, API-058).
#![expect(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests fail loudly by design, and many steps are run for their effect on the state"
)]

use ccsds_aos::{BitstreamPointer, ValidBitCount};
use ccsds_core::ErrorKind;
use ccsds_core::field;
use ccsds_core::ids::{MapId, VcId};
use ccsds_link::access::{AccessChannel, AccessField, AccessGenerator, AccessGeneratorConfig};
use ccsds_link::bitstream::{BitstreamGenerator, BitstreamGeneratorConfig};
use ccsds_link::common::Qos;
use ccsds_link::protocol::UslpParams;
use ccsds_testkit::strategies;
use ccsds_testkit::strategies::proptest::prelude::*;
use ccsds_uslp::Upid;

/// Failing cases are saved here and replayed first.
const REGRESSIONS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/proptest-regressions/generators_engine.txt"
);

fn kind<T: core::fmt::Debug>(r: Result<T, ccsds_core::Error>) -> ErrorKind {
    r.unwrap_err().kind()
}

fn named<T: core::fmt::Debug>(
    r: Result<T, ccsds_core::Error>,
) -> (ErrorKind, Option<&'static str>) {
    let e = r.unwrap_err();
    (e.kind(), e.field().map(ccsds_core::FieldId::name))
}

fn uslp_params() -> UslpParams {
    UslpParams::new(Upid::Packets, MapId::<4>::new(2).unwrap(), Qos::Expedited).unwrap()
}

fn uslp_config(field_len: usize) -> AccessGeneratorConfig {
    AccessGeneratorConfig::new(
        AccessChannel::Uslp {
            vc: VcId::<6>::new(2).unwrap(),
            params: uslp_params(),
        },
        field_len,
    )
    .unwrap()
}

#[test]
#[expect(
    clippy::cognitive_complexity,
    reason = "flat configuration validation assertion matrix"
)]
fn an_access_configuration_the_blue_books_forbid_is_refused() {
    // req: LNK-078, LNK-020, API-040
    let invalid = |f| (ErrorKind::InvalidConfig, Some(f));
    let tm = |len| {
        AccessGeneratorConfig::new(
            AccessChannel::Tm {
                vc: VcId::<3>::new(1).unwrap(),
            },
            len,
        )
    };
    assert_eq!(named(tm(0)), invalid(field::FIELD_LEN.name()));
    assert!(tm(1).is_ok());
    // A field above 65 535 octets would queue the length of its SDU modulo 65 536 (LNK-020).
    assert!(tm(65_535).is_ok());
    assert_eq!(named(tm(65_536)), invalid(field::FIELD_LEN.name()));
    let aos = |len| {
        AccessGeneratorConfig::new(
            AccessChannel::Aos {
                vc: VcId::<6>::new(1).unwrap(),
            },
            len,
        )
    };
    assert!(aos(65_535).is_ok());
    assert_eq!(named(aos(70_000)), invalid(field::FIELD_LEN.name()));
    // The header and at least one octet of zone; the zone's last octet needs a pointer value.
    let uslp = |len| {
        AccessGeneratorConfig::new(
            AccessChannel::Uslp {
                vc: VcId::<6>::new(2).unwrap(),
                params: uslp_params(),
            },
            len,
        )
    };
    assert_eq!(named(uslp(3)), invalid(field::FIELD_LEN.name()));
    assert!(uslp(4).is_ok());
    assert!(uslp(3 + 65_535).is_ok());
    assert_eq!(named(uslp(3 + 65_536)), invalid(field::FIELD_LEN.name()));
    // The longest SDU: 1 to 65 535 octets, and exactly the field where one SDU is one field.
    let config = uslp_config(11);
    assert_eq!(config.max_sdu_len(), 8);
    assert_eq!(
        named(config.with_max_sdu_len(0)),
        invalid(field::MAX_SDU_LEN.name())
    );
    assert_eq!(
        named(config.with_max_sdu_len(65_536)),
        invalid(field::MAX_SDU_LEN.name())
    );
    assert_eq!(
        config.with_max_sdu_len(65_535).unwrap().max_sdu_len(),
        65_535
    );
    assert_eq!(config.with_max_sdu_len(40).unwrap().max_sdu_len(), 40);
    let config = tm(12).unwrap();
    assert_eq!(
        named(config.with_max_sdu_len(11)),
        invalid(field::MAX_SDU_LEN.name())
    );
    assert!(config.with_max_sdu_len(12).is_ok());
    assert_eq!(config.with_idle_pattern(0xA5).idle_pattern(), 0xA5);
    assert_eq!((config.vc(), config.field_len()), (1, 12));
    // The queue holds the longest SDU and its length.
    let long = uslp_config(11).with_max_sdu_len(40).unwrap();
    assert_eq!(
        named(AccessGenerator::<41>::new(long)),
        (ErrorKind::CapacityExceeded, Some(field::MAX_SDU_LEN.name()))
    );
    assert!(AccessGenerator::<42>::new(long).is_ok());
    // The in-place head makes the same check (#240).
    assert_eq!(
        named(AccessGenerator::<41>::new_head(long)),
        (ErrorKind::CapacityExceeded, Some(field::MAX_SDU_LEN.name()))
    );
    assert!(AccessGenerator::<42>::new_head(long).is_ok());
    // One instantiation both refuses and accepts, through `new` and through `new_head`.
    let too_long = uslp_config(11).with_max_sdu_len(41).unwrap();
    assert_eq!(
        named(AccessGenerator::<42>::new(too_long)),
        (ErrorKind::CapacityExceeded, Some(field::MAX_SDU_LEN.name()))
    );
    assert_eq!(
        named(AccessGenerator::<42>::new_head(too_long)),
        (ErrorKind::CapacityExceeded, Some(field::MAX_SDU_LEN.name()))
    );
}

fn field_of(f: Option<AccessField>, out: &[u8]) -> Option<Vec<u8>> {
    f.map(|f| f.field.slice(out).unwrap().to_vec())
}

#[test]
fn an_sdu_the_generator_cannot_take_is_refused_and_changes_nothing() {
    // req: LNK-020, LNK-002, API-052, API-058, API-056
    let config = uslp_config(11).with_max_sdu_len(20).unwrap();
    let mut g = AccessGenerator::<40>::new(config).unwrap();
    let mut out = [0; 11];
    let submit = |g: &mut AccessGenerator<40>, n: usize| g.submit_sdu(&vec![7; n]);
    assert_eq!(
        named(submit(&mut g, 0)),
        (ErrorKind::LengthMismatch, Some("sdu_len"))
    );
    assert_eq!(
        named(submit(&mut g, 21)),
        (ErrorKind::OutOfRange, Some("max_sdu_len"))
    );
    submit(&mut g, 20).unwrap();
    // 22 octets are queued; the 18 left take an SDU of 16 and its length, not one of 17.
    assert_eq!(kind(submit(&mut g, 17)), ErrorKind::WouldBlock);
    submit(&mut g, 16).unwrap();
    let s = g.status();
    assert_eq!(
        (s.sdus_in.get(), s.refused.get(), s.would_block.get()),
        (2, 2, 1)
    );
    assert_eq!((s.queue.current(), s.queue.high_water()), (36, 36));
    // A field needs the whole output area.
    let mut short = [0; 10];
    assert_eq!(kind(g.release(&mut short)), ErrorKind::BufferTooSmall);
    assert_eq!(g.status().fields_out.get(), 0);
    // The refusals changed nothing: the first field starts the first SDU.
    let f = g.release(&mut out).unwrap();
    assert_eq!(
        field_of(f, &out).unwrap(),
        [0x20, 0xFF, 0xFF, 7, 7, 7, 7, 7, 7, 7, 7]
    );
    // Reconfigure discards what is left of the first SDU and the second.
    let octets = g.reconfigure(config).unwrap();
    assert_eq!(octets, 12 + 16);
    assert_eq!(g.status().discarded_octets.get(), 28);
    // Even with an empty queue, a short output area is rejected (LNK-075).
    assert_eq!(kind(g.release(&mut short)), ErrorKind::BufferTooSmall);
    assert!(g.release(&mut out).unwrap().is_none());
    assert_eq!(g.reconfigure(config).unwrap(), 0);
    assert_eq!(
        named(g.reconfigure(config.with_max_sdu_len(39).unwrap())),
        (ErrorKind::CapacityExceeded, Some("max_sdu_len"))
    );
    assert_eq!(g.config().field_len(), 11);
}

#[test]
fn the_queue_frees_what_a_release_takes() {
    // req: LNK-020, API-052
    let config = AccessGeneratorConfig::new(
        AccessChannel::Tm {
            vc: VcId::<3>::new(1).unwrap(),
        },
        4,
    )
    .unwrap();
    let mut g = AccessGenerator::<12>::new(config).unwrap();
    let mut short = [0; 3];
    assert_eq!(kind(g.release(&mut short)), ErrorKind::BufferTooSmall);
    let aos_cfg = AccessGeneratorConfig::new(
        AccessChannel::Aos {
            vc: VcId::<6>::new(1).unwrap(),
        },
        4,
    )
    .unwrap();
    let mut ga = AccessGenerator::<12>::new(aos_cfg).unwrap();
    assert_eq!(kind(ga.release(&mut short)), ErrorKind::BufferTooSmall);
    let mut out = [0; 4];
    let sdu = |n: u8| [n; 4];
    g.submit_sdu(&sdu(1)).unwrap();
    g.submit_sdu(&sdu(2)).unwrap();
    assert_eq!(kind(g.submit_sdu(&sdu(3))), ErrorKind::WouldBlock);
    let f = g.release(&mut out).unwrap();
    assert_eq!(field_of(f, &out).unwrap(), sdu(1));
    g.submit_sdu(&sdu(3)).unwrap();
    for n in [2, 3] {
        let f = g.release(&mut out).unwrap();
        assert_eq!(field_of(f, &out).unwrap(), sdu(n));
    }
    assert!(g.release(&mut out).unwrap().is_none());
}

/// Reassembles SDUs from the fields of rules `001` and `010` with the Last Valid Octet Pointer.
fn reassemble(fields: &[Vec<u8>], sdus: &mut Vec<Vec<u8>>, current: &mut Vec<u8>) {
    for f in fields {
        let rule = f[0] >> 5;
        let lvo = u16::from_be_bytes([f[1], f[2]]);
        assert_eq!(rule, if current.is_empty() { 0b001 } else { 0b010 });
        if lvo == 0xFFFF {
            current.extend_from_slice(&f[3..]);
        } else {
            current.extend_from_slice(&f[3..=3 + usize::from(lvo)]);
            sdus.push(core::mem::take(current));
        }
    }
}

proptest! {
    #![proptest_config(strategies::config(128, REGRESSIONS))]

    #[test]
    fn sdus_come_out_of_the_fields_as_they_went_in(
        sdus in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..40), 1..6),
        field_len in 4_usize..20,
    ) {
        // req: LNK-020, LNK-074, LNK-075, VER-023
        let config = uslp_config(field_len).with_max_sdu_len(40).unwrap();
        let mut g = AccessGenerator::<256>::new(config).unwrap();
        let mut out = vec![0_u8; field_len];
        for sdu in &sdus {
            g.submit_sdu(sdu).unwrap();
        }
        let mut fields = Vec::new();
        while let Some(f) = field_of(g.release(out.as_mut_slice()).unwrap(), &out) {
            fields.push(f);
        }
        let (mut got, mut current) = (Vec::new(), Vec::new());
        reassemble(&fields, &mut got, &mut current);
        prop_assert!(current.is_empty());
        prop_assert_eq!(got, sdus);
    }
}

fn bit_config(field_len: usize, idle: u8) -> BitstreamGeneratorConfig {
    BitstreamGeneratorConfig::new(VcId::<6>::new(3).unwrap(), field_len, idle).unwrap()
}

#[test]
fn a_bitstream_configuration_the_blue_books_forbid_is_refused() {
    // req: LNK-078, LNK-021, AOS-018, API-040
    let make = |len| BitstreamGeneratorConfig::new(VcId::<6>::new(3).unwrap(), len, 0);
    for len in [0, 2] {
        assert_eq!(
            named(make(len)),
            (ErrorKind::InvalidConfig, Some("field_len"))
        );
    }
    assert!(make(3).is_ok());
    assert!(make(2 + 2047).is_ok());
    assert_eq!(
        named(make(2 + 2048)),
        (ErrorKind::InvalidConfig, Some("field_len"))
    );
    let c = bit_config(6, 0xFF);
    assert_eq!(
        (c.vc().get(), c.field_len(), c.idle_pattern()),
        (3, 6, 0xFF)
    );
}

#[test]
fn bits_the_generator_cannot_take_are_refused_and_change_nothing() {
    // req: LNK-021, LNK-002, API-052, API-058, API-056
    let mut g = BitstreamGenerator::<2>::new(bit_config(6, 0));
    let mut out = [0; 6];
    let submit = |g: &mut BitstreamGenerator<2>, bits: &[u8], n| g.submit_bits(bits, n);
    assert_eq!(
        named(submit(&mut g, &[0xFF], 0)),
        (ErrorKind::LengthMismatch, Some("sdu_len"))
    );
    assert_eq!(
        named(submit(&mut g, &[0xFF], 9)),
        (ErrorKind::LengthMismatch, Some("sdu_len"))
    );
    submit(&mut g, &[0xFF, 0xFF], 11).unwrap();
    // 11 of 16 bits are queued.
    assert_eq!(kind(submit(&mut g, &[0xFF], 6)), ErrorKind::WouldBlock);
    submit(&mut g, &[0xFF], 5).unwrap();
    let s = g.status();
    assert_eq!(
        (s.submissions.get(), s.refused.get(), s.would_block.get()),
        (2, 2, 1)
    );
    assert_eq!((s.queue.current(), s.queue.high_water()), (2, 2));
    let mut short = [0; 5];
    assert_eq!(kind(g.release(&mut short)), ErrorKind::BufferTooSmall);
    let f = g.release(&mut out).unwrap();
    // 16 bits of a 32-bit zone: the pointer is the last valid bit.
    assert_eq!(
        (f.vc.get(), f.pointer, f.field.len()),
        (
            3,
            BitstreamPointer::ValidBits(ValidBitCount::new(16).unwrap()),
            6
        )
    );
    assert_eq!(out, [0x00, 0x0F, 0xFF, 0xFF, 0x00, 0x00]);
    // An idle B_PDU, then a Reconfigure of nothing queued.
    let f = g.release(&mut out).unwrap();
    assert_eq!(f.pointer, BitstreamPointer::OnlyIdle);
    assert_eq!(g.status().idle_fields.get(), 1);
    assert_eq!(g.reconfigure(bit_config(6, 0)), 0);
    // Bits discarded are counted in whole octets.
    submit(&mut g, &[0xFF, 0xFF], 9).unwrap();
    let octets = g.reconfigure(bit_config(8, 0xAA));
    assert_eq!(octets, 2);
    assert_eq!(g.status().discarded_octets.get(), 2);
    assert_eq!(g.config().field_len(), 8);
}

/// The valid bits of a released `B_PDU`.
fn valid_bits(field: &[u8], pointer: BitstreamPointer) -> Vec<bool> {
    let zone = &field[2..];
    let n = match pointer {
        BitstreamPointer::AllValid => zone.len() * 8,
        BitstreamPointer::OnlyIdle => 0,
        BitstreamPointer::ValidBits(count) => usize::from(count.get()),
    };
    (0..n)
        .map(|i| zone[i / 8] & (0x80 >> (i % 8)) != 0)
        .collect()
}

proptest! {
    #![proptest_config(strategies::config(128, REGRESSIONS))]

    #[test]
    fn bits_come_out_of_the_zones_as_they_went_in(
        chunks in prop::collection::vec((prop::collection::vec(any::<u8>(), 1..4), 1_usize..25), 1..6),
        field_len in 3_usize..8,
    ) {
        // req: LNK-021, LNK-074, LNK-075, VER-023
        let mut g = BitstreamGenerator::<64>::new(bit_config(field_len, 0));
        let mut out = vec![0_u8; field_len];
        let mut sent = Vec::new();
        for (bytes, n) in &chunks {
            let n = (*n).min(bytes.len() * 8);
            g.submit_bits(bytes, n).unwrap();
            sent.extend((0..n).map(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0));
        }
        let mut got = Vec::new();
        while got.len() < sent.len() {
            let f = g.release(out.as_mut_slice()).unwrap();
            got.extend(valid_bits(&out, f.pointer));
        }
        prop_assert_eq!(got, sent);
    }
}

#[test]
fn the_pointer_of_a_field_matches_each_protocols_rules() {
    // req: LNK-020, LNK-021, RS-020, API-001
    let mut out = [0_u8; 16];

    // TM and AOS Access fields carry no pointer.
    let mut tm = AccessGenerator::<16>::new(
        AccessGeneratorConfig::new(
            AccessChannel::Tm {
                vc: VcId::<3>::new(1).unwrap(),
            },
            4,
        )
        .unwrap(),
    )
    .unwrap();
    tm.submit_sdu(&[1, 2, 3, 4]).unwrap();
    let f = tm.release(&mut out).unwrap().unwrap();
    assert!(f.pointer.is_none());

    let mut aos = AccessGenerator::<16>::new(
        AccessGeneratorConfig::new(
            AccessChannel::Aos {
                vc: VcId::<6>::new(1).unwrap(),
            },
            4,
        )
        .unwrap(),
    )
    .unwrap();
    aos.submit_sdu(&[1, 2, 3, 4]).unwrap();
    let f = aos.release(&mut out).unwrap().unwrap();
    assert!(f.pointer.is_none());

    // USLP Access fields carry the raw Last Valid Octet Pointer (732.1 §4.1.4.2.4.5-6).
    let mut uslp =
        AccessGenerator::<32>::new(uslp_config(9).with_max_sdu_len(12).unwrap()).unwrap();
    uslp.submit_sdu(&[7; 12]).unwrap();
    let f1 = uslp.release(&mut out).unwrap().unwrap();
    assert_eq!(f1.pointer, Some(0xFFFF));
    let f2 = uslp.release(&mut out).unwrap().unwrap();
    assert_eq!(f2.pointer, Some(5));

    // Bitstream Data Pointer (732.0 §4.1.4.3.3).
    let mut b = BitstreamGenerator::<8>::new(bit_config(3, 0));
    let f = b.release(&mut out).unwrap();
    assert_eq!(f.pointer, BitstreamPointer::OnlyIdle);
    b.submit_bits(&[0xFF], 8).unwrap();
    let f = b.release(&mut out).unwrap();
    assert_eq!(f.pointer, BitstreamPointer::AllValid);
    b.submit_bits(&[0xE0], 3).unwrap();
    let f = b.release(&mut out).unwrap();
    assert_eq!(
        f.pointer,
        BitstreamPointer::ValidBits(ValidBitCount::new(3).unwrap())
    );
}
