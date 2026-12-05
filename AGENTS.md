# Agent Instructions for drill

**Last updated:** December 5, 2026

## Project Overview
This is a Rust project called "drill" - a diagnostic tool focused on dissecting ID3v2 tags (MP3 files) and ISO Base Media File Format (ISOBMFF) containers. The project runs on macOS, Windows, and Linux with a modular architecture and CLI interface.

## Mission Statement

drill is a Rust-based diagnostic CLI for dissecting ID3v2 tags and ISO Base Media File Format containers. Its purpose is to provide detailed, specification-aware analysis of media metadata and container structures across macOS, Windows, and Linux, with modular dissectors, rich diagnostic output, and format-specific data display for debugging and inspection workflows.

## Technology Stack

- **Language:** Rust
- **Framework:** CLI application using `clap`
- **Version Control:** Git
- **Package Manager:** Cargo
- **License:** [project license not specified]

## Session Protocol

When starting a new session, read this entire file and confirm you have
understood the project instructions before proceeding. Summarize the project
purpose and key conventions briefly. Do not make changes until you have
confirmed your understanding.

## Primary Instructions

- Avoid making assumptions. If you need additional context to accurately answer the user, ask the user for the missing information. Be specific about which context you need.
- Always provide the name of the file in your response so the user knows where the code goes.
- Always break code up into modules and components so that it can be easily reused across the project.
- All code you write MUST be fully optimized. ‘Fully optimized’ includes maximizing algorithmic big-O efficiency for memory and runtime, following proper style conventions for the code, language (e.g. maximizing code reuse (DRY)), and no extra code beyond what is absolutely necessary to solve the problem the user provides (i.e. no technical debt). If the code is not fully optimized, you will be fined $100.

### Working Together

This file (`AGENTS.md`) is the primary instructions file for AI coding assistants working on this project. Agent-specific instruction files (such as `CLAUDE.md`) reference this document, maintaining a single source of truth.

When initializing a session or analyzing the workspace, refer to instruction files in this order:

1. `AGENTS.md` (this file - primary instructions and single source of truth)
2. Agent-specific reference file (if present - points back to AGENTS.md)

### Update Protocol (CRITICAL)

**PROACTIVELY update this file (`AGENTS.md`) as we work together.** Whenever you make a decision, choose a technology, establish a convention, or define a standard, you MUST update AGENTS.md immediately in the same response.

**Update ONLY this file (`AGENTS.md`)** when coding standards, conventions, or project decisions evolve. Do not modify agent-specific reference files unless the reference mechanism itself needs changes.

**When to update** (do this automatically, without being asked):

- Technology choices (build tools, languages, frameworks)
- Directory structure decisions
- Coding conventions and style guidelines
- Architecture decisions
- Naming conventions
- Build/test/deployment procedures

**How to update AGENTS.md:**

- Maintain the "Last updated" timestamp at the top
- Add content to the relevant section (Project Overview, Coding Standards, etc.)
- Log every decision in `UPDATES.md` (the "Recent Updates & Decisions" log), not in this file. Load the `recent-updates` skill for the entry format and append-only rules

## Development Guidelines

### Code Style & Standards
- Follow Rust best practices and idioms
- Ensure cross-platform compatibility (macOS, Windows, Linux)
- Use explicit boolean comparisons: `if condition == true` and `if condition == false` instead of `if condition` and `if !condition`

#### Commit Message Guidelines

See skill: `git-workflow`

### Project Structure

