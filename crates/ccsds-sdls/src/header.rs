//! Security Header and Security Trailer codecs (355.0-B-2 §4.1.1, §4.1.2).

use core::ops::Range;

use ccsds_core::error::{Error, ErrorKind, Result};
use ccsds_core::field;
use ccsds_core::security::SecurityLayout;

use crate::types::{IvLen, MacLen, SnLen, Spi};

/// Fixed field lengths of a Security Header for an SA (355.0-B-2 §4.1.1.1.3–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeaderFormat {
    iv: IvLen,
    sn: SnLen,
}

impl HeaderFormat {
    /// AES-GCM baseline Security Header: 2-octet SPI + 12-octet IV, no SN
    /// (14 octets total; 355.0-B-2 Annex E1.2, E3.2, E4.2).
    pub const BASELINE_GCM: Self = Self {
        iv: IvLen::BASELINE_GCM,
        sn: SnLen::NONE,
    };

    /// Constructs a validated Security Header format (`2 + iv + sn <= 42 <= 64`,
    /// 355.0-B-2 §4.1.1.1.4, Table 6-1; `API-071`).
    ///
    /// Infallible because `IvLen <= 32` and `SnLen <= 8` guarantee the total header length never
    /// exceeds 64 octets.
    #[must_use]
    pub const fn new(iv: IvLen, sn: SnLen) -> Self {
        Self { iv, sn }
    }

    /// Initialization Vector field length in octets (355.0-B-2 §4.1.1.3; API-071).
    #[must_use]
    pub const fn iv_len(self) -> IvLen {
        self.iv
    }

    /// Sequence Number field length in octets (355.0-B-2 §4.1.1.4; API-071).
    #[must_use]
    pub const fn sn_len(self) -> SnLen {
        self.sn
    }

    /// Total Security Header length in octets (`2 + iv + sn`; 355.0-B-2 §4.1.1.1.4; API-071).
    #[must_use]
    pub const fn total_len(self) -> usize {
        2_usize
            .saturating_add(self.iv.get())
            .saturating_add(self.sn.get())
    }

    /// Byte range of the IV field within the Security Header (`2..2 + iv_len`; 355.0-B-2 §4.1.1.3;
    /// API-070).
    #[must_use]
    pub const fn iv_range(self) -> Range<usize> {
        2..2_usize.saturating_add(self.iv.get())
    }

    /// Byte range of the Sequence Number field within the Security Header (355.0-B-2 §4.1.1.4;
    /// API-070).
    #[must_use]
    pub const fn sn_range(self) -> Range<usize> {
        let start = 2_usize.saturating_add(self.iv.get());
        start..start.saturating_add(self.sn.get())
    }

    /// Converts this header format and a MAC length into a `SecurityLayout` (`API-070`).
    ///
    /// # Errors
    /// `InvalidConfig` if the lengths exceed `SecurityLayout` bounds.
    pub const fn security_layout(self, mac_len: MacLen) -> Result<SecurityLayout> {
        SecurityLayout::new(self.total_len(), mac_len.get())
    }
}

/// Zero-copy view of a decoded Security Header (355.0-B-2 §4.1.1; API-070, API-071).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityHeaderView<'a> {
    spi: Spi,
    iv: &'a [u8],
    sn: &'a [u8],
}

impl<'a> SecurityHeaderView<'a> {
    /// Decodes a Security Header slice according to `format` (355.0-B-2 §4.1.1.1.3; API-070,
    /// API-071, API-082).
    ///
    /// # Errors
    /// `LengthMismatch` (`security_header_len`) if `bytes.len() != format.total_len()`;
    /// `ReservedValue` (`spi`) if the SPI is `0` or `65535`.
    pub fn decode(bytes: &'a [u8], format: HeaderFormat) -> Result<Self> {
        if bytes.len() != format.total_len() {
            return Err(
                Error::new(ErrorKind::LengthMismatch).with_field(field::SECURITY_HEADER_LEN)
            );
        }
        let spi = decode_spi(bytes)?;
        // Invariant: `bytes.len() == format.total_len()` was checked above, and `HeaderFormat`
        // guarantees `iv_range` and `sn_range` are sub-ranges of `2..total_len()`.
        let iv = bytes.get(format.iv_range()).unwrap_or_default();
        let sn = bytes.get(format.sn_range()).unwrap_or_default();
        Ok(Self { spi, iv, sn })
    }

    /// Security Parameter Index (355.0-B-2 §4.1.1.2; API-070).
    #[must_use]
    pub const fn spi(&self) -> Spi {
        self.spi
    }

    /// Initialization Vector slice (355.0-B-2 §4.1.1.3; API-070).
    #[must_use]
    pub const fn iv(&self) -> &'a [u8] {
        self.iv
    }

    /// Sequence Number slice (355.0-B-2 §4.1.1.4; API-070).
    #[must_use]
    pub const fn sn(&self) -> &'a [u8] {
        self.sn
    }
}

/// Decodes just the 16-bit SPI from the first 2 octets of a Security Header (355.0-B-2 §4.1.1.2;
/// API-070, API-082).
///
/// # Errors
/// `LengthMismatch` (`security_header_len`) if `header.len() < 2`; `ReservedValue` (`spi`) if SPI
/// is `0` or `65535`.
pub fn decode_spi(header: &[u8]) -> Result<Spi> {
    let Some((&hi, &lo)) = header.first().zip(header.get(1)) else {
        return Err(Error::new(ErrorKind::LengthMismatch).with_field(field::SECURITY_HEADER_LEN));
    };
    Spi::new(u16::from_be_bytes([hi, lo]))
}

/// Encodes a Security Header into the start of `out` and returns the number of octets written
/// (355.0-B-2 §4.1.1.1.3; API-070, API-071, API-082).
///
/// # Errors
/// - `LengthMismatch` (`security_header_len`) if `iv` or `sn` disagrees with `format`.
/// - `BufferTooSmall` (`needed` = `format.total_len()`) if `out` is shorter than the header;
///   `out` is then unchanged.
pub fn encode_header(
    format: HeaderFormat,
    spi: Spi,
    iv: &[u8],
    sn: &[u8],
    out: &mut [u8],
) -> Result<usize> {
    if iv.len() != format.iv_len().get() || sn.len() != format.sn_len().get() {
        return Err(Error::new(ErrorKind::LengthMismatch).with_field(field::SECURITY_HEADER_LEN));
    }
    let total = format.total_len();
    let Some(dst) = out.get_mut(..total) else {
        return Err(Error::buffer_too_small(total));
    };
    let spi_bytes = spi.to_be_bytes();
    // bound: `dst.len() == 2 + iv.len() + sn.len() <= 42`.
    for (d, &s) in dst
        .iter_mut()
        .zip(spi_bytes.iter().chain(iv.iter()).chain(sn.iter()))
    {
        *d = s;
    }
    Ok(total)
}
