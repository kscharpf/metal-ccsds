//! Calls every public `ccsds-sync` API (VER-010, M5 WP-3) and runs every `test-vectors/sync/`
//! codec case (`vector`). Inputs pass through `black_box`.
//!
//! The engine scenarios of `test-vectors/sync/scenarios/` are not embedded: `build.rs` reads the
//! codec files of the directory only, as for `cop1/` and `link/`; the host suite runs them.

use core::hint::black_box as bb;

use ccsds_core::{Error, ErrorKind};
use ccsds_sync::{
    ASM, ASM_LEN, AsmErrors, AsmSearch, BCH_CODEWORD_LEN, BCH_INFO_LEN, BchDecodeMode,
    CLTU_FILL_OCTET, CLTU_START_LEN, CLTU_START_SEQUENCE, CLTU_TAIL_LEN, CLTU_TAIL_SEQUENCE,
    CltuConfig, CltuRandomize, ConvolutionalEncoder, InterleaveDepth, MAX_ASM_ERRORS,
    RS_CODEWORD_LEN, RandomizerSequence, RsCapability, RsConfig, SearchState, StartSeqErrors,
    SyncConfig, SyncProtocol, attach_asm, bch_decode, bch_encode, bch_syndrome, cltu_decode,
    cltu_encode, cltu_encoded_len, conv_decode_terminated, conv_encode, conv_encode_terminated,
    max_actions, max_out_len, randomize, rs_decode, rs_encode,
};

use crate::exercise::Tally;
use crate::vectors::{Case, Fail, Map, Out, Params as _, Run, Scratch, Val, copy, fresh, need};

/// An instance for frames of up to 64 octets and chunks of up to 32.
type Engine = AsmSearch<64, 32, { max_actions(32) }>;
/// The instance of `frame_capacity` 64 and 1023 of the configuration cases.
type Small = AsmSearch<64, 1, { max_actions(1) }>;
type Large = AsmSearch<1023, 1, { max_actions(1) }>;

fn protocol(name: &str) -> Result<SyncProtocol, Fail> {
    match name {
        "tm" => Ok(SyncProtocol::Tm),
        "aos" => Ok(SyncProtocol::Aos),
        "uslp" => Ok(SyncProtocol::Uslp),
        // The C ABI input that the Rust type cannot hold (SYNC-002).
        _ => Err(Fail::Api(
            Error::new(ErrorKind::InvalidConfig).with_field(ccsds_core::field::SYNC_PROTOCOL),
        )),
    }
}

/// The configuration of a case, checked in the order protocol, frame length, tolerance.
fn config(c: Map) -> Result<SyncConfig, Fail> {
    let p = protocol(c.text("protocol")?)?;
    let len = c.size("frame_len")?;
    SyncConfig::new(p, len, AsmErrors::NONE)?;
    let tolerance = match c.val("asm_errors") {
        Ok(v) => need(v.num().and_then(|n| u32::try_from(n).ok()))?,
        Err(_) => 0,
    };
    let tolerance = AsmErrors::new(tolerance)?;
    Ok(SyncConfig::new(p, len, tolerance)?)
}