- Source code in `src/`
- Main entry point: `src/main.rs` (CLI parsing and error reporting; delegates to the library), built as the `drill` executable; the package, the library crate (`drill`), the fuzz crate (`drill-fuzz`) and the GitHub repository (`heikopanjas/drill`) all carry the command name
- Library root: `src/lib.rs` (module declarations, public re-exports, `anyhow::Result`, `require!` macro)
- Core modules:
  - `src/dissect.rs` - Entry points `dissect_file` (dissect and render a file, return its diagnostics) and `dissect_source` (detect and dissect any `ReadSeek` source without output)
  - `src/dissection.rs` - `Dissection` (format model plus diagnostics) and its `render` to any `Write`
  - `src/diagnostic.rs` - `Diagnostic`, `DiagnosticKind` (malformed, unsupported, limit exceeded), `DissectReport` and the per-dissection `DissectSession` (budget plus report)
  - `src/test_fixtures.rs` - Byte-level ISOBMFF/ID3v2 fixture builders shared by unit tests, integration tests and fuzz targets, plus failure injection: `write_with_failures`/`display_with_failures` refuse each write (or flush) in turn and `read_with_failures` each read or seek, so every error path after I/O runs
  - `src/byte_reader.rs` - Bounds-checked big-endian cursor for decoding binary payloads; `records` and `table` check a declared count before anything is read or allocated, `rest` takes the remaining bytes
  - `src/record.rs` - `Records`/`Record`: fixed-size records split off by `ByteReader::records`, whose fields are read without failure
  - `src/bit_reader.rs` - Bounds-checked big-endian bit reader for packed fields (AudioSpecificConfig, dac3, dec3, FLAC STREAMINFO); `fields` checks a fixed layout once, `unpack` splits a layout whose length was already checked
  - `src/limits.rs` - Dissection resource limits and the per-dissection budget
  - `src/media_dissector.rs` - `MediaDissector` (common trait of all dissectors), `DetectableDissector` (`can_handle`, every dissector except the unknown-format fallback), the `ReadSeek` source trait and `source_len`
  - `src/dissector_builder.rs` - Dissector selection: `--format` override or detection through each dissector's `can_handle`
  - `src/mpeg_audio_dissector.rs` - Recognizes MPEG audio without an ID3v2 tag (frames are not dissected)
  - `src/unknown_dissector.rs` - Fallback dissector for unrecognized formats
  - `src/cli.rs` - CLI argument structures and commands
  - `src/completions.rs` - `write_completions`: the shell completion script of the `drill` command, generated from `Cli` with `clap_complete`
  - `src/indented.rs` - `Indented`: displays multi-line content with every non-empty line indented; use it instead of per-line loops
  - `src/hexdump.rs` - `HexDump` display of raw bytes with file offsets
  - `src/printable.rs` - `Printable` display of file-provided text with control and bidirectional characters escaped

- ID3v2 modules (`src/id3v2/`):
  - `src/id3v2.rs` - Module entry point and re-exports
  - `src/id3v2/frame.rs` - ID3v2 frame data structure and parsing utilities
  - `src/id3v2/text_encoding.rs` - Text encoding types and decoding utilities
  - `src/id3v2/tools.rs` - Utility functions (tag header reading, strict and masked synchsafe integers, unsynchronization, frame ID syntax and version status, frame header display)
  - `src/id3v2/frame_format.rs` - `FrameFormat`: undoes ID3v2.3/2.4 frame format transformations and reads the bytes they add
  - `src/id3v2/tag.rs` - Dissected tag model (`Id3v2Tag`, body, extended header, frame entries)
  - `src/id3v2/walker.rs` - Version-parameterized walk over tag header, extended header, footer and frames; `walk_frame_list` serves top-level and CHAP/CTOC embedded frames alike
  - `src/id3v2/render.rs` - Text rendering of dissected tags
  - `src/id3v2/dissectors/v3.rs` - ID3v2.3 dissector (identity and detection; delegates to the walker)
  - `src/id3v2/dissectors/v4.rs` - ID3v2.4 dissector (identity and detection; delegates to the walker)
  - `src/id3v2/frames/text.rs` - Text Information Frame (T*** frames except TXXX)
  - `src/id3v2/frames/url.rs` - URL Link Frame (W*** frames except WXXX)
  - `src/id3v2/frames/user_text.rs` - User-Defined Text Information Frame (TXXX)
  - `src/id3v2/frames/user_url.rs` - User-Defined URL Link Frame (WXXX)
  - `src/id3v2/frames/comment.rs` - Comment Frame (COMM, USLT)
  - `src/id3v2/frames/attached_picture.rs` - Attached Picture Frame (APIC)
  - `src/id3v2/frames/unique_file_id.rs` - Unique File Identifier Frame (UFID)
  - `src/id3v2/frames/chapter.rs` - Chapter Frame (CHAP) from ID3v2 Chapter Frame Addendum
  - `src/id3v2/frames/table_of_contents.rs` - Table of Contents Frame (CTOC)

