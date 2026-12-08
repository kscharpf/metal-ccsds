//! CCSDS 732.0-B-5 AOS Space Data Link Protocol frame codec.
//!
//! Layer 1 of metal-ccsds. Specification: `docs/standards/aos-frame.md`.
//!
//! The OCF is returned as an [`Ocf`](ccsds_core::ocf::Ocf); a Type-1 Report (CLCW) is decoded
//! with `ccsds-tc` (CMN-011, M2 plan D7).
//!
//! # Features
//!
//! None by default (GEN-005).
//!
//! `no_std`, no allocation, no `unsafe`, and no panics on any input (GEN-010, GEN-020,
//! GEN-070).
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
#![cfg_attr(docsrs, feature(doc_auto_cfg))]

pub mod anomaly;
pub mod bpdu;
mod checked;
pub mod config;
pub mod fhec;
pub mod field;
pub mod format;
pub mod header;
pub mod mpdu;
mod security;
pub mod view;
pub mod writer;

pub use anomaly::AosAnomaly;
pub use bpdu::{BitstreamPointer, Bpdu, ValidBitCount};
pub use checked::{check_frame, check_frame_lenient};
pub use config::{AosEdition, DataFieldContent, PhysicalChannelConfig, VcConfig, VcTable};
pub use fhec::{CorrectedHeader, CorrectedSymbols};
pub use format::AosFormat;
pub use header::{AosPrimaryHeader, FrameCountCycle, OID_VCID, VcFrameCount};
pub use mpdu::{Mpdu, PacketOffset, PacketPointer};
pub use view::{AosFrame, DataUnit};
pub use writer::{
    AosFrameContent, AosFrameFields, AosFrameWriter, PduHeader, begin, begin_oid, encode,
    encode_oid,
};

/// Compiles and runs the examples in `README.md` as doctests; not part of the API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