fn codecs(t: &mut Tally) {
    t.check(ASM_LEN == ASM.len() && u32::from_be_bytes(ASM) == 0x1ACF_FC1D);
    t.check(MAX_ASM_ERRORS == 15 && AsmErrors::new(bb(15)).is_ok_and(|e| e.get() == 15));
    t.check(AsmErrors::new(bb(16)).is_err_and(|e| e.kind() == ErrorKind::InvalidConfig));
    t.check(SyncProtocol::Tm.max_frame_len() == 2048 && SyncProtocol::Aos.max_frame_len() == 65536);
    t.check(SyncProtocol::Uslp.max_frame_len() == 65536);
    let tolerance = AsmErrors::new(bb(2)).unwrap_or_default();
    let cfg = SyncConfig::new(bb(SyncProtocol::Tm), bb(3), tolerance);
    t.check(cfg.is_ok_and(|c| {
        c.protocol() == SyncProtocol::Tm && c.frame_len() == 3 && c.asm_errors() == tolerance
    }));
    t.check(SyncConfig::new(SyncProtocol::Tm, bb(2049), tolerance).is_err());
    let Ok(cfg) = cfg else {
        t.check(false);
        return;
    };
    let mut frame = bb([1_u8, 2, 3]);
    randomize(bb(RandomizerSequence::Period131071), &mut frame);
    let randomized = frame;
    randomize(RandomizerSequence::Period255, &mut frame);
    randomize(RandomizerSequence::Period255, &mut frame);
    t.check(frame == randomized && frame != [1, 2, 3]);
    randomize(RandomizerSequence::Period131071, &mut frame);
    t.check(frame == [1, 2, 3]);
    t.check(RandomizerSequence::Period131071.period() == 131_071);
    t.check(RandomizerSequence::from_period(bb(255)) == Ok(RandomizerSequence::Period255));
    t.check(RandomizerSequence::from_period(bb(7)).is_err());
    let mut cadu = [0_u8; 7];
    t.check(attach_asm(&cfg, bb(&frame), &mut cadu) == Ok(7) && cadu[..4] == ASM);
    t.check(attach_asm(&cfg, bb(&frame[..2]), &mut cadu).is_err());
    t.check(
        attach_asm(&cfg, bb(&frame), &mut cadu[..6])
            .is_err_and(|e| e.kind() == ErrorKind::BufferTooSmall),
    );
}

fn engine(t: &mut Tally) {
    let tolerance = AsmErrors::new(bb(1)).unwrap_or_default();
    let Ok(cfg) = SyncConfig::new(SyncProtocol::Tm, bb(3), tolerance) else {
        t.check(false);
        return;
    };
    t.check(max_actions(bb(32)) == 7 && max_out_len(bb(3), bb(32)) == 15);
    t.check(Engine::MAX_OUT_LEN == 96);
    t.check(Large::new(cfg).is_ok() && Small::new(cfg).is_ok());
    t.check(
        Small::new(SyncConfig::new(SyncProtocol::Tm, bb(65), tolerance).unwrap_or(cfg)).is_err(),
    );
    let Ok(mut engine) = Engine::new(cfg) else {
        t.check(false);
        return;
    };
    // One bit of junk, the ASM with one bit flipped, a 3-octet frame, and the start of the next.
    let stream = bb([0x0D_u8, 0x67, 0xFE, 0x0E, 0x80 | 0x01, 0x02, 0x01, 0x80]);
    let mut out = [0_u8; Engine::MAX_OUT_LEN];
    t.check(engine.state() == SearchState::Searching && *engine.config() == cfg);
    match engine.step(&stream[..3], &mut out) {
        Ok(actions) => t.check(actions.is_empty()),
        Err(_) => t.check(false),
    }
    t.check(engine.state() == SearchState::Searching);
    match engine.step(&stream[3..], &mut out) {
        Ok(actions) => {
            let found = actions.get(0).is_some_and(|a| {
                a.unit().slice(&out).is_some() && a.errors().get() <= 1 && a.skipped_bits() <= 8
            });
            t.check(found && actions.len() == 1);
        }
        Err(_) => t.check(false),
    }
    let s = engine.status();
    t.check(s.units_returned() == 1 && s.skipped_bits_total() <= 8);
    t.check(s.state() == SearchState::Searching && s.partial_octets() == 0);
    t.check(
        engine
            .step(&[0; 33], &mut out)
            .is_err_and(|e| e.kind() == ErrorKind::OutOfRange),
    );
    t.check(engine.reset(bb(None)).is_ok());
    t.check(engine.reset(Some(cfg)).is_ok());
}

