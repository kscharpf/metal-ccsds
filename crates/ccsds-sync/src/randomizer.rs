//! The TM and TC pseudo-randomizers of 131.0 §10 and 231.0 §6 (SYNC-004, SYNC-005, SYNC-020,
//! SYNC-025).
//!
//! The randomizer exclusive-ORs the bits of a unit with a fixed pseudo-random sequence
//! (131.0 §10.2.1; 231.0 §6.2), the first bit of the unit with the first bit of the sequence
//! (§10.3.2); within an octet the first bit is the most significant. The sequence restarts at
//! every unit (§10.4.3; 231.0 §6.3.1), so [`randomize`] is a function of the buffer alone and is
//! its own inverse (§10.3.3). The caller randomizes the frame before it attaches the ASM, and
//! derandomizes the unit the search engine returns (SYNC-006).
//!
//! All sequences are linear recurrences, so a register of the last 17 (or 8) bits generates
//! them, and the register runs on across the end of a period, where the sequence repeats.

use ccsds_core::{Error, ErrorKind, Result, field};

use crate::tc_kernel;

/// Initial all-ones state of the 8-bit TC Bit Transition Generator (231.0-B-4 §6.3.1; SYNC-025).
pub(crate) const TC_RANDOMIZER_SEED: u8 = 0xFF;

/// The pseudo-random sequence the randomizer uses, chosen by the caller; there is no default
/// (SYNC-020, SYNC-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RandomizerSequence {
    /// The TM sequence of 131.0 §10.4.1: 131071 bits, h(x) = x¹⁷ + x¹⁴ + 1, started from
    /// `11000111000111000` (SYNC-005).
    Period131071,
    /// The legacy TM sequence of 131.0 §10.4.2: 255 bits, h(x) = x⁸ + x⁷ + x⁵ + x³ + 1, started
    /// from all ones (SYNC-020).
    Period255,
    /// The TC Bit Transition Generator sequence of 231.0-B-4 §6.2: 255 bits,
    /// h(x) = x⁸ + x⁶ + x⁴ + x³ + x² + x + 1, started from all ones (SYNC-025).
    Tc,
}

/// The seed of the 131071-bit sequence: bit `i` is a(i), the digits `11000111000111000` read
/// from the right (SYNC-005).
const SEED_131071: u32 = 0b1_1000_1110_0011_1000;
/// The seed of the 255-bit sequence: b(0)…b(7) all ones (SYNC-020).
const SEED_255: u32 = 0xFF;

impl RandomizerSequence {
    /// The sequence of the given period in bits, 131071 or 255: the choice a C ABI caller
    /// passes (SYNC-020).
    ///
    /// # Errors
    /// `InvalidConfig` naming `randomizer_sequence` for any other value (SYNC-020).
    pub const fn from_period(bits: u32) -> Result<Self> {
        match bits {
            131_071 => Ok(Self::Period131071),
            255 => Ok(Self::Period255),
            _ => Err(Error::new(ErrorKind::InvalidConfig).with_field(field::RANDOMIZER_SEQUENCE)),
        }
    }

    /// The length of the sequence in bits (131.0 §10.4.1, §10.4.2; 231.0 §6.2; SYNC-005,
    /// SYNC-020, SYNC-025).
    #[must_use]
    pub const fn period(self) -> u32 {
        match self {
            Self::Period131071 => 131_071,
            Self::Period255 | Self::Tc => 255,
        }
    }
}

/// TM/AOS/USLP pseudo-random sequences (131.0 §10.4.1, §10.4.2; SYNC-005, SYNC-020).
#[derive(Copy, Clone)]
enum TmSequence {
    Period131071,
    Period255,
}

impl TmSequence {
    /// The register at the start of a unit: bit 0 is the oldest bit, the next to leave.
    const fn seed(self) -> u32 {
        match self {
            Self::Period131071 => SEED_131071,
            Self::Period255 => SEED_255,
        }
    }

    /// The bit that enters the register, from the bits in it (SYNC-005, SYNC-020).
    ///
    /// For 131071 the register holds a(n−17)…a(n−1) at bits 0…16, and a(n) = a(n−3) ⊕ a(n−17).
    /// For 255 it holds b(n−8)…b(n−1) at bits 0…7, and
    /// b(n) = b(n−1) ⊕ b(n−3) ⊕ b(n−5) ⊕ b(n−8).
    const fn feedback(self, reg: u32) -> u32 {
        match self {
            Self::Period131071 => (reg ^ (reg >> 14)) & 1,
            Self::Period255 => (reg ^ (reg >> 3) ^ (reg >> 5) ^ (reg >> 7)) & 1,
        }
    }

    /// The width of the register in bits.
    const fn width(self) -> u32 {
        match self {
            Self::Period131071 => 17,
            Self::Period255 => 8,
        }
    }
}

