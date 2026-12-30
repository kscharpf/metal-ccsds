//! Arbitrary inputs and round-trip properties for CCSDS 231.0-B-4 TC BCH(63,56), CLTU, and
//! TC 255-bit pseudo-randomizer (VER-022, SYNC-021…SYNC-028, GEN-020).
#![no_main]

// req: VER-022, SYNC-021, SYNC-022, SYNC-023, SYNC-024, SYNC-025, SYNC-026, SYNC-027, SYNC-028, GEN-020

use ccsds_core::ErrorKind;
use ccsds_sync::{
    BCH_CODEWORD_LEN, BCH_INFO_LEN, BchDecodeMode, CLTU_FILL_OCTET, CLTU_START_LEN,
    CLTU_TAIL_SEQUENCE, CltuConfig, CltuRandomize, RandomizerSequence, StartSeqErrors, bch_decode,
    bch_encode, bch_syndrome, cltu_decode, cltu_encode, cltu_encoded_len, randomize,
};
use libfuzzer_sys::arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;

const fn flip_bit(buf: &mut [u8], bit: usize) {
    buf[bit / 8] ^= 1_u8 << (7 - (bit % 8));
}

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);

    // 1. BCH(63,56) round-trip, 1-bit SEC correction, filler-bit insensitivity, 2-bit rejection.
    let Ok(info) = u.arbitrary::<[u8; BCH_INFO_LEN]>() else {
        return;
    };
    let cw = bch_encode(info);
    assert_eq!(cw[7] & 1, 0);
    assert_eq!(bch_syndrome(cw), 0);
    let ted = bch_decode(cw, BchDecodeMode::ErrorDetecting).unwrap();
    assert_eq!(*ted.info(), info);
    assert_eq!(ted.corrected_errors(), 0);
    let sec = bch_decode(cw, BchDecodeMode::ErrorCorrecting).unwrap();
    assert_eq!(*sec.info(), info);
    assert_eq!(sec.corrected_errors(), 0);

    // Filler bit F0 is ignored on decode.
    let mut cw_f0 = cw;
    cw_f0[7] ^= 1;
    assert_eq!(
        *bch_decode(cw_f0, BchDecodeMode::ErrorDetecting)
            .unwrap()
            .info(),
        info
    );
    assert_eq!(
        *bch_decode(cw_f0, BchDecodeMode::ErrorCorrecting)
            .unwrap()
            .info(),
        info
    );

    // Single-bit flip in 0..63 is rejected by TED and corrected by SEC.
    let Ok(bit1) = u.int_in_range(0..=62_usize) else {
        return;
    };
    let mut cw1 = cw;
    flip_bit(&mut cw1, bit1);
    assert_eq!(
        bch_decode(cw1, BchDecodeMode::ErrorDetecting)
            .unwrap_err()
            .kind(),
        ErrorKind::Malformed
    );
    let dec1 = bch_decode(cw1, BchDecodeMode::ErrorCorrecting).unwrap();
    assert_eq!(*dec1.info(), info);
    assert_eq!(dec1.corrected_errors(), 1);

    // Double-bit flip in 0..63 is rejected by both TED and SEC.
    let Ok(delta) = u.int_in_range(1..=62_usize) else {
        return;
    };
    let bit2 = (bit1 + delta) % 63;
    let mut cw2 = cw1;
    flip_bit(&mut cw2, bit2);
    assert_eq!(
        bch_decode(cw2, BchDecodeMode::ErrorDetecting)
            .unwrap_err()
            .kind(),
        ErrorKind::Malformed
    );
    assert_eq!(
        bch_decode(cw2, BchDecodeMode::ErrorCorrecting)
            .unwrap_err()
            .kind(),
        ErrorKind::Malformed
    );

    // Arbitrary 8-octet codeword never panics.
    if let Ok(raw_cw) = u.arbitrary::<[u8; BCH_CODEWORD_LEN]>() {
        let _ = bch_syndrome(raw_cw);
        let _ = bch_decode(raw_cw, BchDecodeMode::ErrorDetecting);
        let _ = bch_decode(raw_cw, BchDecodeMode::ErrorCorrecting);
    }

    // Tail sequence is always uncorrectable.
    assert_eq!(
        bch_decode(CLTU_TAIL_SEQUENCE, BchDecodeMode::ErrorCorrecting)
            .unwrap_err()
            .kind(),
        ErrorKind::Malformed
    );

    // 2. CLTU configuration & encode/decode round-trip.
    let Ok(mode_bit) = u.arbitrary::<bool>() else {
        return;
    };
    let Ok(start_bit) = u.arbitrary::<bool>() else {
        return;
    };
    let Ok(rand_bit) = u.arbitrary::<bool>() else {
        return;
    };
    let mode = if mode_bit {
        BchDecodeMode::ErrorCorrecting
    } else {
        BchDecodeMode::ErrorDetecting
    };
    let start_errors = if mode_bit && start_bit {
        StartSeqErrors::One
    } else {
        StartSeqErrors::Zero
    };
    let rand_mode = if rand_bit {
        CltuRandomize::Enabled
    } else {
        CltuRandomize::Disabled
    };
    let cfg = CltuConfig::new(mode, start_errors, rand_mode).unwrap();

    let Ok(start_flip) = u.int_in_range(0..=15_usize) else {
        return;
    };
    let Ok(cw_flip) = u.int_in_range(0..=62_usize) else {
        return;
    };
    let rest = u.take_rest();

    // TC randomizer involution on arbitrary buffer.
    let mut rbuf = rest.to_vec();
    randomize(RandomizerSequence::Tc, &mut rbuf);
    randomize(RandomizerSequence::Tc, &mut rbuf);
    assert_eq!(rbuf, rest);

    // Arbitrary bytes into cltu_decode never panic and preserve `out` on BufferTooSmall.
    let mut dec_buf = vec![0xA5_u8; rest.len().saturating_add(16)];
    let _ = cltu_decode(cfg, rest, dec_buf.as_mut_slice());

    // Round-trip non-empty payload (capped to keep fuzz throughput high).
    let payload_len = rest.len().min(256);
    if payload_len > 0 {
        let payload = &rest[..payload_len];
        let encoded_len = cltu_encoded_len(payload_len).unwrap();
        let mut cltu = vec![0xCC_u8; encoded_len];

        // BufferTooSmall leaves output untouched.
        if encoded_len > 1 {
            let mut short = vec![0xCC_u8; encoded_len - 1];
            let err = cltu_encode(cfg, payload, short.as_mut_slice()).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::BufferTooSmall);
            assert!(short.iter().all(|&b| b == 0xCC));
        }

        let written = cltu_encode(cfg, payload, cltu.as_mut_slice()).unwrap();
        assert_eq!(written, encoded_len);

        // Optionally inject 1-bit Start Sequence error and 1-bit codeword error when configured.
        let mut expected_start_errs = 0_u8;
        if matches!(start_errors, StartSeqErrors::One) {
            flip_bit(&mut cltu[..CLTU_START_LEN], start_flip);
            expected_start_errs = 1;
        }
        let mut expected_cw_errs = 0_usize;
        if matches!(mode, BchDecodeMode::ErrorCorrecting) {
            flip_bit(
                &mut cltu[CLTU_START_LEN..CLTU_START_LEN + BCH_CODEWORD_LEN],
                cw_flip,
            );
            expected_cw_errs = 1;
        }

        let padded_len = payload_len.div_ceil(BCH_INFO_LEN) * BCH_INFO_LEN;
        let mut out = vec![0xAA_u8; padded_len];
        if padded_len > 1 {
            let mut short_out = vec![0xAA_u8; padded_len - 1];
            let err = cltu_decode(cfg, &cltu, short_out.as_mut_slice()).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::BufferTooSmall);
            assert!(short_out.iter().all(|&b| b == 0xAA));
        }

        let res = cltu_decode(cfg, &cltu, out.as_mut_slice()).unwrap();
        assert_eq!(res.data_len(), padded_len);
        assert_eq!(res.start_errors(), expected_start_errs);
        assert_eq!(res.corrected_errors(), expected_cw_errs);
        assert!(res.terminated_by_rejection());
        assert_eq!(&out[..payload_len], payload);
        assert!(out[payload_len..].iter().all(|&b| b == CLTU_FILL_OCTET));
    }
});
