# Recent Updates & Decisions

This file is the append-only log of project decisions and notable changes, maintained by coding agents following the `recent-updates` skill. Everything below the marker line is user-owned history: slopctl never overwrites it during init or merge.

<!-- {changelog} -->

### 2026-12-05 (v5.0.2, sample entry descriptions, 13:05 CET)

- added descriptions for the ac-4, mha1 and mhm1 sample entries, which were decoded but shown without a name; the readme counts 274 named box types and fuzz/isobmff.dict was regenerated with the three codes
- rationale: every sample entry format with a decoded layout should also be named in the output
- version bump: 5.0.1 to 5.0.2 (PATCH - output naming addition, no interface change)

### 2026-12-05 (v5.0.1, current limitations review, 12:40 CET)

- the fragment check resolves the implicit base of the first track fragment of a moof to the start of the moof, as iso 14496-12 8.8.7.1 defines, so sample data beyond the file is reported for it too; later track fragments without a base stay unresolved
- the readme current limitations no longer claim that id3v2.2 tags are recognized (they are reported as unknown), list tmcd among the decoded sample entries, note that other entries show their data reference index, and state that seig descriptions are decoded but their iv size is not applied to senc records
- the capability matrix lists the ac-4, mha1 and mhm1 sample entries, and its test now also fails for a sample entry format the code decodes but the matrix does not list; the format codes are read from sample_entry.rs because not all of them are named box types
- rationale: the limitations section and the matrix had drifted from the code; the first track fragment was left unchecked although its base is fully defined
- version bump: 5.0.0 to 5.0.1 (PATCH - bug fix in a consistency check and documentation corrections)

### 2026-12-05 (v5.0.0, project renamed to drill)

- the package and library crate are now drill instead of the-drill and the_drill, and the fuzz crate is drill-fuzz; every use the_drill path, both lock files and the temporary file prefixes in the tests follow
- the bin entry in Cargo.toml is gone, because the default binary of a package named drill is already drill
- the github repository is now heikopanjas/drill: the readme clone instructions and the git origin url follow; the readme and agents headings, the agents overview and the lib.rs doc comment name the project drill
- unchanged: the readme fixture text inside the drill and the drill podcast is sample data, and the probe record in docs/CODE_REVIEW_FIX_PLAN.md keeps the-drill as original evidence
- a local coverage target built before the rename keeps stale the_drill objects that cargo llvm-cov clean --workspace no longer removes; run a full cargo llvm-cov clean once
- rationale: completes the 4.0.0 rename so the command, crate and repository share one name; reverses the 4.0.0 decision to keep the project name for the package, library, fuzz crate and repository
- version bump: 4.1.0 to 5.0.0 (MAJOR - code using the library must change the_drill to drill)

### 2026-12-04 (v4.1.0, shell completions command, 17:30 CET)

- added drill completions <SHELL> for bash, elvish, fish, powershell and zsh; the script is generated from the clap Cli definition by clap_complete 4.6 in the new src/completions.rs (write_completions)
- the script is generated into memory and then written and flushed, so write errors become anyhow errors and a closed pipe exits quietly like dissect; the clap_complete generators panic on write errors, fish even in try_generate
- main.rs dispatches both subcommands and shares one error report; the readme documents loading the scripts and tests the completions help as an example
- rationale: completions derived from the command definition stay in sync with every new option without manual upkeep
- version bump: 4.0.0 to 4.1.0 (MINOR - new command, backward compatible)

### 2026-12-04 (v4.0.0, binary renamed to drill, 17:01 CET)

- the executable is now drill instead of the-drill: a bin entry in Cargo.toml, the clap name and bin_name, the cli and readme tests, readme examples and the binary paths and release asset names in both workflows
- the package, the library crate (the_drill), the repository and the fuzz crate keep the project name
- rationale: a short command is easier to type; the project name stays unchanged elsewhere
- version bump: 3.14.3 to 4.0.0 (MAJOR - scripts and users invoking the-drill must switch to drill)

### 2026-12-04 (v3.14.3, 100 percent coverage gate, 16:49 CET)

- added a non-negotiable release gate: scripts/coverage.sh fails unless every line, region, function and branch of production code is covered (cargo-llvm-cov with branch coverage); build ci runs it on linux before the build job and the release workflow before building binaries; rust-toolchain.toml now installs llvm-tools
- the gate measures the deterministic tests (unit, cli, readme examples); the proptest robustness tests are left out so the result never depends on random inputs
- test code is not measured: src/test_fixtures.rs is ignored and every test module carries #[coverage(off)], because a passing test never takes its own assertion failure branches; production code never carries an exclusion
- code that no input could reach was removed instead of excluded: ByteReader gained records, table and rest, src/record.rs adds infallible Record reads after the count check, BitReader gained fields and unpack and lost flag, box headers split with split_first_chunk, and the unused DissectorBuilder::new and Default are gone
- can_handle moved to a DetectableDissector trait, since the unknown-format fallback is chosen when nothing is detected and never needed it
- added failure injection to the fixtures (write_with_failures, display_with_failures, read_with_failures) so every error path after a write, flush, read or seek runs, with exact output assertions; about 285 new tests, including spec-derived id3v2 frame ids and a check that fuzz/isobmff.dict matches the box description table
- fixed: the elst media rate is a 16.16 fixed-point value; it was decoded as an integer plus a signed fraction, so 2.5 showed as 1.50
- changed only for truncated input: dac3, dec3 and avcC report the size of the whole fixed field group instead of the first missing field
- fuzz/run.sh no longer fails on macOS for the id3v2 target, whose empty dictionary array bash 3.2 treated as unbound; a two-minute run of each target after the restructuring found no crash, timeout or out-of-memory
- rationale: a hard gate keeps every decoder path and every diagnostic tested, and the dead paths it exposed were removed rather than hidden
- version bump: 3.14.2 to 3.14.3 (PATCH - bug fix, internal restructuring and test tooling without new features)

### 2026-11-06 (v3.14.2, tested readme examples and capability matrix, 18:47 CET)

- readme output examples are now produced by the binary: tests/readme.rs builds the example files, runs every command after an example marker and compares the output; README_UPDATE=1 refreshes them
- added a capability matrix to the readme that a unit test checks against the dispatcher, a resource limits section, and corrected installation, limitation and specification notes
- id3v2 frame content is indented below its frame line, chap and ctoc frames show their title with --dump, and a blank line separates decoded content from raw data in every layout
- the usage line always names the program the-drill, also for renamed and windows binaries; the --verbose help describes the hidden boxes instead of an outdated list; the keys box has a description
- rationale: step 16b of the review fix plan, which completes the plan; examples and capabilities can no longer drift from the code
- version bump: 3.14.1 to 3.14.2 (PATCH - documentation, output layout and help text corrections)

### 2026-11-06 (v3.14.1, dedicated fuzzing pass, 18:38 CET)

- ran all three fuzz targets for 30 minutes each with four workers (40 million isobmff, 29 million any-format and 85 million id3v2 inputs): no crash, timeout or out-of-memory
- seeded the isobmff and any-format targets with the real-world fixtures of steps 12 to 14 and a dictionary of all 270 named box types; the grown corpus covers every new box family
- added fuzz/run.sh with a 10 second timeout and a 1 gib allocation limit, and fuzz/isobmff.dict; with these limits the step 12 build fails at once on the trun count input fixed in 3.12.0, which libfuzzer's default limits let through
- rationale: dedicated fuzzing step after the review fixes, replacing the per-step runs
- version: unchanged at 3.14.1 (fuzzing tooling and documentation only)

### 2026-11-06 (v3.14.1, conventions cleanup, 18:03 CET)

- applied the remaining conventions to older code: explicit boolean comparisons, require! for function-entry guards in the id3v2 frame decoders, # Errors sections on every public function returning Result, doc comments moved from use lines to their types, and an explicit import list instead of content::*
- extracted `Indented` (src/indented.rs) and `EmbeddedFrameHeading`, which replace four indented-content loops and two embedded frame headings
- decision: a box family with its record and helper types counts as one component for the one-struct-per-file rule (agreed for step 15)
- measured an hour-long mp4 with 90000 samples and its 360-fragment form: a full verbose dissection takes about 0.01 s and 4 to 11 mb, so no performance change was made
- rationale: step 15 of the review fix plan; golden output of every fixture is unchanged
- version bump: 3.14.0 to 3.14.1 (PATCH - internal cleanup without behaviour change)

### 2026-11-06 (v3.14.0, track references and quicktime structures, 17:55 CET)