/// Exclusive-ORs `buffer` in place, bit for bit, with `sequence` (131.0 §10.2.1; 231.0 §6.2;
/// SYNC-004, SYNC-025).
///
/// The first bit of `buffer` is exclusive-ORed with the first bit of `sequence` (131.0 §10.3.2–§10.3.3,
/// §10.4.3; 231.0 §6.3). One function serves both directions: applying it twice restores the
/// buffer. It accepts a buffer of any length, including 0, and does not fail. The sequence
/// restarts at the first octet of every call; a buffer longer than a period runs on into the
/// next period (SYNC-005, SYNC-025).
pub fn randomize(sequence: RandomizerSequence, buffer: &mut [u8]) {
    let tm = match sequence {
        RandomizerSequence::Tc => {
            let mut reg = TC_RANDOMIZER_SEED;
            for octet in buffer {
                let (next_reg, mask) = tc_kernel::tc_btg_step_byte(reg);
                reg = next_reg;
                *octet ^= mask;
            }
            return;
        }
        RandomizerSequence::Period131071 => TmSequence::Period131071,
        RandomizerSequence::Period255 => TmSequence::Period255,
    };
    let mut reg = tm.seed();
    let top = tm.width().saturating_sub(1);
    for octet in buffer {
        let mut mask = 0_u8;
        for _ in 0..8 {
            // The oldest bit of the register is the next bit of the sequence.
            mask = (mask << 1) | u8::from(reg & 1 == 1);
            // wrap: cannot overflow, `top` is `width - 1` (7 for 255-bit or 16 for 131071-bit LFSR < 32)
            reg = (reg >> 1) | tm.feedback(reg).wrapping_shl(top);
        }
        *octet ^= mask;
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{RandomizerSequence, randomize};
    use ccsds_core::{ErrorKind, field};

    const SEQUENCES: [RandomizerSequence; 3] = [
        RandomizerSequence::Period131071,
        RandomizerSequence::Period255,
        RandomizerSequence::Tc,
    ];

    /// The first 40 bits of the sequence as five zero octets give them (§10.4.3 note 2).
    fn first_40(sequence: RandomizerSequence) -> [u8; 5] {
        let mut b = [0; 5];
        randomize(sequence, &mut b);
        b
    }

    #[test]
    fn the_131071_sequence_starts_as_the_note_says() {
        // req: SYNC-005
        // 0001 1100 0111 0001 1011 1001 0001 1011 1010 1001
        assert_eq!(
            first_40(RandomizerSequence::Period131071),
            [0x1C, 0x71, 0xB9, 0x1B, 0xA9]
        );
    }

    #[test]
    fn the_255_sequence_starts_with_ones() {
        // req: SYNC-020
        assert_eq!(
            first_40(RandomizerSequence::Period255),
            [0xFF, 0x48, 0x0E, 0xC0, 0x9A]
        );
    }

    #[test]
    fn the_tc_sequence_matches_blue_book_clause_6_2() {
        // req: SYNC-025
        // 1111 1111 0011 1001 1001 1110 0101 1010 0110 1000
        assert_eq!(
            first_40(RandomizerSequence::Tc),
            [0xFF, 0x39, 0x9E, 0x5A, 0x68]
        );
        assert_eq!(RandomizerSequence::Tc.period(), 255);
        // 255 octets = 8 full periods of 255 bits; octet 255 must repeat octet 0.
        let mut zeros = [0u8; 260];
        randomize(RandomizerSequence::Tc, &mut zeros);
        assert_eq!(zeros[255..260], zeros[0..5]);
    }

    #[test]
    fn applying_it_twice_restores_the_buffer() {
        // req: SYNC-004
        for s in SEQUENCES {
            let mut original = [0_u8; 300];
            for (i, o) in original.iter_mut().enumerate() {
                *o = i.to_le_bytes()[0] ^ 0x5A;
            }
            let mut b = original;
            randomize(s, &mut b);
            assert_ne!(b, original);
            randomize(s, &mut b);
            assert_eq!(b, original);
            let mut empty: [u8; 0] = [];
            randomize(s, &mut empty);
        }
    }

    #[test]
    fn a_call_depends_on_its_buffer_alone() {
        // req: SYNC-004
        let mut a = [0_u8; 6];
        randomize(RandomizerSequence::Period131071, &mut a);
        let mut b = [0_u8; 6];
        randomize(RandomizerSequence::Period131071, &mut b[..3]);
        randomize(RandomizerSequence::Period131071, &mut b[3..]);
        assert_eq!(a[..3], b[..3]);
        assert_eq!(b[3..], a[..3], "the sequence restarts at every call");
    }

    #[test]
    fn the_choice_is_a_period_in_bits() {
        // req: SYNC-020
        assert_eq!(
            RandomizerSequence::from_period(131_071),
            Ok(RandomizerSequence::Period131071)
        );
        assert_eq!(
            RandomizerSequence::from_period(255),
            Ok(RandomizerSequence::Period255)
        );
        // The period of each choice is the number the caller passes to choose it.
        assert_eq!(RandomizerSequence::Period131071.period(), 131_071);
        assert_eq!(RandomizerSequence::Period255.period(), 255);
        for bad in [0, 1, 254, 256, 131_070, u32::MAX] {
            let e = RandomizerSequence::from_period(bad).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::InvalidConfig);
            assert_eq!(e.field(), Some(field::RANDOMIZER_SEQUENCE));
        }
    }
}