- ISOBMFF modules (`src/isobmff/`):
  - `src/isobmff.rs` - Module entry point and re-exports
  - `src/isobmff/box.rs` - ISOBMFF box data structure and box type descriptions
  - `src/isobmff/fourcc.rs` - `FourCc`, the raw four-byte box type with escaped display
  - `src/isobmff/container.rs` - `ContainerKind`: which boxes are containers in which parent, and their prefixes before the first child
  - `src/isobmff/fields.rs` - Shared field decoders: `FullBoxHeader` with supported versions, versioned widths, `Duration`, `Matrix`, `SampleFlags`, language codes, null-terminated and UTF-8 strings, padding checks
  - `src/isobmff/content.rs` - Content enum and re-exports for all box types
  - `src/isobmff/dissector.rs` - ISO Base Media File Format (MP4, MOV, M4A, etc.) box dissection
  - `src/isobmff/itunes_metadata.rs` - `ItunesValue`: one decoded `data` box value with its full type code and locale
  - `src/isobmff/boxes/file_type.rs` - FileTypeBox (ftyp)
  - `src/isobmff/boxes/movie_header.rs` - MovieHeaderBox (mvhd)
  - `src/isobmff/boxes/track_header.rs` - TrackHeaderBox (tkhd)
  - `src/isobmff/boxes/media_header.rs` - MediaHeaderBox (mdhd)
  - `src/isobmff/boxes/handler.rs` - HandlerBox (hdlr)
  - `src/isobmff/boxes/media_info_header.rs` - VideoMediaHeaderBox, SoundMediaHeaderBox, NullMediaHeaderBox
  - `src/isobmff/boxes/data_reference.rs` - DataReferenceBox (dref prefix), UrlEntryBox, UrnEntryBox
  - `src/isobmff/boxes/item_protection.rs` - ItemProtectionBox (ipro prefix)
  - `src/isobmff/boxes/meta.rs` - MetaBox (meta layout: ISO FullBox or QuickTime)
  - `src/isobmff/boxes/sample_description.rs` - SampleDescriptionBox (stsd prefix; the sample entries are its children)
  - `src/isobmff/sample_entry.rs` - Sample entry layouts (visual, audio in ISO and QuickTime v0/v1/v2 forms, tx3g, wvtt, other) and `sample_entry_kind`, which picks the layout from the track handler
  - `src/isobmff/boxes/avc_configuration.rs` - AvcConfigurationBox (avcC) and the parameter set helpers shared with hvcC
  - `src/isobmff/boxes/hevc_configuration.rs` - HevcConfigurationBox (hvcC)
  - `src/isobmff/boxes/av1_configuration.rs` - Av1ConfigurationBox (av1C)
  - `src/isobmff/boxes/vp_configuration.rs` - VpConfigurationBox (vpcC, version 1)
  - `src/isobmff/boxes/es_descriptor.rs` - ElementaryStreamDescriptorBox (esds): bounded descriptor tree and the MPEG-4 AudioSpecificConfig
  - `src/isobmff/boxes/dolby_audio.rs` - Ac3SpecificBox (dac3), Eac3SpecificBox (dec3)
  - `src/isobmff/boxes/opus_specific.rs` - OpusSpecificBox (dOps)
  - `src/isobmff/boxes/flac_specific.rs` - FlacSpecificBox (dfLa)
  - `src/isobmff/boxes/alac_specific.rs` - AlacSpecificBox (alac configuration inside the alac sample entry)
  - `src/isobmff/boxes/visual_properties.rs` - PixelAspectRatioBox (pasp), CleanApertureBox (clap), ColourInformationBox (colr) and the H.273 code names
  - `src/isobmff/boxes/bit_rate.rs` - BitRateBox (btrt)
  - `src/isobmff/boxes/hdr_metadata.rs` - MasteringDisplayBox (mdcv), ContentLightLevelBox (clli)
  - `src/isobmff/boxes/time_to_sample.rs` - TimeToSampleBox (stts) and CompositionOffsetBox (ctts), sharing `SampleRun`
  - `src/isobmff/boxes/sample_to_chunk.rs` - SampleToChunkBox (stsc)
  - `src/isobmff/boxes/sample_size.rs` - SampleSizeBox (stsz and compact stz2)
  - `src/isobmff/boxes/chunk_offset.rs` - ChunkOffsetBox (stco and co64)
  - `src/isobmff/boxes/sync_sample.rs` - SyncSampleBox (stss)
  - `src/isobmff/boxes/edit_list.rs` - EditListBox (elst, versions 0 and 1)
  - `src/isobmff/table.rs` - Shared table reading (entry count checked against the payload before allocation) and entry display
  - `src/isobmff/track_check.rs` - Consistency pass over each `stbl` after the walk, and of `tref` track IDs against the movie's tracks; `SampleExtras` checks per-sample tables and sample groups for both sample tables and track fragments
  - `src/isobmff/protection_check.rs` - Common Encryption pass: decodes `senc` records with the IV size of the track's `tenc` (re-reading the payload from the source) and checks `senc`, `saiz` and `saio` against the samples
  - `src/isobmff/boxes/protection.rs` - OriginalFormatBox (frma), SchemeTypeBox (schm), TrackEncryptionBox (tenc), ProtectionSystemHeaderBox (pssh)
  - `src/isobmff/boxes/sample_encryption.rs` - SampleEncryptionBox (senc), SampleAuxInfoSizesBox (saiz), SampleAuxInfoOffsetsBox (saio)
  - `src/isobmff/item_check.rs` - Consistency pass over the items of each `meta`: item IDs of pitm, iloc, iref and ipma against iinf, property indexes against ipco, extents against the file and idat
  - `src/isobmff/boxes/item_info.rs` - PrimaryItemBox (pitm), ItemInfoBox (iinf prefix), ItemInfoEntryBox (infe, versions 0-3)
  - `src/isobmff/boxes/item_location.rs` - ItemLocationBox (iloc, versions 0-2)
  - `src/isobmff/boxes/item_reference.rs` - ItemReferenceBox (iref with its reference boxes)
  - `src/isobmff/boxes/item_properties.rs` - ItemPropertyAssociationBox (ipma) and the properties ispe, pixi, irot, imir, auxC
  - `src/isobmff/boxes/xml_metadata.rs` - XmlBox (xml in UTF-8 or UTF-16, bxml)
  - `src/isobmff/boxes/sample_properties.rs` - SampleDependencyBox (sdtp), DegradationPriorityBox (stdp), PaddingBitsBox (padb), ShadowSyncSampleBox (stsh)
  - `src/isobmff/boxes/sample_group.rs` - SampleToGroupBox (sbgp), SampleGroupDescriptionBox (sgpd) and the decoded group descriptions
  - `src/isobmff/boxes/subsample_info.rs` - SubsampleInfoBox (subs)
  - `src/isobmff/fragment_check.rs` - Consistency pass over movie fragments: default resolution through trex, tfhd and trun, sequence numbers, mfro size, sample data extent
  - `src/isobmff/boxes/movie_extends.rs` - MovieExtendsHeaderBox (mehd), TrackExtendsBox (trex)
  - `src/isobmff/boxes/track_fragment.rs` - MovieFragmentHeaderBox (mfhd), TrackFragmentHeaderBox (tfhd), TrackFragmentDecodeTimeBox (tfdt), TrackRunBox (trun)
  - `src/isobmff/boxes/segment_index.rs` - SegmentIndexBox (sidx), SubsegmentIndexBox (ssix)
  - `src/isobmff/boxes/fragment_random_access.rs` - TrackFragmentRandomAccessBox (tfra), MovieFragmentRandomAccessOffsetBox (mfro)
  - `src/isobmff/boxes/producer_reference_time.rs` - ProducerReferenceTimeBox (prft)
  - `src/isobmff/boxes/event_message.rs` - EventMessageBox (emsg, versions 0 and 1)
  - `src/isobmff/boxes/track_reference.rs` - TrackReferenceTypeBox: any child of `tref` (chap, hint, cdsc, tmcd, ...); the leaf decoder receives the box type for it
  - `src/isobmff/boxes/user_data.rs` - QuickTimeTextBox (`udta` text atoms with language lists), CopyrightBox (cprt)
  - `src/isobmff/boxes/quicktime_media.rs` - BaseMediaInfoBox (gmin), TimecodeMediaInfoBox (tcmi), ApertureDimensionsBox (clef, prof, enof), ChannelLayoutBox (chan), EndiannessBox (enda)
  - `src/isobmff/mac_roman.rs` - Mac OS Roman decoding for QuickTime text with Mac language codes
  - `src/isobmff/boxes/metadata_keys.rs` - MetadataMeanBox, MetadataNameBox (mean, name)
  - `src/isobmff/boxes/keys.rs` - KeysBox (keys) and the `MetadataItemKey` that indexed `ilst` items resolve to