fn tc_coding(t: &mut Tally) {
    t.check(BCH_INFO_LEN == 7 && BCH_CODEWORD_LEN == 8);
    t.check(CLTU_START_LEN == 2 && CLTU_TAIL_LEN == 8 && CLTU_FILL_OCTET == 0x55);
    t.check(CLTU_START_SEQUENCE == [0xEB, 0x90] && CLTU_TAIL_SEQUENCE[7] == 0x79);

    let info = bb([0x20_u8, 0x01, 0x00, 0x05, 0x00, 0x12, 0x34]);
    let mut cw = bch_encode(info);
    t.check(bch_syndrome(bb(cw)) == 0);
    t.check(
        bch_decode(bb(cw), bb(BchDecodeMode::ErrorDetecting))
            .is_ok_and(|d| *d.info() == info && d.corrected_errors() == 0),
    );
    // Flip one bit and verify SEC correction and TED rejection.
    cw[0] ^= 0x80;
    t.check(bch_decode(bb(cw), BchDecodeMode::ErrorDetecting).is_err());
    t.check(
        bch_decode(bb(cw), bb(BchDecodeMode::ErrorCorrecting))
            .is_ok_and(|d| *d.info() == info && d.corrected_errors() == 1),
    );
    t.check(bch_decode(bb(CLTU_TAIL_SEQUENCE), BchDecodeMode::ErrorCorrecting).is_err());

    // TC 255-bit randomizer involution.
    let mut tc_buf = bb([0x00_u8; 5]);
    randomize(bb(RandomizerSequence::Tc), &mut tc_buf);
    t.check(tc_buf == [0xFF, 0x39, 0x9E, 0x5A, 0x68] && RandomizerSequence::Tc.period() == 255);
    randomize(RandomizerSequence::Tc, &mut tc_buf);
    t.check(tc_buf == [0x00; 5]);

    // CLTU configuration & encode/decode round-trip.
    t.check(
        CltuConfig::new(
            BchDecodeMode::ErrorDetecting,
            StartSeqErrors::One,
            CltuRandomize::Disabled,
        )
        .is_err(),
    );
    let Ok(cfg) = CltuConfig::new(
        bb(BchDecodeMode::ErrorCorrecting),
        bb(StartSeqErrors::One),
        bb(CltuRandomize::Enabled),
    ) else {
        t.check(false);
        return;
    };
    t.check(
        cfg.decode_mode() == BchDecodeMode::ErrorCorrecting
            && cfg.start_errors() == StartSeqErrors::One
            && cfg.start_errors().max_errors() == 1
            && cfg.randomize() == CltuRandomize::Enabled,
    );

    let payload = bb([0x11_u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99]);
    t.check(cltu_encoded_len(bb(payload.len())) == Some(26));
    let mut cltu = [0_u8; 26];
    t.check(cltu_encode(cfg, bb(&payload), &mut cltu) == Ok(26));
    // Flip 1 bit in Start Sequence and 1 bit in first codeword.
    cltu[0] ^= 0x01;
    cltu[2] ^= 0x40;
    let mut decoded = [0_u8; 14];
    match cltu_decode(cfg, bb(&cltu), &mut decoded) {
        Ok(res) => t.check(
            res.data_len() == 14
                && res.codewords() == 2
                && res.start_errors() == 1
                && res.corrected_errors() == 1
                && res.consumed() == 26
                && res.terminated_by_rejection()
                && decoded[..9] == payload,
        ),
        Err(_) => t.check(false),
    }
    t.check(cltu_encode(CltuRandomize::Disabled, bb(&[]), &mut cltu).is_err());
    t.check(cltu_decode(cfg, bb(&cltu[..4]), &mut decoded).is_err());
}

