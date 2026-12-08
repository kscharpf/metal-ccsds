//! Arbitrary bytes into `ccsds-sdls` Security Header decoding, round-trip encoding, and AAD
//! masking (VER-022, GEN-020, API-070, API-071).
#![no_main]

// req: VER-022, GEN-020, API-070, API-071

use ccsds_core::ids::{MapId, SpacecraftId, VcId};
use ccsds_core::security::{FrameCtx, SecuredFields};
use ccsds_sdls::header::decode_spi;
use ccsds_sdls::{
    HeaderFormat, IvLen, MAX_AAD_LEN, SecurityHeaderView, SnLen, build_aad, encode_header,
};
use libfuzzer_sys::arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);
    let Ok(iv_raw) = u.int_in_range(0_u8..=32) else {
        return;
    };
    let Ok(sn_raw) = u.int_in_range(0_u8..=8) else {
        return;
    };
    let Ok(proto) = u.int_in_range(0_u8..=3) else {
        return;
    };
    let Ok(hdr_start) = u.int_in_range(0_usize..=16) else {
        return;
    };
    let rest = u.take_rest();

    let _ = decode_spi(rest);

    if let (Ok(iv), Ok(sn)) = (IvLen::new(iv_raw), SnLen::new(sn_raw)) {
        let fmt = HeaderFormat::new(iv, sn);
        if let Ok(view) = SecurityHeaderView::decode(rest, fmt) {
            let mut reencoded = vec![0_u8; fmt.total_len()];
            let n = encode_header(fmt, view.spi(), view.iv(), view.sn(), &mut reencoded).unwrap();
            assert_eq!(&reencoded[..n], rest);
        }

        let ctx = match proto {
            0 => FrameCtx::Tm {
                scid: SpacecraftId::<10>::new(1).unwrap(),
                vcid: VcId::<3>::new(1).unwrap(),
            },
            1 => FrameCtx::Tc {
                scid: SpacecraftId::<10>::new(1).unwrap(),
                vcid: VcId::<6>::new(1).unwrap(),
                map_id: Some(MapId::<6>::new(1).unwrap()),
            },
            2 => FrameCtx::Aos {
                scid: SpacecraftId::<10>::new(1).unwrap(),
                vcid: VcId::<6>::new(1).unwrap(),
            },
            _ => FrameCtx::Uslp {
                scid: SpacecraftId::<16>::new(1).unwrap(),
                vcid: VcId::<6>::new(1).unwrap(),
                map_id: Some(MapId::<4>::new(1).unwrap()),
            },
        };
        let fields = SecuredFields::adjacent(hdr_start, fmt.total_len(), 0, 0);
        let mut aad = [0_u8; MAX_AAD_LEN];
        if let Ok(n) = build_aad(&ctx, rest, &fields, fmt, &mut aad) {
            assert_eq!(n, fields.data().start);
        }
    }
});