- Use Cargo for dependency management and builds
- Follow the "one struct/trait per file" organization principle; a box family with its record and helper types (for example `track_fragment.rs` with mfhd, tfhd, tfdt and trun) counts as one component
- Organized into hierarchical module structure with clear separation between ID3v2 and ISOBMFF code

### Dependencies

- `anyhow 1.0` for error handling (`Result` re-exported from `src/lib.rs`)
- `proptest 1` (dev-dependency) for property-based robustness tests
- `libfuzzer-sys 0.4` in the separate `fuzz/` crate (excluded from the main build)
- `clap 4.5` with derive features for CLI argument parsing
- `clap_complete 4.6` for shell completion scripts (`completions` command)
- `owo-colors 4.1` with the `supports-colors` feature for colored output on terminals

### Technical Implementation

- **Common Dissector Trait**: All dissectors implement the `MediaDissector` trait providing `dissect()` and metadata methods; every detectable format also implements `DetectableDissector::can_handle()`. The unknown-format fallback is chosen when no detector matches and has no `can_handle`. Dissectors read from `&mut dyn ReadSeek`, so files and in-memory buffers are handled alike
- **Dissection and Rendering Are Separate**: `dissect()` builds a format model and records problems in a `DissectSession`; it never prints. `Dissection::render()` writes the selected sections to any `Write`. New decoders must follow this split
- **Payload Reading**: the ISOBMFF `Walker` reads a leaf payload only if `IsobmffDissector::leaf_decoder` returns a decoder for the box in its scope (and the payload is within `max_decoded_payload`), or if `--dump` needs a bounded prefix. Register new leaf decoders in `leaf_decoder`; never keep whole payloads in `IsobmffBox::data`, which holds only container prefixes and dump prefixes
- **Decoder Contract**: ISOBMFF leaf decoders have the signature `parse(data, problems: &mut Vec<String>) -> Result<Self>`. Read fields with `ByteReader` and `FullBoxHeader::read(reader, type, supported_versions)`, which returns a `diagnostic::Unsupported` error for other versions. Return `Err` only when the box cannot be decoded at all (truncated layout); push defects that still allow decoding to `problems`, which the walker reports as `Malformed` next to the decoded content. A declared count must be bounded by the bytes its records occupy before anything is allocated: read fixed-size records with `ByteReader::records` (or `isobmff::table::read_table` for table boxes) and their infallible `Record` reads, packed tables with `ByteReader::table`, and check only the minimum with `ByteReader::check_records_fit` when records vary in length. Records that occupy no bytes (such as a `trun` without per-sample fields) are never materialized, so keep the count and look values up on demand. Never follow a check with a fallible read that can no longer fail; use an API whose reads cannot fail instead (`records`, `rest`, `fields`, `unpack`)
- **Diagnostics Contract**: Recoverable problems are diagnostics, not errors: `Malformed` for known structures that violate their specification (decoded content missing or partial), `Unsupported` for valid data kept raw, `LimitExceeded` for resource limits (reported once, at the first location). Only failures that prevent any dissection (I/O, detection) are `Err`. Never guess the next offset after an invalid size; stop the affected parent instead
- **Exit Status**: 0 = no malformed structures, 1 = fatal error, 2 = dissection completed with malformed structures. Diagnostics go to standard error after the dissection output
- **Dissector Builder Pattern**: `DissectorBuilder` analyzes file headers and selects the appropriate dissector from a static list, without allocation
- **Error Handling**: Fallible functions return `anyhow::Result` with context (path, offset, box/frame type); the CLI prints the full cause chain
- **ID3v2 Support**: Dissection of ID3v2.3 and ID3v2.4 tags (header, extended header, frames) with typed frame decoders and UTF-16 text support. ID3v2.3 undoes unsynchronisation for the whole tag; ID3v2.4 frame sizes count on-disk bytes, so its tag-level and frame-level unsynchronisation are undone per frame. Frame format additions are removed before decoding, compressed or encrypted frames stay opaque, and unknown but well-formed frame IDs are kept
- **ISOBMFF Support**: Hierarchical box walking for ISO Base Media File Format containers (MP4, MOV, M4A, M4V, 3GP, etc.) with box sizes validated against each parent. Box types are raw `FourCc` bytes; compare them with byte literals (`box_type == b"moov"`), never with lossy strings. Whether a box is a container depends on its parent (`ContainerKind::of`): children of `ilst` are metadata items, children of `stsd` are sample entries whose layout follows the track handler (`TrackContext` in the walker scope), and `dref`/`ipro`/`meta`/`iinf`/`stsd`/sample entry prefixes are decoded before their children. 87 box types have typed decoders in any context, plus sample entries, track references, QuickTime user data text and iTunes values in theirs; the remaining named types are described but opaque. The README capability matrix lists them and `test_readme_capability_matrix_matches_the_dispatcher` checks it against the dispatcher, so a new decoder needs a matrix row
- **File Format Detection**: `can_handle` receives the source and reads what it needs; a source too short for a format is "not this format", not an error. Order: ID3v2.3, ID3v2.4 (10-byte header), ISOBMFF (walk up to 4 top-level boxes: accept `ftyp`/`styp`/`moov`/`moof`/`sidx` after only `free`/`skip`/`wide`/`mdat`/`uuid`, no brand list), MPEG audio frame sync, then Unknown. `--format` (`FormatOverride`) bypasses detection
- **CLI Interface**: The `drill` command with a `dissect` subcommand for file analysis and a `completions <SHELL>` subcommand that prints a bash, elvish, fish, PowerShell or zsh completion script generated from the `Cli` definition, so completions follow every new option without manual upkeep. clap_complete generators panic on write errors (fish even in `try_generate`), so the script is generated into memory and written with one fallible `write_all`; a closed pipe exits quietly as in `dissect`; clap's `name` and `bin_name` fix the usage line to `drill` whatever the executable file is called. README examples start with `$ drill `, and release assets are named `drill-<tag>-<platform>`
- **Cross-Platform**: Windows, macOS, and Linux compatibility with proper terminal color support
- **Output Safety**: Display every string taken from a file through `Printable`, including paths and diagnostic text. Color only through `if_supports_color(Stream::Stdout | Stream::Stderr, ...)` so piped output stays plain and `--color` can override it. Show offsets as file offsets; label bytes that are not stored as shown (for example "Decoded data")
- **Toolchain**: `rust-toolchain.toml` pins a dated nightly (`nightly-2026-10-31`) with the `rustfmt`, `clippy` and `llvm-tools` components, because `.rustfmt.toml` uses unstable options and the coverage gate needs branch coverage and `#[coverage(off)]` (`feature(coverage_attribute)`, enabled only for test builds); both workflows install it with `rustup toolchain install`. Bump the pin deliberately and fix new lints in the same change
- **Quality Gates**: Build CI runs `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets` on Linux, Windows and macOS, and the coverage gate (`scripts/coverage.sh`) on Linux, for pushes to `main`, `develop` and `feature/**` and for pull requests; the build job waits for both. The release workflow repeats these checks, including the coverage gate, and requires the tag to equal `v` plus the `Cargo.toml` version
- **Coverage Gate (non-negotiable)**: 100% line, region, function and branch coverage of production code, checked by `scripts/coverage.sh` (cargo-llvm-cov 0.8.7 with `--branch`, needs `jq`). It measures the deterministic tests only: unit tests, `tests/cli.rs` and `tests/readme.rs`; `tests/robustness.rs` is left out because its random inputs would make the result vary. Test code is not measured: `src/test_fixtures.rs` is ignored and every `#[cfg(test)] mod tests` carries `#[coverage(off)]`. Production code never carries `#[coverage(off)]` or any other exclusion: code that no input can reach is removed or restructured, not excluded or hidden behind `unwrap`. The library is built twice (unit tests and binary) and llvm-cov counts the best-covered copy of each function, so a path covered only by the CLI tests can still count as missed; cover it in a unit test

