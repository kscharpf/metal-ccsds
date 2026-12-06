# Mutation testing triage (VER-025)

Surviving mutants from `cargo mutants` (`-p ccsds-core -p ccsds-time -p ccsds-epp -p ccsds-spp -p ccsds-aos -p ccsds-tm -p ccsds-tc -p ccsds-uslp -p ccsds-cop1 -p ccsds-link -p ccsds-sync --all-features`) (cargo-mutants 27.1.0), triaged per VER-025. The nightly job `mutants` publishes the full report. Update this file when a new survivor appears.

## 2026-11-06, branch `m5/wp-9-gates-hazards` (M5 WP-9, `ccsds-sync`)

`PROPTEST_CASES=32 cargo mutants -p ccsds-sync --all-features -j 4 --timeout 90` (cargo-mutants 27.1.0, local run): 112 mutants: 93 caught, 15 unviable, 4 missed, 0 timeouts. The four survivors:

| Mutant | Verdict | Action |
|---|---|---|
| `randomizer.rs:50` `RandomizerSequence::period` replaced by 0 | Test gap | Fixed: `the_choice_is_a_period_in_bits` asserts both periods; re-run with `-F period`: 4 caught, 1 unviable |
| `randomizer.rs:99` `randomize`, `mask << 1` `\|` → `^` | Equivalent: the shift leaves bit 0 of the mask clear, so OR and XOR of it with the new bit are the same | None possible |
| `randomizer.rs:100` `randomize`, `reg >> 1` `\|` → `^` | Equivalent: the shift clears the top bit of the register and the feedback is written to that bit only, so the two operands have no bit in common as long as the register stays below 2^width (it does: the seed is below it and each step shifts right and sets only bit width−1) | None possible |
| `search.rs:193` `Phase::advance`, `window << 1` `\|` → `^` | Equivalent: the shift clears bit 0 of the window, where the new bit goes | None possible |

## 2026-11-05, Nightly run 41949461901 (M4 WP-9 exit)

