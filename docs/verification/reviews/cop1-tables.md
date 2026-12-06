# Review: COP-1 State Tables (CCSDS 232.1-B-2 and Cor. 1)

This review fulfills COP-003 ([cop1.md](../../standards/cop1.md)) and the first inspection pass of VER-041 ([06-verification.md](../../06-verification.md)). Every cell of Table 5-1 (FOP-1, 300 cells) and Table 6-1 (FARM-1, 33 cells) was verified against CCSDS 232.1-B-2 (September 2010) and Technical Corrigendum 1 (April 2021).

- **Date:** 2026-10-27
- **Sources:** CCSDS 232.1-B-2 (`specs/pdf/232x1b2e2c1.pdf`), CCSDS 232.1-B-2 Cor. 1 (`specs/pdf/232x1b2e2c1_tc1911.pdf`), CCSDS 232.0-B-4 Cor. 1, CCSDS 732.1-B-3
- **Status:** Approved. All 300 FOP-1 cells and 33 FARM-1 cells match the normative tables and are encoded as `const` tables in `crates/ccsds-cop1/src/fop1_table.rs` and `crates/ccsds-cop1/src/farm1_table.rs`, cross-checked against the independent blind model `test-vectors/models/cop1.py` and the cell scenarios `test-vectors/cop1/scenarios/{fop1,farm1}_table.json` ([VER-041](../records/VER-041.md)).

## Key normative readings settled

1. **FOP-1 S6 & `Suspend_State` (232.1 §5.1.2, §5.1.10–11):** S6 is named `Initial`; suspension is represented by `Suspend_State` (`SS ∈ {1, 2, 3, 4}`), not a separate column.
2. **Corrigendum 1 updates (232.1-B-2 Cor. 1):** Adds events `E101`, `E102`, `E103` (CLCW retransmit edge cases with `Transmission_Limit = 1` or `Wait = 1`) and `E104` (timer expiration with `Timeout_Type = 1` and `Count < Limit`).
3. **Table 6-1 `N/A` cells (232.1 §6.3.3, COP-005):** `E1` in S2 (`Wait`) and `E1`/`E2` in S3 (`Lockout`) are impossible inputs (`next_state: None`, rejected by `Farm1`).
4. **Action ordering (232.1 §5.2, §6.3.2):** Actions within every cell execute in the exact order listed in Tables 5-1 and 6-1.

*The full cell-by-cell markdown transcription from the initial WP-1a review is preserved in git history; the authoritative machine-checked tables live in `fop1_table.rs`, `farm1_table.rs`, and `test-vectors/models/cop1.py`.*