- every child of tref is decoded as a track reference type box instead of only chap, and the referenced track ids must exist in the movie; leaf decoders now also receive their own box type
- added decoders for quicktime udta text atoms (language lists, utf-8 for packed iso codes and mac os roman for roman-script mac language codes, with the table generated from python's mac_roman codec), cprt, gmin, tcmi, clef, prof, enof, chan and enda, and the tmcd timecode sample entry; gmhd and tapt are containers
- a timecode entry may end with up to 7 zero bytes, such as the empty 16-bit source reference size ffmpeg writes, which are kept as padding instead of a truncated child box
- rationale: step 14 family h of the review fix plan, which completes step 14; uuid-specific formats stay opaque until there is demand
- version bump: 3.13.0 to 3.14.0 (MINOR - new decoded output and checks)

### 2026-11-06 (v3.13.0, advanced sample tables and sample groups, 17:47 CET)

- added typed decoders for sdtp, stdp and padb (whose sample count follows from their size), stsh, subs, sbgp and sgpd; roll, prol, rap, sync, tele and seig group descriptions are decoded, and version 0 or 2 descriptions of other types stay opaque because their length is not stored
- sample tables and track fragments check these tables against their sample count and resolve sbgp group indexes against the sample table's own sgpd, the fragment's own sgpd (indexes above 0x10000) or the track's sgpd
- the boxes shown only with --verbose are now one constant list in the dissector
- rationale: step 14 family g of the review fix plan; compared with ffprobe on ffmpeg files; family h remains
- version bump: 3.12.0 to 3.13.0 (MINOR - new decoded output and checks)

### 2026-11-06 (v3.12.0, item metadata boxes, 17:27 CET)

- added typed decoders for pitm, infe (versions 0 to 3), iloc (versions 0 to 2, field widths validated), iref (with its version-dependent reference boxes), ipma, ispe, pixi, irot, imir, auxC, xml and bxml; iinf is a container with a decoded prefix, iprp and ipco are containers
- added src/isobmff/item_check.rs: item ids of pitm, iloc, iref and ipma must have a unique infe entry, ipma property indexes must exist in ipco, and file and idat extents must fit
- fixed a resource exhaustion from 3.9.0: a trun without per-sample fields (and a senc without ivs and subsamples) allocated one record per declared sample, so a 50-byte file declaring 4294967295 samples did not finish; such records are no longer materialized, the protection checks look sizes up on demand, and iloc rejects several extents without fields
- rationale: step 14 family f of the review fix plan; checked against apple heic files written by sips (tile grid, idat, alpha auxiliary item) and ffmpeg avif files; families g and h remain
- version bump: 3.11.0 to 3.12.0 (MINOR - new decoded output and checks)

### 2026-11-06 (v3.11.0, common encryption boxes, 16:43 CET)

- added typed decoders for frma, schm, tenc (versions 0 and 1 with pattern and constant iv), pssh (versions 0 and 1 with key ids and well-known system names), senc, saiz and saio
- added src/isobmff/protection_check.rs: senc records are decoded after the walk with the per-sample iv size of their track's tenc, then the senc sample count and subsample totals, the saiz sizes and a single saio offset are checked against the samples
- rationale: step 14 family e of the review fix plan; families f (items), g (advanced tables) and h (references and legacy formats) remain, one per session
- verified on ffmpeg cenc-aes-ctr output; the check reports a defect in ffmpeg 9.0.2 fragmented output, where the audio senc and saiz of later fragments also hold the earlier fragments' samples and ffmpeg itself decrypts those samples wrongly
- version bump: 3.10.0 to 3.11.0 (MINOR - new decoded output and checks)

### 2026-11-06 (v3.10.0, sample entries and codec configuration, 16:32 CET)

- fixed f16: `stsd` is a container; its sample entries take the visual or audio layout from the track handler (`vide`, `soun`), with format codes only as a fallback, and their configuration boxes are walked as children; audio entries support the iso v0/v1 and quicktime v0/v1/v2 layouts, including the quicktime `wave` extension
- added typed decoders for avcC, hvcC, av1C, vpcC, esds (bounded descriptor tree with the aac audiospecificconfig), dac3, dec3 (with the atmos extension), dOps, dfLa, alac, pasp, clap, colr, btrt, mdcv and clli, and a shared `BitReader` for packed fields
- fixed f26 labels: `mp4a` names its codec through esds instead of claiming aac, `dvhe` no longer claims profile 8, the avc variants describe in-band parameter sets and extractors; added names for prores, quicktime pcm, dOps, dfLa, wave, chan and enda
- avcC reads the chroma and bit depth fields for every profile except baseline, main and extended, as current editions of iso/iec 14496-15 do; found with an ffmpeg high 4:4:4 file
- rationale: step 13 of the review fix plan; decoded values were compared with ffprobe on ffmpeg-generated files for every codec family
- version bump: 3.9.0 to 3.10.0 (MINOR - new decoded output; malformed sample entries that were silently accepted are now reported)

### 2026-11-06 (v3.9.0, fragmentation and indexing boxes, 16:10 CET)

- added typed decoders for mehd, trex, mfhd, tfhd, tfdt, trun, sidx, ssix, tfra, mfro, prft and emsg; optional fields follow their flags and versions, trun data offsets and version 1 composition offsets are signed, and undefined tfhd/trun flags are reported as malformed
- added `SampleFlags` to decode trex, tfhd and trun sample flags, and src/isobmff/fragment_check.rs to resolve sample defaults through trex, tfhd and trun and check track ids, sequence numbers, the mfro size and the sample data extent
- trun, tfra and ssix entries are listed only with `--verbose`, like the sample tables; a media segment starting with `styp` shows it in the header section
- rationale: step 12 of the review fix plan (coverage b/c); decoded values were compared with ffprobe on ffmpeg-generated fragmented mp4, ismv and dash segments
- version bump: 3.8.0 to 3.9.0 (MINOR - new decoded output)

### 2026-11-06 (v3.8.0, trustworthy output, 22:05 CET)

- fixed f21: id3v2 frame, padding and diagnostic offsets are absolute file offsets (id3v2.3 unsynchronised tags are mapped back to the file); frame headers show their size bytes as stored, dumps start at file offsets, and data whose unsynchronisation was undone is labelled "decoded data"
- fixed f22: colors are used only on terminals, with a new `--color auto|always|never` option; control and bidirectional characters in file-provided text, paths and diagnostics are escaped; a closed output pipe ends quietly with exit status 0
- one `HexDump` display (src/hexdump.rs) writes dumps without per-byte allocations and replaces three hexdump call styles and the duplicated embedded-frame dump
- added src/printable.rs for safe text display; enabled the owo-colors `supports-colors` feature
- rationale: offsets and dumps did not match the file, and output could carry terminal escape sequences from metadata or color codes into files and pipes
- version bump: 3.7.0 to 3.8.0 (MINOR - new option and changed offsets in the output)

### 2026-11-06 (v3.7.0, id3v2 frame flags, unknown frames and footer, 21:20 CET)

- fixed f19: id3v2.4 per-frame and tag-wide unsynchronisation are undone per frame, so following frames keep their on-disk boundaries; group, encryption and data length additions (and the id3v2.3 decompressed size) are removed before decoding instead of being read as content; compressed or encrypted frames are reported as unsupported
- fixed f20: frame ids must be uppercase a-z and 0-9; frames defined only for the other version or not defined are kept and reported as unsupported, experimental x/y/z frames silently; embedded chap/ctoc frames follow the same rules and no longer stop at an unknown id
- non-synchsafe frame sizes, non-zero padding, footer mismatches, padding next to a footer and inconsistent extended header contents are reported as malformed
- top-level and embedded frames share one frame list walker (src/id3v2/walker.rs) and one format decoder (src/id3v2/frame_format.rs)
- rationale: valid frames were split, dropped or decoded from the wrong bytes
- version bump: 3.6.0 to 3.7.0 (MINOR - frames formerly dropped are shown, new header and footer output)

### 2026-11-06 (v3.6.0, metadata values and on-demand payloads, 20:40 CET)

- fixed f15: every itunes `data` value of an item is decoded with its full 24-bit type code and locale; apple's fixed-width integer and float types are supported, unknown or implicit types are shown as binary instead of lossy text, and odd-length utf-16 is reported
- fixed f16 (metadata part): `keys` boxes are decoded and `mdta` items addressed by index are resolved to their key names; unknown indexes are malformed
- fixed f14: leaf payloads are read only when a decoder needs them (up to 64 mib) or for `--dump`, which keeps at most 4 kib per box (128 bytes for images) and says when it is cut; the blanket 1 mib cutoff is gone, so large tables and artwork are decoded, and `mdat` is never read except for a dump
- values now appear under their `data` box instead of on the item line
- rationale: metadata lost repeated, localized and typed values, and memory scaled with every small payload in the file
- version bump: 3.5.0 to 3.6.0 (MINOR - new decoded values and output layout)

### 2026-11-06 (v3.5.0, sample and edit table decoding, 19:55 CET)

- fixed f11: stts, stsc, stsz, stco, co64 and elst decode every record instead of only the entry count; a declared count that does not fit the payload is malformed instead of silently accepted
- added ctts (signed offsets in version 1), stss and stz2 (4, 8 and 16-bit compact sizes); elst supports version 1 with signed 64-bit media times
- added a track consistency pass (src/isobmff/track_check.rs) for sample counts, the chunk mapping, description indexes and chunk offsets beyond the file
- tables show totals and the first 10 entries; split sample_table.rs into one file per box family with shared table helpers (src/isobmff/table.rs)
- rationale: the tables are the basis for any timing or offset analysis and must be complete and checked
- version bump: 3.4.0 to 3.5.0 (MINOR - new boxes, decoded records and consistency diagnostics)

### 2026-11-06 (v3.4.0, validated header and string decoders, 19:25 CET)

- fixed f12: isobmff header decoders check their complete layout per version (mvhd now needs its full 100/112 bytes and shows matrix and next track id), and unknown versions are reported as unsupported instead of being read as version 0
- zero timescales no longer produce nan durations, all-ones durations show as unknown, and invalid language codes, zero track ids and wrong vmhd flags are reported as malformed next to the decoded fields
- fixed f13: unterminated or non-utf-8 strings, bytes after them, and partial ftyp brands or chap track ids are reported instead of silently trimmed or dropped; hdlr reads quicktime counted names
- added src/isobmff/fields.rs with shared field decoders and an `Unsupported` error marker that the report classifies as unsupported
- rationale: decoders accepted truncated or unknown layouts and hid encoding defects
- version bump: 3.3.0 to 3.4.0 (MINOR - new output fields and diagnostics)

### 2026-11-06 (v3.3.0, structural format detection, 18:40 CET)

- fixed f10: isobmff is detected by walking the first top-level boxes instead of requiring `ftyp` first with a listed brand; leading free boxes, any brand such as avif, extended-size ftyp, fragment segments and old mov files are now recognized
- files shorter than a format's header are "unknown" instead of failing detection; a minimal 10-byte id3v2 tag is detected
- mpeg audio without an id3v2 tag is reported as mpeg audio instead of id3v2.3
- added `--format id3v2.3|id3v2.4|isobmff` to bypass detection
- `can_handle` now receives the source, so each dissector reads only what it needs
- rationale: valid files were rejected or mislabelled by a fixed 12-byte check and a brand allowlist
- version bump: 3.2.0 to 3.3.0 (MINOR - new option and broader detection)

### 2026-11-06 (v3.2.0, box identity and container prefixes, 18:05 CET)

- fixed f06: the dref prefix is decoded (it was unreachable before) and its entry count is checked against the entries present
- fixed f07: ipro children start after its 6-byte prefix; the protection count is checked
- fixed f08: meta is read in the quicktime layout (first child hdlr) and the iso fullbox layout, and an empty meta is malformed; children of ilst are metadata items whatever their type, while item codes elsewhere are leaf boxes; mean and name use the itunes layout only inside freeform ---- items
- fixed f09: box types are kept as raw bytes and binary codes are shown escaped instead of as `?`; uuid user types are part of the 24 or 32-byte header and shown in the output
- container decisions live in one table (src/isobmff/container.rs), replacing the separate container and itunes item lists
- rationale: the walker misread several real-world layouts and could not tell distinct binary keys apart
- version bump: 3.1.0 to 3.2.0 (MINOR - new decoded fields and container handling in the output)

### 2026-11-06 (v3.1.0, diagnostics and exit status contract, 17:20 CET)

- fixed f05: malformed boxes and frames are no longer silently shown as successful; they produce diagnostics on standard error with their path and offset
- new exit status contract: 0 = no malformed structures, 1 = file could not be dissected, 2 = dissection completed with malformed structures; unsupported content and resource limits only warn
- dissection builds a model and never prints; `Dissection::render` writes to any writer, so tests and fuzzers run without stdout
- an invalid isobmff box size now ends only its parent instead of aborting the whole dissection; earlier boxes and the parent's siblings are shown
- merged the duplicated id3v2.3/2.4 dissectors into one walker, model and renderer (about 1,000 lines removed)
- `--data` no longer prints the raw id3v2 tag header bytes
- added cli integration tests (tests/cli.rs) for output, diagnostics and exit status; fuzzed the new pipeline for 6.3 million runs without failures
- rationale: a diagnostic tool must distinguish decoded, unsupported and malformed content, and scripts need a reliable status
- version bump: 3.0.5 to 3.1.0 (MINOR - new exit status and diagnostics output); treat it as breaking if scripts relied on exit 0 for malformed files, which previously also crashed with 101 or exited 1 on some inputs

### 2026-11-06 (v3.0.5, ci quality gates and honest readme, 16:10 CET)

- pinned the toolchain to nightly-2026-10-31 in rust-toolchain.toml; both workflows install it with `rustup toolchain install` instead of an unpinned nightly
- build ci now also runs for main and pull requests to main, and runs `cargo test --locked --all-targets` on linux, windows and macos instead of linux only
- the release workflow runs fmt, strict clippy and tests before building, tests on every release os, and rejects tags that do not equal the cargo.toml version
- replaced readme and agents.md overclaims (complete compliance, streaming analysis, macroman support, frame flag handling, brand and box counts) with measured statements and a current limitations section
- rationale: release builds were not gated on tests, ci depended on whatever nightly was current, and the documentation promised more than the code does
- version bump: none, ci and documentation only

### 2026-11-06 (v3.0.5, library and error foundation, 15:30 CET)

- migrated every fallible function from string and boxed errors to anyhow results with context; cli errors now name the file and show the cause chain
- dissectors read from `&mut dyn ReadSeek` instead of `File`, so tests and fuzzers run on in-memory buffers
- added `dissect_file` and `dissect_source` as library entry points; main.rs only parses arguments
- replaced the five positional flags of `DissectOptions::from_flags` with a clap `DissectArgs` struct and `From<&DissectArgs>`; help output is unchanged
- detection picks from a static list of dissectors instead of boxing all candidates
- added shared fixture builders (src/test_fixtures.rs), a proptest robustness suite (tests/robustness.rs) and a cargo-fuzz crate (fuzz/) with three targets
- first fuzz run: 5 minutes per target, 7.8 million inputs in total, no crashes, timeouts or out-of-memory reports
- rationale: a testable library api and one error type are prerequisites for the diagnostics contract (step 04) and for systematic robustness testing
- version bump: 3.0.4 to 3.0.5 (PATCH - internal restructuring, error message wording only)

### 2026-11-06 (v3.0.4, dissection resource limits, 14:45 CET)

- fixed f04: chap/ctoc embedded frames are decoded only to depth 4 and within shared node and retained-byte budgets; a 2,000-level nesting probe dropped from 434 mib to 2.3 mib peak memory
- added src/limits.rs with dissectlimits defaults (box depth 32, embedded depth 4, 1,000,000 nodes, 256 mib retained payload) and a budget that prints each exhausted limit once as a warning
- isobmff aborts beyond the node limit and skips reading leaf payloads beyond the byte limit, so large fragmented files still dissect
- id3v2 tag sizes are checked against the file length before allocation; header-only output no longer reads the tag body
- removed the never-populated embedded_frames field from id3v2 frames
- raised the isobmff box depth limit from 20 to 32
- rationale: hostile nesting and declared sizes must not control memory or stack use
- version bump: 3.0.3 to 3.0.4 (PATCH - bug fix and robustness)

### 2026-11-06 (v3.0.3, id3v2.4 extended header offset, 14:20 CET)

- fixed f18: the id3v2.4 extended header size already includes its own size field, so frames now start at that size instead of four bytes later
- validated the v2.4 minimum size of 6 and the single flag byte, and bounds-checked both versions; v2.3 keeps its size-excludes-itself rule
- moved each version's offset calculation into a testable helper and added 6 tests, including the review's id3-ext probe
- rationale: tags with an extended header lost their first frame without any diagnostic
- version bump: 3.0.2 to 3.0.3 (PATCH - bug fix)

### 2026-11-06 (v3.0.2, id3v2 utf-16 terminator alignment, 14:05 CET)

- fixed f17: utf-16 null terminators are only recognized on two-byte boundaries counted from the string start, so txxx, wxxx, comm, uslt and apic descriptions no longer split at the wrong byte
- added a single terminator scanner shared by all callers and removed the separate byte-wise loop in apic
- find_text_terminator now returns its split directly because it cannot fail
- added 12 tests, including the review's id3-utf16 probe and a surrogate pair with unaligned zero bytes
- rationale: valid utf-16 frames lost their description and value without any diagnostic
- version bump: 3.0.1 to 3.0.2 (PATCH - bug fix)

### 2026-11-06 (v3.0.1, crash guards and lib foundation, 13:46 CET)

- fixed the two strict clippy failures (`needless_bool`, `chunks_exact` with constant size) that kept CI red
- fixed tkhd panics on truncated payloads: the complete 84/96-byte layout is required and unknown versions are rejected
- fixed box-size overflow: headers and sizes are validated against the bytes left in the parent before any offset arithmetic, so debug and release behave the same
- fixed stsd amplification: zero, short, overlong and missing sample entries are rejected, and counts that cannot fit are rejected before iterating
- added `src/lib.rs` (anyhow `Result` re-export, exported `require!`), `src/byte_reader.rs` (bounds-checked big-endian cursor) and the anyhow dependency; `main.rs` now delegates to the library
- moved the `clippy::bool_comparison` allowance from Cargo.toml to both crate roots
- added the first 24 unit tests (byte reader, tkhd, stsd, box walker including the review's crash probes)
- adopted the step execution order and exit-status/robustness-tooling decisions in docs/CODE_REVIEW_FIX_PLAN.md
- rationale: remove reproduced crashes and unbounded work first; make bounds checking structural instead of per call site
- version bump: 3.0.0 to 3.0.1 (PATCH - bug fixes and internal restructuring, no CLI change)

### 2026-11-06 (v3.0.0, restore review formatting target, 13:34 CET)

- aligned the fix plan and AGENTS.md with the latest rust skill restoring 167-column formatting and function-signature width
- removed the obsolete 100-column migration task and updated finding f24, step 15, validation criteria, and the skill migration map
- rationale: the existing rustfmt width already matches the revised convention; retain the remaining remediation work and original review evidence
- version bump: none, documentation only

### 2026-11-06 (v3.0.0, review plan skill alignment, 13:28 CET)

- updated findings f24/f25 and implementation steps for anyhow, entry-only require guards, shared logic, collection and loop rules, 100-column formatting, and crate-level lint allowances
- moved the shared library/error foundation ahead of diagnostic migration and added explicit acceptance checks and a skill migration map
- rationale: align pending remediation with the user-updated rust conventions while preserving original format findings, probe evidence, and all 221 named box entries
- recorded the target conventions in AGENTS.md; source, dependencies, formatter configuration, and user-edited skills remain unchanged by this revision
- version bump: none, review documentation only

### 2026-11-06 (v3.0.0, code review and remediation plan, 13:17 CET)

- added docs/CODE_REVIEW_FIX_PLAN.md with 26 findings, a complete inventory of 221 named box types, decoder coverage gaps, and 16 ordered implementation steps
- recorded local debug/release builds, formatting, zero-test baseline, two strict clippy failures, and 20 synthetic diagnostic probes
- rationale: prioritize malformed-input safety and accurate diagnostics before extending format coverage; keep proposed fixes explicitly pending
- linked the review tracker from AGENTS.md; production code remains unchanged
- version bump: none, review documentation only

### 2026-11-06 (v3.0.0, rust skill frontmatter fix, 12:59 CET)

- added YAML frontmatter with name and description to rust-coding-conventions and rust-build-commands
- rationale: both skills were missing the metadata required for skill discovery
- version bump: none, skill metadata only

### 2026-11-06 (v3.0.0, log and remote fixes, afternoon)

- removed the 2025-10-05 v0.1.0 initial setup entry, an exception to append-only made at the user's request
- rationale: it was slopctl template boilerplate that did not match the real project history
- changed the git origin URL from supertool.git to the-drill.git
- rationale: the GitHub repository was renamed, the old URL only worked through a redirect

### 2026-11-06 (v3.0.0, agent instructions cleanup)

- moved the decision history from AGENTS.md into UPDATES.md, entries copied verbatim and ordered newest first
- rationale: the slopctl template keeps the log in UPDATES.md, AGENTS.md now only describes current conventions
- removed the VSCode terminal limitations section and the Copilot reference from AGENTS.md
- rationale: the project no longer uses VSCode Copilot or Cursor tooling
- reworded the git commit signing section so it does not depend on Cursor permission syntax
- removed the leftover .cursorrules and .cursor files from the first slopctl install
- rebased the local slopctl install onto origin/develop and dropped a duplicate line-ending commit
- renamed the local working folder from supertool to the-drill to match the GitHub repository
- version bump: none, documentation and tooling only

### 2025-11-29

- **Project rename from supertool to the-drill**: Renamed the project across all source code, configuration, documentation, and CI/CD workflow files
- **Reasoning**: Rebranded the project from "supertool" to "the-drill" to better reflect the diagnostic nature of the tool. Updated package name in Cargo.toml, CLI command name in cli.rs, binary artifact names in release.yml workflow, and all documentation files including README.md, AGENTS.md, CLAUDE.md, and copilot-instructions.md. Historical entries in this changelog are preserved unchanged to maintain accurate project history.
- **Explicit boolean comparison coding style**: Added coding convention requiring explicit boolean comparisons throughout the codebase
- **Reasoning**: Adopted explicit boolean comparison style for improved code readability. All boolean conditions now use `if condition == true` and `if condition == false` instead of implicit `if condition` and `if !condition`. Added `bool_comparison = "allow"` lint exception to Cargo.toml to permit this style. Updated all source files to follow this convention.
- **Git commit signing requirement**: Added critical requirement to always use full permissions for git commits
- **Reasoning**: The repository uses SSH commit signing. Running git commands in sandbox mode blocks access to the SSH agent, causing commits to be unsigned. Using `--no-gpg-sign` as a workaround results in unverified commits on GitHub. The solution is to always use `required_permissions: ["all"]` for git commit operations to ensure proper SSH agent access and commit signing.
- **Added ctts to verbose-only box filter**: Added Composition Time-to-Sample box to the list of technical boxes hidden unless --verbose is specified
- **Reasoning**: The ctts box contains per-sample composition time offsets used for B-frame video decoding. Like other sample table boxes (stts, stsc, stsz, stco, co64), it can contain thousands of entries and is not useful for typical metadata analysis. Adding it to the verbose filter improves output readability for standard diagnostic use cases.

### 2025-11-05

- **ISOBMFF dissector implementation**: Added comprehensive ISO Base Media File Format (ISOBMFF) dissector supporting MP4, MOV, M4A, M4V, 3GP, and other container formats
- **Reasoning**: Implemented full ISOBMFF box parsing with hierarchical structure analysis. Created `src/isobmff_dissector.rs` module (628 lines) following the existing `MediaDissector` trait pattern. The dissector includes: recursive box parsing with depth limiting (max 20 levels), support for both 32-bit and 64-bit box sizes, automatic container box detection for 18 container types (moov, trak, edts, mdia, minf, dinf, stbl, mvex, moof, traf, mfra, meta, ipro, sinf, rinf, udta, tref, ilst, trgr, grpl), comprehensive box type descriptions covering 150+ box types including 80+ ISO/IEC 14496-12 standard boxes, 50+ iTunes metadata boxes with MacRoman encoding support (©nam, ©ART, ©alb, etc.), 15 video codecs (H.264 variants, HEVC, VP8/9, AV1, Dolby Vision), 20 audio codecs (AAC, Opus, FLAC, ALAC, DTS, Dolby, PCM variants), 6 text/subtitle formats (tx3g, wvtt, c608/708), 7 protection/encryption boxes, 16 audio/video configuration boxes, 5 DASH/streaming boxes, and 9 QuickTime-specific boxes. Features include: color-coded hierarchical output (containers in cyan, special boxes like ftyp/mdat in yellow), ftyp box detail parsing showing major brand, minor version, and compatible brands, special handling for meta box (FullBox with version/flags header), intelligent handling of large mdat boxes (skips reading media data >1MB for efficiency), and integration with DissectorBuilder for automatic format detection based on ftyp box presence and validation of 25+ brand codes (isom, iso2, mp41, mp42, M4V, M4A, f4v, etc.). The implementation supports the debug command's --header and --frames options for granular output control. Tested with 90MB podcast M4A file showing zero "Unknown Box Type" warnings, demonstrating comprehensive coverage. This expands the tool's capabilities beyond ID3v2 to analyze modern media container formats while maintaining the same architectural patterns and user experience.
- **Commit message guidelines integration**: Properly integrated user-added Commit Message Guidelines section into AGENTS.md documentation structure
- **Reasoning**: Moved the standalone "Commit Message Guidelines - CRITICAL" section to be a subsection under "Code Style & Standards" with proper heading hierarchy (#### instead of ###). Removed duplication with the generic "write clear commit messages" line that was replaced by comprehensive guidelines. The integration ensures the detailed commit message rules (character limits, special character safety, conventional commits format, examples) are properly organized within the document structure while remaining easy to find and reference as part of standard development practices. This improves document coherence and maintains logical flow from project overview → development guidelines → technical details → changelog.
- **CLI terminology update from frames to data**: Renamed `--frames` flag to `--data` for format-agnostic terminology supporting both ID3v2 and ISOBMFF
- **Reasoning**: With the addition of ISOBMFF support, the `--frames` flag name became ID3v2-specific and misleading for ISOBMFF files (which use "boxes" not "frames"). Renamed to `--data` to accurately represent showing data structures regardless of format. Updated all CLI documentation to use format-neutral language: "Debug and analyze media files", "Show only file header information", "Show only data structures (ID3v2 frames, ISOBMFF boxes)". Changed internal field from `show_frames` to `show_data` in `DebugOptions` struct and updated all dissector implementations (ID3v2.3, ID3v2.4, ISOBMFF). The `--data` terminology is appropriate for the technical/professional target audience (podcast professionals) and provides clear, concise naming that works across all supported formats. Updated development workflow documentation to reflect the new flag name.
- **iTunes metadata content parsing implementation**: Added comprehensive iTunes metadata box content parsing for ISOBMFF files, bringing feature parity with ID3v2 frame content display
- **Reasoning**: Created new `src/itunes_metadata.rs` module (227 lines) providing structured parsing and display of iTunes metadata boxes (children of ilst box). Implemented complete data type support including UTF-8 text (0x01), UTF-16 BE text (0x02), JPEG images (0x0D), PNG images (0x0E), signed integers (0x15), unsigned integers (0x16), and implicit/binary data (0x00). Added specialized parsing for track numbers (trkn) and disk numbers (disk) which use 6-byte format with track/total values. Updated `IsobmffBox` struct to include optional `content` field for parsed metadata. Modified `is_container_type()` to recognize iTunes metadata boxes (©nam, ©ART, trkn, disk, covr, etc.) as containers since they contain 'data' child boxes. Enhanced box display formatting to show parsed content with proper indentation matching ID3v2 frame display style. The implementation successfully parses and displays all iTunes metadata types including text fields (name, artist, album, genre, year, encoding tool, lyrics, descriptions), numeric values (track numbers with totals), and binary data (cover art images with size in bytes). Tested with 90MB podcast M4A file showing correct parsing of 16 metadata boxes including multi-line lyrics, long descriptions, and 43KB JPEG cover art. This provides users with the same rich diagnostic information for ISOBMFF files as they have for ID3v2 tags, maintaining consistency across both format types.
- **Verbose flag for ISOBMFF technical boxes**: Added `--verbose` / `-v` CLI flag to control display of large technical boxes in ISOBMFF output
- **Reasoning**: Implemented filtering to hide technical boxes (mdat, free, stts, stsc, stsz, stco, co64) by default as their content does not provide useful diagnostic information and clutters the output. These boxes contain raw media data, free space padding, and sample table data that is only relevant for low-level media container analysis. Added `show_verbose` field to `DebugOptions` struct and created `VerboseBoxDisplay` wrapper struct to control box filtering during display. Updated CLI to accept `--verbose` or `-v` flag with help text "Show verbose output including large technical boxes (mdat, free, stts, stsc, stsz, stco)". Modified `fmt_with_indent_and_options()` to skip filtered boxes unless verbose mode is enabled. This significantly improves readability of ISOBMFF output by focusing on metadata and structure while still allowing users to see technical details when needed. Tested with 90MB podcast M4A file confirming boxes are properly filtered without verbose flag and displayed with verbose flag.
- **Hexdump output flag implementation**: Added `--dump` / `-d` CLI flag to display hexdump of frame and box data
- **Reasoning**: Created new `src/hexdump.rs` module with `format_hexdump()` function that generates standard hexdump output showing offset, hex bytes (16 per line in groups of 8), and ASCII representation. Added `show_dump` field to `DebugOptions` struct and integrated hexdump display into all dissectors (ID3v2.3, ID3v2.4, ISOBMFF). When the dump flag is enabled, each frame or box displays a hexdump of its raw data after the structured content display. The hexdump uses proper formatting with 8-digit hex offsets, grouped hex bytes, and printable ASCII characters (replacing non-printable with dots). This provides low-level binary inspection capability for debugging malformed files, verifying parsing accuracy, and understanding undocumented data structures. Essential for diagnostic work and reverse engineering of proprietary metadata formats.
- **Standard ISOBMFF box content parsing implementation**: Added comprehensive content parsing for standard ISO Base Media File Format boxes beyond iTunes metadata
- **Reasoning**: Created new `src/isobmff_content.rs` module (760+ lines) providing detailed parsing and display for 15+ standard ISOBMFF box types. Implemented parsing for ftyp (File Type with brand info), mvhd (Movie Header with timescale, duration, rate, volume), tkhd (Track Header with dimensions, volume, flags), mdhd (Media Header with timescale, duration, language), hdlr (Handler Reference with track type identification), vmhd/smhd (Video/Sound Media Headers), dref (Data Reference with entry count), stsd (Sample Description with codec entries), stts/stsc/stsz/stco/co64 (sample table boxes with entry counts), elst (Edit List), and url /urn  (data entry boxes). Enhanced `IsobmffBox` struct to support both iTunes metadata (`itunes_content`) and standard box content (`content`) fields. Added special handling for FullBox containers (meta, dref) which have version/flags headers before their children, with dref requiring 8-byte skip (version/flags + entry_count) before box children. Updated container detection to include dref, sinf, rinf, trgr, grpl, and schi. All parsed content displays with consistent formatting matching ID3v2 frame display style, showing version numbers, flags with bit interpretation, timing information with calculated durations in seconds, human-readable handler types (vide=Video Track, soun=Audio Track, text=Text/Subtitle Track), and codec format lists. Tested with M4A podcast file showing complete parsing of all major box types with detailed diagnostic information. This brings ISOBMFF support to feature parity with ID3v2, providing comprehensive media file analysis across both format types.
- **Handler Reference manufacturer field parsing**: Enhanced hdlr box parsing to extract and display manufacturer code from reserved field
- **Reasoning**: Updated `HandlerReference` content type to include manufacturer field extracted from the first 4 bytes of the reserved field (bytes 12-15 of hdlr box). The ISOBMFF specification defines 12 bytes of reserved space after the handler_type field, and implementers often use the first 4 bytes for a manufacturer code. Added parsing to extract this field and display it when it contains alphanumeric characters. Added 'mdir' (Metadata Directory) to handler type descriptions. This resolves the apparent 'mdirappl' string seen in hexdumps - it's actually 'mdir' (handler type) + 'appl' (manufacturer code), commonly used for Apple-specific metadata directories containing iTunes metadata (ilst boxes). Tested with M4A file showing correct parsing of 'mdir'/'appl' combination in metadata track handlers.
- **Additional ISOBMFF box content parsing**: Added parsing for chap, nmhd, mean, and name boxes to complete container analysis
- **Reasoning**: Extended `IsobmffContent` enum with four new variants: `ChapterReference` (chap box containing track ID list), `NullMediaHeader` (nmhd box with version field), `MetadataMean` (mean box containing namespace like "com.apple.iTunes"), and `MetadataName` (name box containing key name like "iTunSMPB"). Implemented parsing functions `parse_chap()`, `parse_nmhd()`, `parse_mean()`, and `parse_name()` in `src/isobmff_content.rs`. Added Display trait implementations showing track IDs as array for chap, version for nmhd, and namespace/name strings for mean/name boxes. Wired up parsers in `src/isobmff_dissector.rs` content matching. The chap box parsing reveals chapter track references (e.g., [2, 3] indicating tracks 2 and 3 contain chapter metadata). The mean/name boxes are crucial for understanding custom iTunes metadata in '----' boxes, showing the namespace and key that identify the metadata type. Tested with M4A podcast file showing "Chapter Track IDs: [2, 3]", "Namespace: com.apple.iTunes", and "Name: iTunSMPB" correctly parsed and displayed. This completes the container analysis by parsing all structural metadata boxes that were previously showing only raw data.
- **ISOBMFF box type modularization**: Split `isobmff_content.rs` into individual files following "one struct/trait per file" principle, matching ID3v2 frame architecture
- **Reasoning**: Refactored monolithic 869-line `isobmff_content.rs` into 11 focused modules: `isobmff_file_type.rs` (FileTypeBox for ftyp), `isobmff_movie_header.rs` (MovieHeaderBox for mvhd), `isobmff_track_header.rs` (TrackHeaderBox for tkhd), `isobmff_media_header.rs` (MediaHeaderBox for mdhd), `isobmff_handler.rs` (HandlerBox for hdlr), `isobmff_media_info_header.rs` (VideoMediaHeaderBox/SoundMediaHeaderBox/NullMediaHeaderBox for vmhd/smhd/nmhd), `isobmff_data_reference.rs` (DataReferenceBox/UrlEntryBox/UrnEntryBox for dref/url /urn ), `isobmff_sample_table.rs` (SampleDescriptionBox/TimeToSampleBox/SampleToChunkBox/SampleSizeBox/ChunkOffsetBox/ChunkOffset64Box for stsd/stts/stsc/stsz/stco/co64), `isobmff_edit_list.rs` (EditListBox for elst), `isobmff_chapter.rs` (ChapterBox for chap), and `isobmff_metadata_keys.rs` (MetadataMeanBox/MetadataNameBox for mean/name). Each module contains its own struct definition, parse() method, and Display trait implementation. Updated `isobmff_content.rs` to a lean 72-line file containing only the `IsobmffContent` enum with variants wrapping the individual box types, Display trait delegation, and re-exports. Modified `isobmff_dissector.rs` to call individual box parsing methods (e.g., `FileTypeBox::parse()`) and wrap results in enum variants. Registered all 11 new modules in `main.rs`. This architectural change mirrors the successful ID3v2 frame modularization, improving code maintainability, reducing file size, following Rust best practices for module organization, enabling easier testing of individual box types, and making the codebase more navigable. Each box type now has clear single responsibility with parsing and display logic colocated.
- **Project structure documentation update**: Updated AGENTS.md to reflect the current hierarchical module organization
- **Reasoning**: Reorganized the Project Structure section to accurately document the current codebase after extensive refactoring. The documentation now shows the proper hierarchical module structure with ID3v2 modules under `src/id3v2/` (including `frame.rs`, `text_encoding.rs`, `tools.rs`, `dissectors/v3.rs`, `dissectors/v4.rs`, and nine frame type modules under `frames/`) and ISOBMFF modules under `src/isobmff/` (including `box.rs`, `content.rs`, `dissector.rs`, `itunes_metadata.rs`, and 11 box type modules under `boxes/`). This replaces the previous flat file listing that referenced non-existent files like `id3v2_frame.rs`, `id3v2_tools.rs`, etc. The updated documentation provides accurate guidance for navigating the modular architecture and makes it clear how the "one struct/trait per file" principle has been applied throughout both the ID3v2 and ISOBMFF subsystems.
- **Version bump to 2.0.0**: Updated project version from 1.0.5 to 2.0.0
- **Reasoning**: The addition of comprehensive ISOBMFF support with full box parsing, iTunes metadata extraction, and modular architecture represents a major feature addition that significantly expands the tool's capabilities beyond ID3v2-only analysis. This major version bump reflects the substantial new functionality including support for MP4, MOV, M4A, M4V, 3GP and other container formats, making version 2.0.0 appropriate per semantic versioning conventions for backward-compatible major feature additions.

### 2025-10-18

- **Removed ISO BMFF support**: Deleted the ISO BMFF dissector module, pruned builder wiring, and updated CLI messaging to focus solely on ID3v2 analysis.
- **Reasoning**: Narrowing scope to ID3v2 keeps the codebase lean, reduces maintenance of partially implemented MP4 features, and aligns the tool with its primary diagnostic use cases.

### 2025-09-15

- **Comprehensive code formatting standardization**: Applied consistent Rust code formatting standards across the entire codebase
- **Reasoning**: Updated all 20 source files to use uniform Rust formatting conventions including consistent brace placement on new lines for structs, impl blocks, and functions, standardized spacing and alignment patterns, and improved field declaration and function parameter formatting. This comprehensive formatting update ensures code consistency and readability across the entire project while maintaining all existing functionality. The standardization follows Rust community best practices and makes the codebase easier to navigate, maintain, and contribute to for future development work.

### 2025-09-06

- **Frame display refactoring**: Moved frame-specific display logic from central nested loops to individual frame type implementations
- **Reasoning**: Refactored the large, duplicated display logic in `Id3v2Frame::fmt()` method by implementing `Display` trait for each frame content type (`TextFrame`, `UrlFrame`, `UserTextFrame`, `UserUrlFrame`, `CommentFrame`, `AttachedPictureFrame`, `UniqueFileIdFrame`, `ChapterFrame`, `TableOfContentsFrame`) and `Id3v2FrameContent` enum. Created helper functions `display_embedded_frame_content()` and `format_embedded_display()` in `id3v2_chapter_frame.rs` to handle embedded frame formatting with proper indentation and text truncation. This eliminates the nested loops with nearly identical logic for embedded frames in CHAP and CTOC display, improves code maintainability by putting frame-specific formatting in the appropriate modules, reduces code duplication, and follows the single responsibility principle. The main `Id3v2Frame::fmt()` implementation is now much cleaner and simply delegates to the frame content's own display implementation.
- **Enhanced diagnostic output formatting**: Reformatted frame parsing diagnostic output for improved readability and consistency
- **Reasoning**: Updated diagnostic output in both ID3v2.3 and ID3v2.4 dissectors to display frame information on a single line with comma separation instead of multiple lines. Changed "Frame at position" to "Frame offset" for more precise terminology. Added '0x' prefix to all hexadecimal numbers and applied proper padding based on data size (8-bit values with 2 digits, 16-bit values with 4 digits). The new format "Frame offset {}, ID bytes = [0x{:02X}, 0x{:02X}, 0x{:02X}, 0x{:02X}] (\"{}\"), Size bytes: [0x{:02X}, 0x{:02X}, 0x{:02X}, 0x{:02X}] = {} bytes, Flags: 0x{:04X}" provides all frame header information in a compact, consistent format that's easier to read and parse programmatically. This improves the diagnostic output quality for analyzing MP3 files with complex tag structures.
- **Removed text truncation for COMM and USLT frames**: Disabled text content truncation for comment frames to show complete lyrics and comments
- **Reasoning**: Removed the 100-character truncation limit in `CommentFrame::fmt()` method and simplified the `format_embedded_display()` helper function to not truncate text content for embedded frames. Comment frames (COMM) and unsynchronized lyrics (USLT) often contain important long-form content like full episode descriptions, song lyrics, or detailed comments that users need to see in their entirety. The truncation was hiding valuable content and making the tool less useful for analyzing podcast metadata and song lyrics. Both top-level and embedded comment frames now display their complete text content, improving the tool's utility for content analysis.
- **Display formatting unification**: Unified display formatting between top-level and embedded frames by removing hardcoded indentation from individual frame implementations
- **Reasoning**: Completed comprehensive formatting unification by removing hardcoded 4-space indentation from all frame Display implementations (`TextFrame`, `UrlFrame`, `UserTextFrame`, `UserUrlFrame`, `CommentFrame`, `AttachedPictureFrame`, `UniqueFileIdFrame`, `ChapterFrame`, `TableOfContentsFrame`). Updated the main `Id3v2Frame::fmt()` method to add 4-space indentation when displaying frame content, and modified `format_embedded_display()` helper function to add 10-space indentation for embedded frames. This eliminates the previous inconsistency where embedded frames had different indentation (10 spaces vs 4 spaces for top-level) due to hardcoded indentation plus additional context indentation. The unified approach makes frame Display implementations context-agnostic and allows caller-controlled indentation, resulting in consistent formatting across all frame contexts while making the code more compact and maintainable. All frame types now use the same base formatting logic without hardcoded spacing assumptions.
- **Fixed embedded frame line formatting**: Corrected missing newlines between embedded frames in CHAP and CTOC display
- **Reasoning**: Fixed the `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` by changing all `write!(f, ...)` calls to `writeln!(f, ...)` for embedded frame content display. The issue was causing embedded frames to run together on the same line (e.g., "Intel 387 FPU"  [2] APIC - Attached picture") instead of appearing on separate lines. This formatting fix ensures proper visual separation between embedded frames in chapter displays, improving readability and maintaining consistent formatting throughout the tool's output. The fix applies to both CHAP and CTOC frames since they use the same helper function.
- **Embedded frame formatting alignment**: Unified embedded frame display format to match top-level frame formatting structure
- **Reasoning**: Completely refactored `display_embedded_frame_content()` function to format embedded frames using the same structure as top-level frames: "Frame: {ID} ({description}) - Size: {size} bytes" followed by properly indented frame content. Removed the previous numbered format "[{index}] {ID} - {description}" and eliminated the redundant `format_embedded_display()` function. Updated both CHAP and CTOC frame displays to remove numbered headers and rely on the unified formatting function. This provides consistent user experience where embedded frames look identical to top-level frames but with appropriate embedded indentation (10 spaces for frame header, 14 spaces for content), improving readability and maintaining formatting consistency throughout the tool's output. The change also removed dead code warnings by eliminating unused helper functions.
- **Enhanced embedded frame diagnostic display**: Added comprehensive frame header information to embedded frames matching top-level frame diagnostic output
- **Reasoning**: Extended `display_embedded_frame_content()` function to show detailed frame header information for embedded frames, including ID bytes in hexadecimal format, frame ID string, size, and flags. This provides the same level of diagnostic detail for embedded frames as top-level frames, displaying format like "Frame ID bytes = [0x54, 0x49, 0x54, 0x32] ("TIT2"), Size: 45 bytes, Flags: 0x0000" followed by the structured frame content. While embedded frames don't have file offsets (since they exist within parent frames), they now show all other available diagnostic information, maintaining consistency with the tool's comprehensive diagnostic output approach and helping users analyze complex frame structures in podcast chapters and table of contents.
- **Embedded frame parsing consolidation**: Consolidated duplicate `parse_embedded_frames` functions from CHAP and CTOC frame modules into a single shared utility function
- **Reasoning**: Moved the identical `parse_embedded_frames` method from both `ChapterFrame` and `TableOfContentsFrame` implementations to `id3v2_tools::parse_embedded_frames()` as a shared utility function. The functions were completely identical, parsing embedded frames with version-specific integer handling (synchsafe for ID3v2.4, big-endian for ID3v2.3), frame validation, and content parsing. This eliminates code duplication, follows DRY principles, centralizes embedded frame parsing logic in the tools module where it belongs as a common utility, and makes future maintenance easier by having a single implementation to update. Both CHAP and CTOC frames now call the centralized function, maintaining identical functionality while reducing codebase size and complexity.
- **Hexadecimal frame offset display**: Enhanced diagnostic output to display frame offsets in hexadecimal format with 8-byte padding
- **Reasoning**: Updated frame offset display in both ID3v2.3 and ID3v2.4 dissectors from decimal format to hexadecimal with 8-byte padding (`0x{:08X}`). Frame offsets now display as "Frame offset 0x00123456" instead of "Frame offset 1193046", providing more useful information for hex editor correlation and binary analysis. This change improves the diagnostic output's utility for developers analyzing file structures and debugging parsing issues, as hex offsets are the standard format used in hex editors and binary analysis tools. The 8-byte padding ensures consistent formatting regardless of file size.
- **Synchronized embedded frame diagnostic display**: Updated embedded frame display format to match top-level frame diagnostic output structure
- **Reasoning**: Modified `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` to display embedded frames using the same detailed diagnostic format as top-level frames: "ID bytes = [0x43, 0x48, 0x41, 0x50] ("CHAP"), Size bytes: [0x00, 0x05, 0x6C, 0xE3] = 355555 bytes, Flags: 0x0000". This synchronizes the display format between top-level and embedded frames, providing consistent detailed frame header information throughout the tool's output. While embedded frames cannot use colored output (due to Display trait limitations), they now show the same level of diagnostic detail as top-level frames, improving analysis consistency for complex frame structures like podcast chapters.
- **Frame offset storage in frame struct**: Added offset field to `Id3v2Frame` struct to store frame positions for both top-level and embedded frames
- **Reasoning**: Added `offset: Option<usize>` field to `Id3v2Frame` struct and updated all frame creation to use `new_with_offset()` constructor that stores the frame's position in the file. For top-level frames, this is the absolute file offset; for embedded frames, this is the relative position within the parent frame. Updated `parse_id3v2_3_frame()`, `parse_id3v2_4_frame()`, and `parse_embedded_frames()` functions to capture and store offset information during parsing. Modified `display_embedded_frame_content()` to show frame offsets in the same hexadecimal format as top-level frames: "Frame offset 0x{:08X}". This provides complete diagnostic information consistency between top-level and embedded frames, making the tool more useful for detailed binary analysis and debugging, and simplifies the architecture by storing offset data directly in the frame structure rather than trying to pass it through display functions.
- **Enhanced error messaging with owo-colors**: Added bright red colored output for invalid frame error messages using owo-colors crate
- **Reasoning**: Added `owo-colors 4.1` dependency to enhance error visibility and user experience. Updated all ERROR messages in both ID3v2.3 and ID3v2.4 dissectors to use `.bright_red()` formatting for better visual distinction of error conditions. The bright red coloring is applied to invalid frame ID messages, frame size errors, tag reading errors, and extended header size errors. This improves the diagnostic output by making error conditions immediately visible to users, following modern terminal application best practices for error reporting. The implementation maintains backward compatibility while significantly improving the user experience when analyzing problematic media files.
- **Removed statistics output**: Eliminated tag statistics display from both ID3v2.3 and ID3v2.4 dissectors
- **Reasoning**: Removed the "ID3v2.3 Tag Statistics:" and "ID3v2.4 Tag Statistics:" output sections along with all associated statistics tracking variables (frame_count, parsing_errors, invalid_frames, chapter_count, image_count, large_frames, total_image_bytes). This streamlines the output by focusing on the actual frame content and diagnostic information rather than summary statistics. The change eliminates redundant information and makes the tool's output more concise while maintaining all essential frame-by-frame analysis capabilities. Users can still see frame counts and processing information through the detailed frame-by-frame output and diagnostic messages.
- **Dead code cleanup**: Removed unused `new()` constructor method from `Id3v2Frame` struct
- **Reasoning**: Removed the unused `pub fn new()` method in `Id3v2Frame` implementation since all frame creation uses the `new_with_offset()` constructor instead. This eliminates the compiler warning about dead code and keeps the codebase clean by removing unused interfaces. The removal maintains full functionality while improving code quality and eliminating maintenance overhead for unused code paths.
- **Frame display formatting fix**: Removed extra blank line between top-level frames in output
- **Reasoning**: Removed the redundant `writeln!(f)?;` call in the `Id3v2Frame::fmt()` implementation that was adding an extra blank line for separation between frames. The output now has proper single-line spacing between frames instead of double spacing, making the diagnostic output more compact and easier to read while maintaining clear frame boundaries. This improves the visual presentation of frame-by-frame analysis results.
- **Standardized indentation to multiples of 4**: Completed comprehensive indentation standardization to use strict multiples of 4 spaces (4, 8, 12, 16)
- **Reasoning**: Successfully updated all indentation levels throughout the output to use consistent 4-space increments for better readability and standards compliance. Final hierarchy: diagnostic frame headers (4 spaces, was 2), main frame content (4 spaces, was 2), embedded frame headers (12 spaces, was 10), and embedded frame content (16 spaces, was 14). Fixed issues in both ID3v2.3/2.4 dissectors and embedded frame display functions in `id3v2_chapter_frame.rs`. The standardized indentation creates a clear visual hierarchy that makes the diagnostic output easier to parse visually and follows common formatting conventions. All levels now use proper multiples of 4 as requested by the user.
- **Enhanced embedded frame separation**: Added newline after each embedded frame display for improved readability
- **Reasoning**: Modified `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` to add a blank line (`writeln!(f)?;`) after each embedded frame is displayed. This provides clear visual separation between multiple embedded frames within CHAP and CTOC frames, making the output much more readable when analyzing podcast chapters with multiple embedded frames (titles, descriptions, images, etc.). The enhancement improves the tool's usability for complex media files with rich chapter metadata by ensuring each embedded frame stands out clearly in the diagnostic output.
- **Fixed embedded frame spacing**: Corrected double newlines between last embedded frame and next top-level frame
- **Reasoning**: Moved embedded frame separation logic from `display_embedded_frame_content()` to the calling loops in both `ChapterFrame::fmt()` and `TableOfContentsFrame::fmt()`. The loops now use enumeration to add newlines only between embedded frames (not after the last one), preventing double spacing between the last embedded frame of a chapter and the next top-level frame. This creates optimal spacing where embedded frames within a chapter are properly separated, but there's no excessive spacing between chapter boundaries and subsequent top-level frames.
- **Removed unused tokio dependency**: Eliminated tokio crate as it was not being used anywhere in the codebase
- **Reasoning**: Comprehensive search revealed no usage of tokio, async/await, or any asynchronous patterns in the entire codebase. The application is purely synchronous, making the tokio dependency unnecessary. Removing it reduces compilation time, binary size, and dependency complexity while maintaining all functionality. Updated dependency documentation to reflect the current minimal dependency set of clap and owo-colors only.
- **Removed text truncation from all text frames**: Eliminated character limits and truncation in text frame display output
- **Reasoning**: Removed all text truncation logic from text frame display implementations including `TextFrame` (80/100 character limits), `UserTextFrame` (100 character limit), embedded frame fallback display (60 character limit), and main frame fallback display (50 character limit). Text truncation was hiding valuable content, particularly problematic for longer content like episode descriptions, song lyrics, and detailed metadata. Users analyzing media files need to see complete text content to properly understand the metadata. The removal ensures all text frames display their full content regardless of length, improving the tool's utility for comprehensive media analysis.
- **Renamed CLI command from 'dissect' to 'debug'**: Updated command interface for better semantic clarity
- **Reasoning**: Renamed the main CLI subcommand from `dissect` to `debug` to better reflect the tool's diagnostic and analysis nature. Updated `cli.rs` command definition, `main.rs` pattern matching, and all documentation references including agent instructions and development workflow examples. The `debug` command name more accurately represents the tool's purpose as a debugging and diagnostic utility for media file analysis, aligning with common developer tooling conventions.
- **Added CLI debug output options**: Implemented `--header`, `--frames`, and `--all` flags for controlling debug command output
- **Reasoning**: Added granular control over debug output with three new CLI options: `--header` shows only ID3v2/ISO BMFF header information, `--frames` shows only frames/boxes content, and `--all` shows both (default behavior when no options specified). Extended `MediaDissector` trait with `dissect_with_options()` method and `DebugOptions` struct to pass output preferences to all dissectors. Updated ID3v2.3, ID3v2.4, ISO BMFF, and unknown dissectors to support the new options. This allows users to focus on specific aspects of file analysis, improving efficiency when only header or frame information is needed. For example, `--header` is useful for quick format verification, while `--frames` is ideal for detailed content analysis without header noise.
- **GitHub release workflow implementation**: Added comprehensive CI/CD pipeline for automated releases on semantic version tags
- **Reasoning**: Created `.github/workflows/release.yml` to automate the release process when semantic version tags (v1.0.0, v1.0.0-alpha, etc.) are pushed to the main branch. The workflow includes three jobs: test suite (formatting, clippy, tests, build verification), cross-platform binary building (Linux x86_64, macOS x86_64/aarch64, Windows x86_64), and automated GitHub release creation with generated release notes. This ensures code quality, provides pre-built binaries for all supported platforms, and streamlines the release process following modern CI/CD best practices. The workflow automatically detects pre-release versions based on tag format and handles artifact management efficiently.
- **Release workflow simplification**: Refactored GitHub workflow from matrix build to cross-compilation from single Ubuntu runner
- **Reasoning**: Simplified `.github/workflows/release.yml` to use cross-compilation instead of matrix build strategy. The new approach builds all platform targets (Linux x86_64, macOS x86_64/aarch64, Windows x86_64/aarch64) from a single Ubuntu runner using Rust's excellent cross-compilation capabilities. This reduces build time, uses fewer GitHub Actions minutes, simplifies maintenance, and eliminates multiple VM overhead while producing identical binaries. Added Windows ARM64 support (`aarch64-pc-windows-gnullvm`) for comprehensive platform coverage. Removed test job to focus purely on building and releasing, assuming quality checks happen elsewhere in the development workflow.
- **Version support implementation**: Added semantic versioning support with `--version` flag and updated project to version 1.0.0
- **Reasoning**: Updated `Cargo.toml` version from 0.1.0 to 1.0.0 to reflect the mature state of the project with comprehensive ID3v2 and ISO BMFF support. Added `#[command(version)]` attribute to the CLI parser in `cli.rs` to enable `supertool --version` functionality using clap's built-in version handling. This provides standard CLI version reporting that displays "supertool 1.0.0" and integrates seamlessly with the help system. The version is automatically derived from Cargo.toml, ensuring consistency between package metadata and CLI output.

### 2025-09-03

- **Initial setup**: Created initial agent instructions file for new Rust project
- **Reasoning**: Establishing development standards and workflow from the beginning of the project
- **Cross-platform requirement**: Added multi-platform compatibility requirement (macOS, Windows, Linux)
- **Reasoning**: Ensuring supertool works across all major desktop operating systems
- **Core architecture implementation**: Built modular architecture with separate dissector modules
- **Reasoning**: Separation of concerns between ID3v2 and ISO BMFF parsing logic
- **ID3v2 parser fixes**: Fixed critical issues in MP3 ID3v2 parsing implementation
- **Reasoning**: Aligned implementation with official ID3v2.3/2.4 specifications for accurate parsing
- **Terminology precision**: Renamed "parser" to "dissector" throughout codebase
- **Reasoning**: "Dissector" better reflects the analysis nature of the tool
- **Module structure finalized**:
  - `id3v2_dissector.rs` (ID3v2 header parsing and version dispatch)
  - `id3v2_3_dissector.rs` (specialized ID3v2.3 frame dissection)
  - `id3v2_4_dissector.rs` (specialized ID3v2.4 frame dissection)
  - `isobmff_dissector.rs` (ISO BMFF box parsing)
  - `id3v2_tools.rs` (utility functions for synchsafe integers, unsynchronization)
- **Reasoning**: Clean separation allows for maintainable, testable code with clear responsibilities
- **CLI interface completed**: Subcommand-based interface with `dissect` command
- **Reasoning**: Professional tool structure that can be extended with additional commands
- **ID3v2 dissector split**: Separated version-specific frame parsing into dedicated modules
- **Reasoning**: ID3v2.3 and ID3v2.4 have different parsing requirements (big-endian vs synchsafe integers, different frame flags), splitting improves code clarity and maintainability
- **Common dissector trait implementation**: Added `MediaDissector` trait and `DissectorBuilder` pattern
- **Reasoning**: Provides unified interface for all dissector types, enables automatic format detection and dissector selection, makes code more extensible and maintainable following Rust trait-based design patterns
- **Separate ID3v2 dissector implementations**: Moved `MediaDissector` trait implementations to individual dissector files (id3v2_3_dissector.rs, id3v2_4_dissector.rs, isobmff_dissector.rs)
- **Reasoning**: Each dissector now owns its complete implementation including format detection logic, making the codebase more modular and maintainable. Common ID3v2 functionality remains in id3v2_tools.rs for shared use.
- **Modular restructuring completed**: Implemented "one struct/trait per file" organization principle
- **Reasoning**: Split original `dissector.rs` into separate files: `media_dissector.rs` (trait), `dissector_builder.rs` (builder struct), `unknown_dissector.rs` (fallback struct), and `cli.rs` (CLI structures). This follows Rust best practices for maintainable, focused modules with single responsibilities, making the codebase easier to navigate and modify.
- **ID3v2 frame structure implementation**: Created `Id3v2Frame` struct for standardized frame representation
- **Reasoning**: Added dedicated data structure in `id3v2_frame.rs` to encapsulate frame header data (ID, size, flags) and content with version-specific parsing methods. Includes comprehensive frame type descriptions and flag interpretation for both ID3v2.3 and ID3v2.4, providing a clean API for frame manipulation and analysis.
- **Frame struct redesigned for version independence**: Removed version dependency from `Id3v2Frame` struct and moved parsing logic to respective dissectors
- **Reasoning**: Frame structs should be version-agnostic data containers. Moved `parse_id3v2_3_frame()` and `parse_id3v2_4_frame()` functions to their respective dissector modules along with comprehensive lists of valid frame IDs per specification. This separation of concerns makes the frame struct reusable across versions while keeping version-specific logic properly isolated in dissector modules.
- **Frame description centralized**: Moved frame description functionality from `Id3v2Frame` to `id3v2_tools.rs` as unified function
- **Reasoning**: Frame descriptions should be unified across ID3v2 versions rather than duplicated in the frame struct. Added `get_frame_description()` function in `id3v2_tools.rs` that provides human-readable descriptions for all frame types from both ID3v2.3 and ID3v2.4 specifications, creating a single source of truth for frame information.
- **ID3v2 chapter support implementation**: Added comprehensive support for CHAP and CTOC frames from ID3v2 Chapter Frame Addendum
- **Reasoning**: CHAP (Chapter) and CTOC (Table of Contents) frames were missing from the implementation, which prevented proper dissection of audio files with chapter information. Added frame IDs to both ID3v2.3 and ID3v2.4 dissectors, enhanced `Id3v2Frame` struct with `embedded_frames` field to support nested sub-frames in CHAP frames, and implemented parsing functions `parse_chap_frame()` and `parse_ctoc_frame()` that correctly handle the complex structure including element IDs, timing information, flags, child elements, and embedded sub-frames as specified in the ID3v2 Chapter Frame Addendum specification.
- **Frame types modularization**: Split `id3v2_frame_types.rs` into individual files following "one struct/trait per file" principle
- **Reasoning**: Separated large consolidated frame types file into focused modules: `id3v2_text_encoding.rs` (common text encoding utilities), `id3v2_text_frame.rs`, `id3v2_url_frame.rs`, `id3v2_user_text_frame.rs`, `id3v2_user_url_frame.rs`, `id3v2_comment_frame.rs`, `id3v2_attached_picture_frame.rs`, and `id3v2_unique_file_id_frame.rs`. This improves code maintainability, follows Rust best practices for module organization, and makes the codebase easier to navigate and modify. Each frame type now has its own dedicated file with clear responsibilities, while common text encoding functionality is shared through the `id3v2_text_encoding` module.
- **CHAP and CTOC frame types added**: Implemented dedicated modules for Chapter (CHAP) and Table of Contents (CTOC) frames
- **Reasoning**: Added complete support for ID3v2 Chapter Frame Addendum specification with `id3v2_chapter_frame.rs` and `id3v2_table_of_contents_frame.rs` modules. These frame types are essential for audio files with chapter information (podcasts, audiobooks, etc.). CHAP frames contain element ID, timing information, byte offsets, and embedded sub-frames. CTOC frames contain element ID, flags, child element lists, and embedded sub-frames. Both frame types include proper embedded frame parsing that handles different ID3v2 versions (synchsafe vs regular integers, different header sizes). Integration includes adding variants to `Id3v2FrameContent` enum and parsing logic in `parse_content()` method.
- **Modular ID3v2 frame type system completed**: Implemented comprehensive frame parsing system with dedicated modules following "one struct/trait per file" principle
- **Reasoning**: Created complete modular architecture with `Id3v2Frame` struct containing `Id3v2FrameContent` enum for all supported frame types. Each frame type has its own dedicated module with specialized parsing logic: text frames, URL frames, user-defined frames, comments, pictures, unique file IDs, and chapter frames. Added unified text encoding system in `id3v2_text_encoding.rs` for consistent text handling across all frame types. Integrated structured frame parsing into both ID3v2.3 and ID3v2.4 dissectors, replacing raw content preview with properly parsed and formatted frame information. This provides clean separation of concerns, type safety, and extensibility for future frame type additions.
- **Frame-specific logic encapsulation**: Moved embedded frame parsing from `id3v2_tools.rs` to respective frame modules
- **Reasoning**: Refactored `parse_embedded_frames()` function from the generic `id3v2_tools.rs` into `ChapterFrame::parse_embedded_frames()` and `TableOfContentsFrame::parse_embedded_frames()` methods. This makes `id3v2_tools.rs` truly frame-type and version-agnostic, containing only core utilities like synchsafe integer decoding, unsynchronization removal, and frame flag interpretation. Frame-specific parsing logic now belongs in the appropriate frame modules, following proper separation of concerns and improving code maintainability.
- **Comprehensive diagnostic system implemented**: Added detailed error reporting and diagnostic output throughout the parsing pipeline
- **Reasoning**: Enhanced `id3v2_dissector.rs`, `id3v2_3_dissector.rs`, and `id3v2_tools.rs` with comprehensive diagnostic output including raw byte inspection, synchsafe integer validation, frame parsing status, and error reporting. Added validation for synchsafe format violations, size sanity checks, and detailed frame-by-frame parsing diagnostics. This enables identification of parsing issues, corrupted files, and specification violations. Diagnostics include color-coded output for different message types (errors, warnings, info) and summary statistics for parsed frames, errors, and unprocessed bytes. Essential for debugging sample files with large or unusual tag structures.
- **Podcast-aware size limits implemented**: Adjusted tag size limits to accommodate real-world podcast content with chapter images
- **Reasoning**: Increased tag size limits from 10MB to 100MB hard limit to support podcast MP3s with embedded images in CHAP frames. Modern podcasts can have dozens of chapters each with embedded artwork, easily resulting in 20-50MB+ ID3v2 tags. Added tiered warning system (10MB = info, 50MB = warning, 100MB = error) and enhanced statistics showing chapter count, image count, total image size, and large frame detection. This ensures the tool works with legitimate large podcast files while still detecting truly corrupted data. Addresses real-world usage patterns where podcast publishers embed chapter-specific images.
- **Removed obsolete ID3v2 dissector module**: Deleted `src/id3v2_dissector.rs` file and updated module structure
- **Reasoning**: The `id3v2_dissector.rs` module was no longer needed with the current architecture where ID3v2.3 and ID3v2.4 dissectors handle their own parsing logic independently. Removing this file simplifies the module structure and eliminates redundant code. The current architecture with separate `id3v2_3_dissector.rs` and `id3v2_4_dissector.rs` modules provides cleaner separation of version-specific logic without needing a central dispatch module.
- **Enhanced COMM and USLT frame display**: Added rich frame data display for Comment frames (COMM and USLT)
- **Reasoning**: Comment frames now display detailed parsed information similar to TEXT frame display, including encoding, language code, description, and text content. This provides consistent formatting across frame types and better visibility into comment frame structure. The display truncates long text content (>100 characters) with ellipsis for readability while preserving the language and description fields that are unique to comment frames.
- **Fixed frame display formatting**: Added missing newline at the end of frame display output
- **Reasoning**: Frame display output was missing a trailing newline, causing diagnostic messages from the dissector to appear on the same line as frame information. Added `writeln!(f)?;` at the end of the `Display` implementation for `Id3v2Frame` to ensure proper line separation and improve output readability.
- **Enhanced frame visual separation**: Added blank line after each frame display for better readability
- **Reasoning**: Added an additional `writeln!(f)?;` to create visual separation between frame displays and diagnostic output, making it easier to distinguish individual frames in the output and improving overall readability of the dissector results.
- **Rich display for CHAP and CTOC frames**: Implemented detailed display formatting for Chapter and Table of Contents frames
- **Reasoning**: Added comprehensive display support for CHAP (Chapter) and CTOC (Table of Contents) frames in the `Display` trait implementation for `Id3v2Frame`. CHAP frames now show element ID, time range with calculated duration, byte offsets (when used), and embedded sub-frames with descriptions. CTOC frames display element ID, flags (top-level and ordered status), numbered child element lists, and embedded sub-frames. This provides rich, human-readable output for podcast chapter information, making the tool much more useful for analyzing audio files with chapter metadata. The display includes proper formatting with indentation and truncation for long content.
- **Enhanced CHAP timestamp formatting**: Updated CHAP frame time display to use human-readable 'hh:mm:ss.ms' format instead of raw milliseconds
- **Reasoning**: Added `format_timestamp()` helper function that converts milliseconds to 'hh:mm:ss.ms' format for better readability. CHAP frames now display start time, end time, and duration in formats like "00:32:22.877 - 01:01:36.586 (duration: 00:29:13.709)" instead of raw milliseconds. This makes chapter timing information much more accessible to users analyzing podcast and audiobook files, allowing them to easily understand chapter structure and navigate content. The formatting properly handles hours, minutes, seconds, and milliseconds with zero-padding for consistent display.
- **Rich embedded frame display**: Enhanced CHAP and CTOC frames to show detailed information for embedded sub-frames
- **Reasoning**: Added comprehensive rich display for embedded frames within CHAP and CTOC frames, reusing the existing frame display implementation for consistency. The enhancement includes proper content parsing of embedded frames and specialized display for different frame types: TEXT frames show encoding and values, APIC frames display MIME type, picture type with description, and data size in bytes, URL frames show URLs with descriptions, and COMMENT frames display language and text content. This provides users with complete visibility into chapter metadata including embedded artwork, links, and descriptions, making the tool significantly more useful for detailed podcast and audiobook analysis. The implementation ensures embedded frames are parsed with their content during CHAP/CTOC parsing for optimal performance and data availability.
- **Enhanced top-level APIC and UFID frame display**: Added rich data display for top-level APIC and UFID frames
- **Reasoning**: Enhanced the main frame display implementation to show detailed information for APIC (Attached Picture) frames including encoding, MIME type, picture type with human-readable description, optional description text, and data size in bytes. Also added display support for UFID (Unique File Identifier) frames showing owner identifier and identifier data size. This provides consistent rich display for these frame types whether they appear as top-level frames or embedded within chapter frames, improving the tool's usefulness for analyzing media files with cover art and unique identifiers. The display format matches the embedded frame display for consistency.
- **Enhanced embedded TEXT frame display**: Updated embedded TEXT frames to match the comprehensive top-level TEXT frame display format
- **Reasoning**: Enhanced the embedded TEXT frame display in both CHAP and CTOC frames to match the comprehensive top-level TEXT frame display format. The embedded frames now support multiple strings display with proper enumeration, consistent encoding display, proper "Value" labeling, and the same text truncation logic as top-level frames. This provides consistent user experience across all TEXT frame contexts, whether they appear as standalone frames or embedded within chapter structures. The enhancement ensures that complex TEXT frames with multiple values are properly displayed in embedded contexts, maintaining the same level of detail and formatting standards throughout the tool's output.
- **Dead code cleanup**: Removed unused methods and optimized frame content representation
- **Reasoning**: Cleaned up dead code warnings by removing unused constructor methods (`new_with_content`, `new_with_embedded`, `new_complete`) and accessor methods (`id()`, `size()`, `flags()`, `data()`, `is_valid_id()`, `total_size()`, `supports_embedded_frames()`, `embedded_frames()`, `has_embedded_frames()`, `is_parsed()`) from `Id3v2Frame` struct since the fields are public and directly accessible. Also removed unused `all_strings()` method from `TextFrame` and converted `Binary(Vec<u8>)` variant to `Binary` unit variant since the inner data was never accessed (raw data remains available in `Id3v2Frame.data` field). This eliminates compiler warnings while maintaining full functionality and improving code clarity by removing redundant interfaces.