The full report of the `mutants` job ([run 41949461901](https://github.com/kscharpf/metal-ccsds/actions/runs/41949461901)), the first with every `ccsds-link` mutant tested (cargo-mutants 27.1.0, `PROPTEST_CASES=32`; `ccsds-link` in 4 shards, `ccsds-time` and `ccsds-aos` in 2). It ran on branch `ci/mutants-shards` at d3372d2f, which differed from `main` 87c74c02 only in `.github/workflows/nightly.yml` and `xtask/`: the mutated crates are those of `main` at that commit. The line numbers of the report are those of that tree; `ccsds-link/src` has since gained comment-only changes (M4 WP-9), so the `path:line` below are the lines of this branch, and the mutants are identified by their operator and function. This closes the pending note of the [WP-8 entry](#2026-11-04-branch-m4wp-8-gates-m4-wp-8-ccsds-link) (its 737 timeouts were load; the complete run has 10).

| Crate | Total | Caught | Missed | Unviable | Timeouts | Status |
|---|---|---|---|---|---|---|
| `ccsds-core` | 638 | 345 | 8 | 285 | 0 | 6 equivalent as triaged M0 and 2026-10-31 (`bits.rs`, `oid.rs`, `Actions::get`); `OutRange::start` → 1 was a test gap, fixed |
| `ccsds-time` | 654 | 511 | 15 | 128 | 0 | All 15 equivalent, as in the 2026-10-27 entry |
| `ccsds-epp` | 222 | 164 | 3 | 55 | 0 | All 3 equivalent, as in the 2026-10-27 entry |
| `ccsds-spp` | 231 | 148 | 6 | 77 | 0 | 4 equivalent (`header.rs`); `ReassemblerState::resume` `<` → `<=` and `is_assembling` → `false` were test gaps, fixed |
| `ccsds-aos` | 480 | 293 | 10 | 177 | 0 | All 10 equivalent, as in the 2026-10-27 entry |
| `ccsds-tm` | 355 | 187 | 15 | 153 | 0 | All 15 equivalent, as in the 2026-10-27 entry |
| `ccsds-tc` | 406 | 220 | 11 | 175 | 0 | All 11 equivalent, as in the 2026-10-27 entry |
| `ccsds-uslp` | 589 | 337 | 11 | 241 | 0 | 10 equivalent, as in the 2026-10-27 entry; `Intake::next_in` `<` → `<=` (`stream.rs`) was a test gap, fixed |
| `ccsds-cop1` | 223 | 156 | 4 | 63 | 0 | All 4 equivalent, as in the 2026-10-31 entry (`farm1.rs` now at 540 and 541) |
| `ccsds-link` | 1 524 | 1 135 | 56 | 323 | 10 | 31 test-gap mutants fixed; the other 35 are equivalent or hangs, below |

Test gaps fixed, re-run with `cargo mutants -p <crate> --all-features -F <the sites>` (the 31 `ccsds-link` test gaps among its 66 survivors, and `ccsds-core` `engine.rs:100`, `ccsds-spp` `segment.rs:434` and `:456`, `ccsds-uslp` `stream.rs:370`: each now caught):

| Mutant | Test |
|---|---|
| `ccsds-core` `OutRange::start` → 1 | `engine.rs` unit test checks `start()` of a range that starts at 5 |
| `ccsds-spp` `ReassemblerState::resume` `<` → `<=`, `is_assembling` → `false` | `segment.rs` unit test resumes with a buffer of exactly the filled length and checks `is_assembling()` after the first segment |
| `ccsds-uslp` `Intake::next_in` `<` → `<=` | `stream.rs` unit test discards a 7-octet frame of version 0 |
| `ccsds-link` accessors `ChannelMuxConfig::fecf`, `AosChannel::fhec`, `::cycle_in_use`, `UslpVc::cop` (mux and receiver), `UslpVc::served`, `AosVc::ocf`, `TmVc::ocf`, `FrameReceiverConfig::raw_frames`, `TcSegmenterParams::segment_header`, `::fecf` → a constant | `channel_mux_engine.rs`, `frame_receiver.rs`, `map_segmenter_engine.rs`: each accessor is checked on the value the other tests did not use |
| `ccsds-link` frame-length bounds: `mux.rs` `check_capacity`, `opportunity`; `Aos::fits`, `Uslp::fits` (`receiver/*.rs`); `generator.rs` `checked`, `check_capacity`; `extractor.rs` `data_field`; `reassembler.rs` `apply` (two); `MapEntry::with_segmentation` | One test per bound accepts the exact limit: `a_frame_of_the_capacity_is_accepted`, `a_frame_too_short_for_its_parts_is_refused_by_the_configuration`, the exact output area of an opportunity, a generator of exactly `zone + Q`, a first segment and a continuation of exactly the maximum, a SDU of 65 535 |
| `ccsds-link` `Uslp::check_pointer` → `Ok(1)`; `receive` `count_len > 0` → `>=` | `the_protocols_without_cop_have_no_vcf_count_to_take` (the pointer 0); `a_uslp_frame_without_a_count_leaves_the_expected_count_alone` |
| `ccsds-link` `tm_impl` `write_header` `<<` → `>>` (SCID), `uslp_impl` `write_header` `<<` → `>>` (Source-or-Destination) | `a_tm_frame_carries_all_ten_bits_of_the_scid`, `a_uslp_frame_names_the_destination_when_the_channel_is_one` |
| `ccsds-link` `FrameContext::put_bits` delete the arms for 5 and 6 valid bits | `the_valid_bits_of_a_bpdu_are_delivered_and_the_idle_bits_dropped` checks the idle bits of the last octet are zero for every count |
| `ccsds-link` `PacketExtractor::place` guard `fill == 0` → `false` | `no_packet_starts_in_a_field_that_follows_a_packet_boundary` |
| `ccsds-link` `MapSegmenter::next_deadline`, `deadline_of` → `Some(Default::default())`, `step` (Timeout) `>=` → `<` | `uslp_trip` in `map_roundtrip.rs` counted its steps after the `Timeout` that `continue`s, so a deadline that never cleared looped without end (a timeout); the count is now at the top of the loop and the round trip fails with `no end` |

The mutants that remain, `ccsds-link`:

| Mutant | Verdict | Action |
|---|---|---|
| `cltu.rs:413` `add_frame` `frames < max_frames` → `<=` | Equivalent: as in the WP-8 entry, an open unit with `max_frames` frames is closed when its last frame is added | None possible |
| `common.rs:75` `Occupancy::set` `>` → `>=` | Equivalent: the branch assigns the value it compares equal to (WP-8 entry) | None possible |
| `extractor.rs:603` `run` `self.head.total > 0` → `<`, `==`, `>=` | Equivalent: `want` is only how many octets one pass takes. With `total` 0 (`> 0` false) it is 1 either way (`0.saturating_sub(fill).max(1)`); with `total` > 0 the packet needs `total - fill` more octets, and taking one at a time reaches `fill >= total` (`look`, line 669) at the same octet, so the same packets, errors, and `Run` result come out, only slower | None possible |
| `mux.rs` `write_header` `\|` → `^`, 17: TM 1508, 1509 (two), 1513 (three); AOS 1705, 1706, 1711 (two); USLP 1925 to 1928 and 1933 to 1935 | Equivalent: each joins fields masked or bounded to disjoint bits (TM: SCID, VCID, OCF Flag, flags, Segment Length Identifier, pointer; AOS: version `<< 6` and `scid8 >> 2`, `spare << 4` and the cycle `& 0x0F`; USLP: TFVN `<< 28`, SCID `<< 12`, `<< 11`, VCID `<< 5`, MAP `<< 1`, and the flags `<< 7`, `<< 6`, `<< 3`, `& 0b111`), so OR and XOR agree | None possible |
| `policy.rs:104` `Selector::select` `p > b` → `>=` | Equivalent: it matters only for two offered VCs of equal priority, which `ChannelMuxConfig::checked` refuses under fixed priority (`mux.rs:573` to `:579`, `vc_priority`), and `select` is called only by the mux (`mux.rs:1165`) | None possible |
| `reassembler.rs:652` `check` guard `map.service == Service::OctetStream` → `true` | Equivalent: `max_sdu_len()` is `None` only for an octet stream (`reassembler.rs:224` to `:229`), so the guard is true wherever it is reached and the arm after it is unreachable | None possible |
| `receiver/uslp.rs:197` and `:219` `\|` → `^` | Equivalent: the VCID joins `(t2 & 0x07) << 3` and `t3 >> 5`, disjoint bits; the count fold joins `count << 8` and one octet, whose low eight bits are zero | None possible |
| `receiver/uslp.rs:199` `bypass` `!= 0` → `== 0` | Equivalent: `bypass` only chooses which of the two counters of a VC `count_vc` advances (`receiver.rs:682` to `:686`); inverted, the same two classes of frames count on the same two counters, and nothing else reads either (`expect_sequence` is reset only by the AOS Cycle Use Flag, `receiver.rs:708`) | None possible |
| `segmenter.rs:953` `next_fdu` `queue_len == 0` → `!=` | Equivalent: `eligible` returns `None` only when `first_sdu` does (`segmenter.rs:927` to `:939`: while sending it returns `first_sdu`, else it returns the first entry that is not an octet stream, as `first_sdu` does), so `first_sdu().is_none()` is true wherever the condition is reached, and the `Err` arm is unreachable | None possible |
| `generator.rs` `pull_from_queue`: `:717` `<` → `<=` and `&&` → `\|\|`, `:719` `>` → `==` and `>=`; `move_queue_to_zone` → `()` (`:749`) | Timeout, a hang: each leaves a pass that moves no octet (`room` 0, or the `tail > 0` branch taken with `tail` 0, or nothing moved), so `fill < zone_len && queue_len > 0` stays true for ever. The `// bound:` comment of the loop states the progress these remove | Acceptable: a sans-I/O engine that loops without progress cannot report it; the run's timeout detects it (VER-025) |
| `segmenter.rs:509` `Entry::end` → 0, → 1 | Timeout, a hang: `eligible` and `first_sdu` step with `at = e.end()` (`segmenter.rs:933` to `:938`, `:795` to `:800`), which then never moves past the first entry | Acceptable, as above |

The ten timeouts of the report are therefore three that the suite now fails by itself (the `Timeout` input mutants of the segmenter, which looped in the round-trip test, not in the engine) and seven genuine hangs of the engine, caught by the run's timeout. The 35 survivors left (28 missed, 7 timeouts) are equivalent or hangs; `ccsds-link` has no test gap open.

## 2026-11-04, branch `m4/wp-8-gates` (M4 WP-8, `ccsds-link`)

`cargo mutants -p ccsds-link --all-features -j 4` (cargo-mutants 27.1.0, local run on a loaded machine, 20 s test timeout): 1 517 mutants: 459 caught, 317 unviable, 4 missed, 737 timeouts. The timeouts were mostly the machine's load (the build took 100 s or more and the suite hit the 20 s limit), not hung engines, and their result was not triaged in WP-8: the maintainer decided (2026-11-04) that WP-8 closes with them untriaged and that they are triaged at WP-9 from the nightly `mutants` report. **Triaged in the [2026-11-05 entry](#2026-11-05-nightly-run-41949461901-m4-wp-9-exit)** from the complete nightly report: 10 timeouts and 56 missed, none of them load. The four survivors:

| Mutant | Verdict | Action |
|---|---|---|
| `access.rs:102` `with_max_sdu_len` `>` → `>=` (the 65 535 limit) | Test gap | Fixed: `generators_engine.rs` accepts 65 535 |
| `extractor.rs:429` `check_capacity` `<` → `<=` (`M` against `MIN_ASSEMBLY`) | Test gap | Fixed: `engine_housekeeping.rs` accepts `M` = 8 |
| `cltu.rs:347` `add_frame` `frames < max_frames` → `<=` | Equivalent: an open unit with `max_frames` frames is closed when its last frame is added, so no open unit holds that many | None possible |
| `common.rs:73` `Occupancy::set` `>` → `>=` | Equivalent: the branch assigns the value it compares equal to | None possible |

## 2026-10-31, branch `m3/wp-7b-gates` (M3 WP-7, `ccsds-cop1`)

`cargo mutants -p ccsds-cop1 --all-features` (cargo-mutants 27.1.0, the whole crate, local run): 243 mutants: 169 caught, 67 unviable, 7 missed, 0 timeouts. Two survivors were a test gap, fixed and re-run (`cargo mutants -p ccsds-cop1 --all-features -F encode_at -F transmission_count`: both caught): `fop1.rs` `Fop1Target::encode_at` without the match arm that adds the octets already used to `Needed` (`a_frame_a_decision_added_is_emitted_again_by_encoding_it` of `fop1::tests` now asserts the `Needed` detail), and `Fop1::transmission_count` replaced by 1 (`a_timeout_counts_the_transmission_of_the_retransmitted_frames`). The other five are equivalent:

| Mutant | Verdict | Action |
|---|---|---|
| `engine.rs:61` `Actions::get` `<` → `<=` | Equivalent: the slots from `len` on are `None` by construction (`push` fills the slot of index `len` only), so `items.get(len)` gives `None` as the `else` arm does | None possible |
| `farm1.rs:89` `longest_cell` and `fop1.rs:154` `fop1_max_actions` `>` → `>=` | Equivalent: the comparison replaces `longest` by a value equal to it | None possible |
| `farm1.rs:511` delete `kind` of the `Context` of a Type-AD frame in `Farm1::step` | Equivalent: the struct update `..idle` supplies `kind: FduKind::Ad`, the value that was deleted | None possible |
| `farm1.rs:512` delete `sequence_number` of the same `Context` | Equivalent: `..idle` supplies V(R), and the only cell of a Type-AD frame that reads the field is E1 (`DeliverFdu` in `Farm1Output::Deliver`), whose event requires N(S) = V(R) (`ad_event`) | None possible |

## 2026-10-27, Nightly run 40437244324 on main 01e380f (M2 release triage)

Full workspace mutation testing across all eight Layer 1 and Layer 2 crates (`ccsds-core`, `ccsds-time`, `ccsds-epp`, `ccsds-spp`, `ccsds-tm`, `ccsds-tc`, `ccsds-aos`, `ccsds-uslp`), run in the nightly workflow (job `mutants`, [run 40437244324](https://github.com/kscharpf/metal-ccsds/actions/runs/40437244324)). Total: 3,080 mutants tested: 2,092 caught, 76 missed, 912 unviable, 0 timeouts.

| Crate | Total | Caught | Missed | Unviable | Timeouts | Status |
|---|---|---|---|---|---|---|
| `ccsds-aos` | 428 | 291 | 10 | 127 | 0 | All 10 missed are equivalent (bitwise disjunction of non-overlapping bitfields; triaged M2) |
| `ccsds-core` | 525 | 317 | 6 | 202 | 0 | All 6 missed are equivalent (CRC / bitwise non-overlapping bitfields; triaged M0) |
| `ccsds-epp` | 220 | 166 | 3 | 51 | 0 | All 3 missed are equivalent (non-overlapping bitfields; triaged M1) |
| `ccsds-spp` | 223 | 148 | 6 | 69 | 0 | All 6 missed are equivalent (non-overlapping bitfields; triaged M1) |
| `ccsds-tc` | 302 | 191 | 11 | 100 | 0 | All 11 missed are equivalent (non-overlapping bitfields; triaged M2) |
| `ccsds-time` | 649 | 512 | 15 | 122 | 0 | All 15 missed are equivalent (calendar/time bitfields and formatting; triaged M0) |
| `ccsds-tm` | 265 | 168 | 15 | 82 | 0 | All 15 missed are equivalent (non-overlapping bitfields; triaged M2) |
| `ccsds-uslp` | 468 | 299 | 10 | 159 | 0 | All 10 missed are equivalent (non-overlapping bitfields; triaged M2) |
| **Total** | **3,080** | **2,092** | **76** | **912** | **0** | **100% viable mutants caught or triaged equivalent (VER-025)** |

*Earlier M0–M3 branch `--in-diff` triage diaries (2026-10-16 to 2026-10-29) are preserved in git history.*
