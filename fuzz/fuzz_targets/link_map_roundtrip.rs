//! The `MapSegmenter` into the `MapReassembler` (VER-022, LNK-040…LNK-042, LNK-070…LNK-072,
//! LNK-074, API-057): the packets, SDUs, and octets of a TC (Segment Headers) or a USLP VC
//! (SDUs, blocked packets, an octet stream), cut into FDUs of the length the input chooses, come
//! out of a reassembler as they went in, in order, with no event. Neither engine reports an
//! error for a scenario the harness built.
#![no_main]

// req: VER-022, VER-023, LNK-040, LNK-041, LNK-042, LNK-070, LNK-071, LNK-072, LNK-074, API-057

use ccsds_core::ids::{MapId, VcId};
use ccsds_core::time::{Duration, Instant};
use ccsds_link::common::Qos;
use ccsds_link::extractor::PacketRun;
use ccsds_link::reassembler::{
    FduIn, MapReassembler, MapReassemblerConfig, ReassemblerActions, ReassemblerChannel,
    ReassemblerMap, ReassemblerOutput, TcReassemblerParams,
};
use ccsds_link::segmenter::{
    Framing, MapEntry, MapSegmenter, MapSegmenterConfig, SegmenterChannel, SegmenterService,
    TcSegmenterParams, UslpSegmenterParams,
};
use ccsds_uslp::{Upid, VcfCountLen};
use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;

/// The physical channel of a TC VC: the longest frame the standard allows.
fn tc_physical(fecf: bool) -> ccsds_tc::PhysicalChannelConfig {
    ccsds_tc::PhysicalChannelConfig::new(1024, fecf).unwrap()
}

/// The segmenter's parameters of a variable-length USLP VC with the VCF Count Lengths `sc` and
/// `exp`.
fn uslp_params(sc: VcfCountLen, exp: VcfCountLen) -> UslpSegmenterParams {
    let mut vc = ccsds_uslp::VcParams::new(ccsds_uslp::TransferFrameType::Variable);
    vc.vcf_count_len_sequence = sc;
    vc.vcf_count_len_expedited = exp;
    UslpSegmenterParams::new(vc).unwrap()
}

const T0: Instant = Instant::from_micros(0);
const MAX_SDU: usize = 60;
const Q: usize = 1024;
const AREA: usize = 256;

const fn vc() -> VcId<6> {
    VcId::<6>::new(1).unwrap()
}

/// A Space Packet of `total` octets (7 to 60), or an Encapsulation Packet of 3 to 6 octets.
fn packet(total: usize, fill: u8) -> Vec<u8> {
    if total >= 7 {
        let mut p = vec![0x00, 0x01, 0xC0, 0x00];
        p.extend_from_slice(&u16::try_from(total - 7).unwrap().to_be_bytes());
        p.resize(total, fill);
        p
    } else {
        let mut p = vec![0xFD, u8::try_from(total).unwrap()];
        p.resize(total, fill);
        p
    }
}

/// What was put in for each MAP.
#[derive(Debug, Clone)]
enum Item {
    Sdu(u8, Vec<u8>),
    Packet(u8, Vec<u8>),
}