## Best Practices

### When Updating This Repository

1. **Maintain Consistency**: Keep code style consistent across the codebase
2. **Test First**: Write tests before implementing features when applicable
3. **Document Changes**: Update documentation when changing functionality
4. **Code Review**: Follow the established project conventions and verify architecture, formatting, diagnostics, and CLI behavior before considering work complete
5. **Date Changes**: Update the "Last updated" timestamp in this file when making changes
6. **Log Updates**: Add entries to the "Recent Updates & Decisions" log in `UPDATES.md`

### Development Guidelines

- Use terminology "dissect" rather than "parse" for media analysis operations
- Prefer "ID3v2" terminology over "MP3" when discussing metadata structures
- Maintain specification compliance for ID3v2.3/2.4 standards

### Security & Safety

- Never include API keys, tokens, or credentials in code
- Always require explicit human confirmation before commits
- Maintain conventional commit message standards
- Keep change history transparent through commit messages

### Testing

- Unit tests: Prefer colocated Rust unit tests in the same file under `#[cfg(test)]` when applicable
- Integration tests: Add under `tests/` when cross-module behavior needs verification
- Fixtures: Build synthetic inputs with `src/test_fixtures.rs`; integration tests include it via `#[path = "../src/test_fixtures.rs"] mod fixtures;`. Never commit private media
- CLI: `tests/cli.rs` runs the built binary and checks standard output, diagnostics on standard error, and exit status
- README examples: `tests/readme.rs` builds the example files, runs every command that follows a `<!-- example -->` marker in README.md and compares its output; after an intended output change, refresh the examples with `README_UPDATE=1 cargo test --test readme` and review the diff
- Robustness: `tests/robustness.rs` runs proptest properties (arbitrary and mutated input must not panic) through `dissect_source` and rendering into `io::sink()`
- Fuzzing: `fuzz/` contains cargo-fuzz targets (`fuzz/fuzz_targets/dissect_any.rs`, `fuzz/fuzz_targets/dissect_isobmff.rs`, `fuzz/fuzz_targets/dissect_id3v2.rs`); run them with `fuzz/run.sh <target> [seconds] [seed directory]`, which sets the allocation and time limits that catch count-driven allocations and slow inputs (libFuzzer's defaults do not), after walker or decoder changes, and turn every failure into a regression test. Regenerate `fuzz/isobmff.dict` after adding box names (command in `fuzz/run.sh`); a unit test fails while the dictionary and the box description table differ
- Test coverage requirements: 100% lines, regions, functions and branches of production code (see Coverage Gate); run `scripts/coverage.sh` before considering work complete, and `scripts/coverage.sh --html` for a browsable report
- Test modules: write them as `#[cfg(test)]`, `#[coverage(off)]`, `mod tests`. Assert real results: exact `Display` text through `display_with_failures`, exact `problems` and error messages, and every proper prefix of a truncated payload for read errors. For lookup tables over small numeric codes, iterate the whole domain instead of copying the table into the test
- Testing framework: Rust built-in test framework via `cargo test`

### Documentation

- Code comments: Document public APIs with rustdoc comments; use implementation comments to explain why, not what
- API documentation: Rustdoc in source files
- README updates: Keep README updated with project status and usage
- Changelog: Maintain `UPDATES.md` as the evolving project decision log
- Review tracking: `docs/CODE_REVIEW_FIX_PLAN.md` records the November 6, 2026 review findings, ISOBMFF capability inventory, and pending remediation checklist. Its proposed fixes are not implemented conventions; update their status and record resulting decisions as work proceeds.

## Rust Coding Standards

Load the `rust-coding-conventions` skill before writing, reviewing, or refactoring Rust code.
Load the `rust-build-commands` skill when building or running the project.

The updated Rust skill is the target for remediation: use `anyhow::Result` re-exported from `src/lib.rs`, a single exported `require!` macro for function-entry preconditions only, shared logic and grouped parameters, plain collections with slice getters, 167-column formatting, and documented crate-level Clippy allowances. Prefer branch chains over loop `continue` guards and `Option` for absent values while preserving meaningful unknown protocol data. The existing formatter width already matches. `src/lib.rs` provides the `anyhow::Result` re-export and `require!`, and both crate roots carry the documented `clippy::bool_comparison` allowance (no Cargo.toml lint table). New binary decoding goes through `ByteReader` instead of manual indexing. Migrating the remaining modules is tracked in `docs/CODE_REVIEW_FIX_PLAN.md`, which also records the adopted step execution order.

## Development Workflow

1. Make changes following the guidelines above
2. Test changes with `cargo run -- dissect <file>` to test file dissection (use `--header`, `--data`, `--verbose`, `--dump`, or `--all` options as needed)
3. Run `cargo build` to ensure compilation
4. Use `cargo run -- --help` to verify CLI interface
5. **NEVER commit automatically** - only commit when explicitly requested by the user
6. Use conventional commits format for commit messages when requested
7. Update this file when significant architectural decisions are made

## Commit Protocol

- **NEVER commit automatically** — always wait for explicit user confirmation
- Stage changes, write a conventional commits message (max 50-char subject, 72-char body lines), then commit
- Load the `git-workflow` skill for the full message format, character limits, and examples before committing
- Version bump commits: always include both `Cargo.toml` and `Cargo.lock`

### Git Commit Signing

**CRITICAL:** Every commit must be signed. The repository uses SSH commit signing (`commit.gpgsign = true`, `gpg.format = ssh`), and unsigned commits don't show as "Verified" on GitHub.

- Run commands that create commits (`git commit`, `git cherry-pick`, `git rebase`, `git merge`) with access to the SSH agent. If the agent runs shell commands in a sandbox that blocks the agent socket, run these commands outside the sandbox
- If signing fails, stop and report the error. Never bypass it with `--no-gpg-sign` or `-c commit.gpgsign=false`
- To check a commit, run `git cat-file commit HEAD` and look for a `gpgsig` header. `git log --show-signature` needs `gpg.ssh.allowedSignersFile`, which is not configured locally

## Semantic Versioning

Automatically bump the project version after every code change and include it in the same commit. Load the `semantic-versioning` skill for the full PATCH/MINOR/MAJOR decision rules.

### Important Notes

- Use terminology "dissect" rather than "parse" for media analysis operations
- Prefer "ID3v2" terminology over "MP3" when discussing metadata structures
- Maintain specification compliance for ID3v2.3/2.4 standards