fn tm_coding(t: &mut Tally) {
    t.check(RS_CODEWORD_LEN == 255);
    t.check(InterleaveDepth::new(bb(5)).is_ok_and(|d| d.get() == 5));
    t.check(InterleaveDepth::new(bb(7)).is_err());
    t.check(RsConfig::new(RsCapability::E16, InterleaveDepth::I1, bb(223)).is_err());

    // Shortened RS(255,223) with I=1, q=215 -> info_len=8, parity_len=32, codeblock_len=40.
    let Ok(cfg_e16) = RsConfig::new(bb(RsCapability::E16), bb(InterleaveDepth::I1), bb(215)) else {
        t.check(false);
        return;
    };
    t.check(
        cfg_e16.capability() == RsCapability::E16
            && cfg_e16.interleave() == InterleaveDepth::I1
            && cfg_e16.virtual_fill_per_cw() == 215
            && cfg_e16.info_len() == 8
            && cfg_e16.parity_len() == 32
            && cfg_e16.codeblock_len() == 40,
    );
    let info = bb([0x01_u8, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF]);
    let mut cb = [0_u8; 40];
    t.check(rs_encode(cfg_e16, bb(&info), &mut cb) == Ok(40));
    cb[0] ^= 0xFF;
    cb[39] ^= 0x55;
    let mut out = [0_u8; 8];
    match rs_decode(cfg_e16, bb(&cb), &mut out) {
        Ok(res) => t.check(res.info_len() == 8 && res.corrected_symbols() == 2 && out == info),
        Err(_) => t.check(false),
    }

    // Shortened RS(255,239) with I=2, q=235 -> info_len=8, parity_len=32, codeblock_len=40.
    let Ok(cfg_e8) = RsConfig::new(bb(RsCapability::E8), bb(InterleaveDepth::I2), bb(235)) else {
        t.check(false);
        return;
    };
    t.check(rs_encode(cfg_e8, bb(&info), &mut cb) == Ok(40));
    cb[1] ^= 0xAA;
    t.check(
        rs_decode(cfg_e8, bb(&cb), &mut out)
            .is_ok_and(|r| r.info_len() == 8 && r.corrected_symbols() == 1 && out == info),
    );
    t.check(rs_encode(cfg_e8, bb(&info[..4]), &mut cb).is_err());
    t.check(rs_decode(cfg_e8, bb(&cb[..10]), &mut out).is_err());

    // Basic rate-1/2 K=7 convolutional coding (8-octet msg -> 18 symbol octets / 72 bits so the
    // 64-bit sliding traceback emission branch in `conv_decode_terminated` is exercised).
    let mut enc = ConvolutionalEncoder::new();
    let msg = bb([0xA5_u8, 0x3C, 0x99, 0x0F, 0x5A, 0xC3, 0x66, 0xF0]);
    let mut raw_sym = [0_u8; 16];
    let mut flush_sym = [0_u8; 2];
    t.check(enc.encode_octets(bb(&msg), &mut raw_sym) == Ok(16));
    t.check(enc.state() < 64);
    t.check(enc.flush(&mut flush_sym) == Ok(2) && enc.state() == 0);
    enc.reset();
    let mut direct_sym = [0_u8; 16];
    t.check(conv_encode(bb(&msg), &mut direct_sym) == Ok(16) && direct_sym == raw_sym);

    let mut term_sym = [0_u8; 18];
    t.check(conv_encode_terminated(bb(&msg), &mut term_sym) == Ok(18));
    term_sym[2] ^= 0x10;
    let mut conv_out = [0_u8; 8];
    t.check(conv_decode_terminated(bb(&term_sym), &mut conv_out) == Ok(8) && conv_out == msg);
    t.check(conv_decode_terminated(bb(&term_sym[..1]), &mut conv_out).is_err());
    t.check(conv_decode_terminated(bb(&term_sym[..3]), &mut conv_out).is_err());
}

pub fn run(t: &mut Tally) {
    codecs(t);
    engine(t);
    tc_coding(t);
    tm_coding(t);
}

/// One `test-vectors/sync/` codec case, as `crates/ccsds-sync/tests/codec_vectors.rs` runs it.
pub fn vector(case: &Case, out: &mut Out, scratch: &mut Scratch) -> Run {
    let c = case.config;
    match case.op {
        "attach" => {
            let cfg = config(c)?;
            let area = match case.params.val("out_len") {
                Ok(v) => need(v.num())
                    .and_then(|n| usize::try_from(n).map_err(|_| Fail::NotRepresentable))?,
                Err(_) => need(case.input.len().checked_add(ASM_LEN))?,
            };
            let buf = bb(fresh(&mut scratch.a, area)?);
            let n = attach_asm(&cfg, bb(case.input), buf)?;
            out.bytes("cadu_hex", need(buf.get(..n))?);
        }
        "randomize" => {
            let sequence = RandomizerSequence::from_period(c.num("randomizer_sequence")?)?;
            let buf = fresh(&mut scratch.a, case.input.len())?;
            if !copy(buf, case.input) {
                return Err(Fail::Vector);
            }
            randomize(sequence, bb(&mut *buf));
            out.bytes("output_hex", buf);
        }
        "config" => {
            let cfg = config(c)?;
            match c.val("frame_capacity").ok().and_then(Val::num) {
                None => {}
                Some(64) => {
                    bb(Small::new(cfg)?);
                }
                Some(1023) => {
                    bb(Large::new(cfg)?);
                }
                Some(_) => return Err(Fail::Vector),
            }
        }
        _ => return Err(Fail::Vector),
    }
    Ok(())
}
