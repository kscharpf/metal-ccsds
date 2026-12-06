# ccsds-link

Sans-I/O sending and receiving engines for CCSDS packets and frames: packet-to-frame generation, Master and Virtual Channel multiplexing, frame demultiplexing, packet extraction, and segmentation and reassembly.

## Where it sits

Layer 2 (engines) of the [architecture](../../docs/01-architecture.md) §2. It depends on `ccsds-core`, and on each of `ccsds-spp`, `ccsds-epp`, `ccsds-tm`, `ccsds-tc`, `ccsds-aos`, and `ccsds-uslp` only with the feature of the same name. The packet engines (`PacketGenerator`, `PacketExtractor`, `MapSegmenter`, `MapReassembler`) build with either `spp` or `epp`, or both, and compile no code of the codec not selected (GEN-009): a packet of an absent PVN is refused at `SubmitPacket`, and an absent PVN or idle kind at configuration. Using `PacketGenerator` or `PacketExtractor` with USLP requires `epp`, because USLP fills a fixed-length data field with an Encapsulation Idle Packet (LNK-013, LNK-063); `MapSegmenter` and `MapReassembler` over USLP serve variable-length frames and build with `spp` alone. `PacketGenerator`, `PacketExtractor`, `ChannelMux`, `AccessGenerator`, and `BitstreamGenerator` select their frame protocol (`tm`, `aos`, `uslp`) via closed protocol enums (`LNK-001`); `MapSegmenter` and `MapReassembler` serve `tc` or `uslp`; `CltuPacker` needs no codec feature.