const fn qos_of(bit: bool) -> Qos {
    if bit {
        Qos::Expedited
    } else {
        Qos::SequenceControlled
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Delivered {
    sdus: Vec<(u8, Vec<u8>)>,
    packets: Vec<(u8, Vec<u8>)>,
    stream: Vec<u8>,
    events: usize,
}

fn collect(actions: &ReassemblerActions, area: &[u8], d: &mut Delivered) {
    for o in actions.iter() {
        match *o {
            ReassemblerOutput::Sdu { map, sdu, .. } => {
                d.sdus.push((map, sdu.slice(area).unwrap().to_vec()));
            }
            ReassemblerOutput::Packets { map, run, .. } => {
                for p in PacketRun::new(run, area).unwrap() {
                    d.packets.push((map, p.to_vec()));
                }
            }
            ReassemblerOutput::StreamData { data, .. } => {
                d.stream.extend_from_slice(data.slice(area).unwrap());
            }
            ReassemblerOutput::Event { .. } => d.events += 1,
        }
    }
}

fn expected(items: &[Item]) -> Delivered {
    let mut d = Delivered::default();
    for i in items {
        match i {
            Item::Sdu(m, data) => d.sdus.push((*m, data.clone())),
            Item::Packet(m, p) => d.packets.push((*m, p.clone())),
        }
    }
    d
}

/// Up to `max` octets of the input, at least one.
fn octets(u: &mut Unstructured<'_>, max: usize) -> Result<Vec<u8>> {
    let n = u.int_in_range(1..=max)?.min(u.len());
    if n == 0 {
        return Err(libfuzzer_sys::arbitrary::Error::NotEnoughData);
    }
    Ok(u.bytes(n)?.to_vec())
}

fn qos_bits(u: &mut Unstructured<'_>) -> Result<Vec<bool>> {
    (0..u.int_in_range(1..=8)?).map(|_| u.arbitrary()).collect()
}

fn tc_trip(u: &mut Unstructured<'_>) -> Result<()> {
    let fdu_len = u.int_in_range(2..=41)?;
    let mut items = Vec::new();
    for _ in 0..u.int_in_range(1..=14)? {
        if u.arbitrary()? {
            let m = if u.arbitrary()? { 1 } else { 3 };
            items.push(Item::Sdu(m, octets(u, MAX_SDU)?));
        } else {
            let n = u.int_in_range(3..=MAX_SDU)?;
            items.push(Item::Packet(2, packet(n, u.arbitrary()?)));
        }
    }
    let qos_bits = qos_bits(u)?;
    let map = |id: u8| MapEntry::tc(MapId::<6>::new(id).unwrap(), SegmenterService::Any);
    let maps = [
        map(1).with_segmentation(MAX_SDU).unwrap(),
        map(2).with_segmentation(MAX_SDU).unwrap().with_blocking(),
        map(3).with_segmentation(MAX_SDU).unwrap(),
    ];
    let config = MapSegmenterConfig::<4>::new(
        vc(),
        SegmenterChannel::Tc(TcSegmenterParams::with_segment_header(tc_physical(false))),
        fdu_len,
        &maps,
    )
    .unwrap();
    let mut seg = MapSegmenter::<4, Q>::new(config).unwrap();
    let mut area = vec![0_u8; AREA];
    for i in &items {
        match i {
            Item::Sdu(m, d) => seg.submit_sdu(*m, d).unwrap(),
            Item::Packet(m, p) => seg.submit_packet(*m, p).unwrap(),
        }
    }
    let rmaps = [
        ReassemblerMap::sdu(vc(), 1, MAX_SDU).unwrap(),
        ReassemblerMap::packets(vc(), 2, MAX_SDU).unwrap(),
        ReassemblerMap::sdu(vc(), 3, MAX_SDU).unwrap(),
    ];
    let rconfig = MapReassemblerConfig::<4>::new(
        ReassemblerChannel::Tc(TcReassemblerParams::with_segment_header()),
        &rmaps,
    )
    .unwrap();
    let mut reas = MapReassembler::<4, MAX_SDU>::new(rconfig).unwrap();
    let mut delivered = Delivered::default();
    let mut bits = qos_bits.iter().copied().cycle();
    let mut qos = qos_of(false);
    let mut fresh = true;
    // bound: every FDU takes octets off the queue, which ends; the count stops a defect.
    for _ in 0..10_000 {
        if fresh {
            qos = qos_of(bits.next().unwrap());
        }
        let Some(f) = seg.next_fdu(1, qos, T0, area.as_mut_slice()).unwrap() else {
            break;
        };
        fresh = matches!(f.framing, Framing::Whole | Framing::Last);
        let data = f.fdu.slice(&area).unwrap().to_vec();
        let mut out = vec![0_u8; AREA];
        let fdu = FduIn {
            vc: vc(),
            map: 0,
            gap: false,
            data: &data,
        };
        let r = reas.push(fdu, out.as_mut_slice()).unwrap();
        collect(&r, &out, &mut delivered);
    }
    let want = expected(&items);
    assert_eq!(delivered.events, 0);
    assert_eq!(delivered.sdus, want.sdus);
    assert_eq!(delivered.packets, want.packets);
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "one straight run of the segmenter into the reassembler for the three services"
)]
fn uslp_trip(u: &mut Unstructured<'_>) -> Result<()> {
    let fdu_len = u.int_in_range(2..=41)?;
    let mut items: Vec<(Option<Item>, Vec<u8>)> = Vec::new();
    for _ in 0..u.int_in_range(1..=14)? {
        match u.int_in_range(0..=2)? {
            0 => items.push((Some(Item::Sdu(2, octets(u, MAX_SDU)?)), Vec::new())),
            1 => {
                let n = u.int_in_range(3..=MAX_SDU)?;
                items.push((Some(Item::Packet(1, packet(n, u.arbitrary()?))), Vec::new()));
            }
            _ => items.push((None, octets(u, 30)?)),
        }
    }
    let qos_bits = qos_bits(u)?;
    let map = |id: u8, service, upid: u8| {
        MapEntry::uslp(
            MapId::<4>::new(id).unwrap(),
            service,
            Upid::from_bits(upid).unwrap(),
        )
    };
    let two = VcfCountLen::new(2).unwrap();
    let maps = [
        map(1, SegmenterService::Packets, 0)
            .with_segmentation(MAX_SDU)
            .unwrap()
            .with_blocking(),
        map(2, SegmenterService::Sdu, 5)
            .with_segmentation(MAX_SDU)
            .unwrap(),
        map(
            3,
            SegmenterService::OctetStream {
                release_deadline: Duration::from_micros(100),
            },
            4,
        ),
    ];
    let config = MapSegmenterConfig::<4>::new(
        vc(),
        SegmenterChannel::Uslp(uslp_params(two, two)),
        fdu_len,
        &maps,
    )
    .unwrap();
    let mut seg = MapSegmenter::<4, Q>::new(config).unwrap();
    let mut area = vec![0_u8; AREA];
    let mut sent = Vec::new();
    for (item, stream) in &items {
        match item {
            Some(Item::Sdu(m, d)) => {
                sent.push(item.clone().unwrap());
                seg.submit_sdu(*m, d).unwrap();
            }
            Some(Item::Packet(m, p)) => {
                sent.push(item.clone().unwrap());
                seg.submit_packet(*m, p).unwrap();
            }
            None => seg.submit_octets(3, stream, T0).unwrap(),
        }
    }
    let rmaps = [
        ReassemblerMap::packets(vc(), 1, MAX_SDU).unwrap(),
        ReassemblerMap::sdu(vc(), 2, MAX_SDU).unwrap(),
        ReassemblerMap::octet_stream(vc(), 3),
    ];
    let rconfig = MapReassemblerConfig::<4>::new(ReassemblerChannel::Uslp, &rmaps).unwrap();
    let mut reas = MapReassembler::<4, MAX_SDU>::new(rconfig).unwrap();
    let mut delivered = Delivered::default();
    let mut bits = qos_bits.iter().copied().cycle();
    let mut qos = qos_of(false);
    let mut fresh = true;
    let mut now = 0_u64;
    // bound: every FDU takes octets off the queue; a step with nothing to give and no deadline
    // ends the loop; the count stops a defect.
    for _ in 0..10_000 {
        if fresh {
            qos = qos_of(bits.next().unwrap());
        }
        let at = Instant::from_micros(now);
        let Some(f) = seg.next_fdu(1, qos, at, area.as_mut_slice()).unwrap() else {
            if let Some(due) = seg.next_deadline() {
                now = due.as_micros();
                seg.timeout(Instant::from_micros(now));
                continue;
            }
            break;
        };
        fresh = matches!(f.framing, Framing::Whole | Framing::Last | Framing::Stream);
        let data = f.fdu.slice(&area).unwrap().to_vec();
        let mut out = vec![0_u8; AREA];
        let fdu = FduIn {
            vc: vc(),
            map: f.map.unwrap(),
            gap: false,
            data: &data,
        };
        let r = reas.push(fdu, out.as_mut_slice()).unwrap();
        collect(&r, &out, &mut delivered);
    }
    let mut want = expected(&sent);
    want.stream = items.iter().flat_map(|(_, s)| s.clone()).collect();
    assert_eq!(delivered.events, 0);
    assert_eq!(delivered.sdus, want.sdus);
    assert_eq!(delivered.packets, want.packets);
    assert_eq!(delivered.stream, want.stream);
    Ok(())
}

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);
    // An input too short for a scenario is skipped.
    let _ = match u.arbitrary() {
        Ok(true) => tc_trip(&mut u),
        Ok(false) => uslp_trip(&mut u),
        Err(e) => Err(e),
    };
});
