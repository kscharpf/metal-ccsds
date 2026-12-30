//! Arbitrary inputs and round-trip properties for CCSDS 131.0-B-6 TM Reed-Solomon
//! (255,223)/(255,239) and basic rate-1/2 K=7 convolutional coding
//! (VER-022, SYNC-029…SYNC-035, GEN-020).
#![no_main]

// req: VER-022, SYNC-029, SYNC-030, SYNC-031, SYNC-032, SYNC-033, SYNC-034, SYNC-035, GEN-020

use ccsds_core::ErrorKind;
use ccsds_sync::{
    ConvolutionalEncoder, InterleaveDepth, RsCapability, RsConfig, conv_decode_terminated,
    conv_encode, conv_encode_terminated, rs_decode, rs_encode,
};
use libfuzzer_sys::arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;

const DEPTHS: [InterleaveDepth; 6] = [
    InterleaveDepth::I1,
    InterleaveDepth::I2,
    InterleaveDepth::I3,
    InterleaveDepth::I4,
    InterleaveDepth::I5,
    InterleaveDepth::I8,
];

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);

    // 1. Reed-Solomon (255,223) / (255,239) with interleaving and virtual fill.
    let Ok(cap_bit) = u.arbitrary::<bool>() else {
        return;
    };
    let cap = if cap_bit {
        RsCapability::E16
    } else {
        RsCapability::E8
    };
    let Ok(depth_idx) = u.int_in_range(0..=5_usize) else {
        return;
    };
    let depth = DEPTHS[depth_idx];
    let max_q = cap.data_len() - 1;
    let Ok(q) = u.int_in_range(0..=max_q) else {
        return;
    };
    let cfg = RsConfig::new(cap, depth, q).unwrap();

    // Number of symbol errors to inject into codeword 0 (0..=E).
    let Ok(n_errs) = u.int_in_range(0..=cap.e()) else {
        return;
    };
    let Ok(err_seed) = u.arbitrary::<u16>() else {
        return;
    };
    let Ok(conv_flip_bit) = u.arbitrary::<u16>() else {
        return;
    };
    let rest = u.take_rest();

    // Build an info block of exact `cfg.info_len()` from `rest`.
    let info_len = cfg.info_len();
    let cb_len = cfg.codeblock_len();
    let mut info = vec![0_u8; info_len];
    if !rest.is_empty() {
        for (dst, &src) in info.iter_mut().zip(rest.iter().cycle()) {
            *dst = src;
        }
    }

    let mut cb = vec![0_u8; cb_len];
    assert_eq!(rs_encode(cfg, &info, cb.as_mut_slice()), Ok(cb_len));

    // Clean decode recovers exact info with 0 corrected symbols.
    let mut decoded = vec![0xAA_u8; info_len];
    let clean = rs_decode(cfg, &cb, decoded.as_mut_slice()).unwrap();
    assert_eq!(clean.info_len(), info_len);
    assert_eq!(clean.corrected_symbols(), 0);
    assert_eq!(decoded, info);

    // Inject `n_errs` distinct non-zero symbol errors into codeword 0 (`j * I`).
    let cw_tx_len = 255 - q;
    let actual_errs = n_errs.min(cw_tx_len);
    let mut corrupted = cb.clone();
    let step = depth.get();
    for k in 0..actual_errs {
        let j = (usize::from(err_seed) + k) % cw_tx_len;
        let idx = j * step;
        let mask = u8::try_from((k % 255) + 1).unwrap();
        corrupted[idx] ^= mask;
    }
    let rec = rs_decode(cfg, &corrupted, decoded.as_mut_slice()).unwrap();
    assert_eq!(rec.info_len(), info_len);
    assert_eq!(rec.corrected_symbols(), actual_errs);
    assert_eq!(decoded, info);

    // BufferTooSmall leaves output untouched.
    if info_len > 1 {
        let mut short = vec![0xBB_u8; info_len - 1];
        let err = rs_decode(cfg, &cb, short.as_mut_slice()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::BufferTooSmall);
        assert!(short.iter().all(|&b| b == 0xBB));
    }

    // Arbitrary raw codeblock (with `rest` overlaid) never panics on decode.
    if !rest.is_empty() {
        let mut arbitrary_cb = cb;
        for (dst, &src) in arbitrary_cb.iter_mut().zip(rest.iter()) {
            *dst ^= src;
        }
        let _ = rs_decode(cfg, &arbitrary_cb, decoded.as_mut_slice());
    }

    // 2. Basic rate-1/2 K=7 convolutional encode & terminated Viterbi decode.
    let msg_len = rest.len().min(128);
    let msg = &rest[..msg_len];

    // Streaming encoder agrees with one-shot `conv_encode`.
    let mut raw_a = vec![0_u8; msg_len * 2];
    let mut raw_b = vec![0_u8; msg_len * 2];
    let mut enc = ConvolutionalEncoder::new();
    assert_eq!(
        enc.encode_octets(msg, raw_a.as_mut_slice()),
        Ok(msg_len * 2)
    );
    assert_eq!(conv_encode(msg, raw_b.as_mut_slice()), Ok(msg_len * 2));
    assert_eq!(raw_a, raw_b);

    // Terminated encode -> decode round-trip (clean and with 1 channel bit flip).
    let term_len = (msg_len + 1) * 2;
    let mut sym = vec![0_u8; term_len];
    assert_eq!(
        conv_encode_terminated(msg, sym.as_mut_slice()),
        Ok(term_len)
    );
    let mut viterbi_out = vec![0xDD_u8; msg_len];
    assert_eq!(
        conv_decode_terminated(&sym, viterbi_out.as_mut_slice()),
        Ok(msg_len)
    );
    assert_eq!(viterbi_out, msg);

    // Single isolated channel bit flip is always corrected (d_free = 10 >= 3).
    let total_sym_bits = term_len * 8;
    let flip_pos = usize::from(conv_flip_bit) % total_sym_bits;
    sym[flip_pos / 8] ^= 1_u8 << (7 - (flip_pos % 8));
    assert_eq!(
        conv_decode_terminated(&sym, viterbi_out.as_mut_slice()),
        Ok(msg_len)
    );
    assert_eq!(viterbi_out, msg);

    // Arbitrary raw bytes into `conv_decode_terminated` never panic.
    let arb_sym = &rest[..rest.len().min(258)];
    let mut arb_out = vec![0xEE_u8; arb_sym.len() / 2];
    match conv_decode_terminated(arb_sym, arb_out.as_mut_slice()) {
        Ok(n) => assert_eq!(n, (arb_sym.len() / 2).saturating_sub(1)),
        Err(e) => {
            if arb_sym.len() < 2 {
                assert_eq!(e.kind(), ErrorKind::Incomplete);
            } else if !arb_sym.len().is_multiple_of(2) {
                assert_eq!(e.kind(), ErrorKind::LengthMismatch);
            }
        }
    }
});
