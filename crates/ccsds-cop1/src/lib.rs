//! CCSDS 232.1-B-2 COP-1 (FOP-1 and FARM-1) as sans-I/O engines.
//!
//! Layer 2 of metal-ccsds. Specification: `docs/standards/cop1.md`.
//!
//! Requirements are traced by ID in each module's documentation; every public item cites its
//! clause of CCSDS 232.1-B-2 and its requirement IDs (RS-015).
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
#![cfg_attr(docsrs, feature(doc_auto_cfg))]

pub mod farm1;
pub mod farm1_table;
pub mod fop1;
pub mod fop1_table;
pub mod notify;

pub use ccsds_core::engine::{Actions, OutRange};
pub use farm1::{
    CheckedFarm1Frame, FARM1_MAX_ACTIONS, Farm1, Farm1Actions, Farm1Config, Farm1Input,
    Farm1Notify, Farm1Output, Farm1Window, FduKind,
};
pub use farm1_table::{Farm1Event, Farm1State};
pub use fop1::{
    Fop1, Fop1Actions, Fop1Config, Fop1Decision, Fop1Format, Fop1Input, Fop1InputKind, Fop1Output,
    Fop1Target, Handle, HeldKind, TcChannel, fop1_max_actions,
};
#[doc(hidden)]
pub use fop1::{Fop1Head, Fop1Store};
#[cfg(feature = "uslp")]
pub use fop1::{UslpChannel, UslpFdu};
pub use fop1_table::{Fop1Event, Fop1State, FrameKind, SuspendState};
pub use notify::{Alert, AlertReason, Directive, Notification, Notify, TimeoutType};

/// Compiles and runs the examples in `README.md` as doctests; not part of the API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
