# Code review and step-by-step fix plan

Reviewed: 2026-11-06. Baseline: package version 3.0.0, current local worktree.
Status: review complete; phase A done: steps 00, 01 (v3.0.1), 10a (v3.0.2), 10b (v3.0.3) and 02 (v3.0.4); phase B done: steps 03 (v3.0.5), 16a and 04 (v3.1.0); phase C: steps 05 (v3.2.0), 06 (v3.3.0), 07 (v3.4.0), 08 (v3.5.0), 09 (v3.6.0), 10 (v3.7.0) and 11 (v3.8.0) done; phase D: steps 12 (v3.9.0) and 13 (v3.10.0) done, step 14 (families E v3.11.0, F v3.12.0, G v3.13.0, H v3.14.0) and step 15 (v3.14.1) done; dedicated fuzzing pass done (see the note after step 16); step 16 (16b in v3.14.2) done; all steps complete. remaining items pending.
Plan revised: 2026-11-06 against the latest rust-coding-conventions skill,
including its restored 167-column formatting and function-signature width.
The build/test/probe results below are the original review baseline; they were
not rerun for this documentation-only revision.

This review covers all 37 Rust source files (5,321 lines), both GitHub workflows,
Cargo configuration, formatting configuration, README claims, and the supplied
Rust conventions. Existing local skill, tracker, update-log, and `.codex/` changes
were preserved. No production code was changed and no commit was created.

## Assessment and evidence

The highest priorities are malformed-input crashes, resource exhaustion, and
silently inaccurate diagnostics. The implementation is a useful structural
inspector, but does not currently justify full specification-compliance claims.
Box descriptions, structural traversal, payload decoding, and semantic
validation are distinct capabilities.

Validation on macOS with rustc 1.101.0-nightly (92b5b8c87, 2026-10-29):

| Check | Result |
| --- | --- |
| `cargo build` | Pass |
| `cargo build --release` | Pass |
| `cargo test --all-targets` | Pass, **0 tests** |
| `cargo fmt --check` | Original baseline pass under the existing 167-column configuration, which matches the latest skill |
| `cargo clippy --all-targets -- -D warnings` | Fail: `needless_bool` at `src/id3v2/tools.rs:140`; `chunks_exact_to_as_chunks` at `src/isobmff/itunes_metadata.rs:146` |
| CLI main and dissect help | Pass |
| `git diff --check` | Pass before documentation changes |
| Synthetic CLI probes | 20 cases executed; results below |

Build/test success is not evidence of format correctness. No Windows/Linux runs,
coverage instrumentation, large media corpus, or exhaustive fuzz campaign were
performed. All current parsers lack automated tests. Static risks are explicitly
distinguished from reproduced behavior. Registry lookup is not a conformance
certification; a complete ISO specification audit remains future work.

Priority: **P1** = crash, resource abuse, or substantial loss/corruption of analysis;
**P2** = incorrect/incomplete analysis or important coverage gap;
**P3** = maintainability, clarity, and secondary usability. No P0 finding is claimed.

## Findings

### F01 — P1: truncated track headers panic (reproduced)

Location: `src/isobmff/boxes/track_header.rs:75–93`.
The guard accepts `base_offset + 52` bytes, but width/height access through
`base_offset + 59`. Version 0 payload lengths 76–83 and version 1 lengths 88–95
can panic. Probes at 76 and 88 bytes exited 101 at line 89.

Fix: validate the complete 84/96-byte payload before field reads; reject unknown
versions explicitly. Test every truncated length and both valid layouts with
nonzero width, height, layer, volume, duration, and track ID.

### F02 — P1: extended box sizes overflow parent bounds (reproduced)

Location: `src/isobmff/dissector.rs:210–263,347`.
`current_offset + box_size` is evaluated before bounds validation. A largesize of
`u64::MAX` after a 20-byte `ftyp` panics in debug at line 252. Release wraps and
starts reading a fabricated box at offset 19 before eventually failing.

Fix: validate sizes against `end_offset - current_offset`, use checked arithmetic,
and require the entire ordinary/extended header to lie inside the parent before
reading it. Verify forward progress. Cover truncated headers, 0/1 sizes, sizes
smaller than headers, overflowing ends, sibling boundaries, and nested size-zero
semantics against the selected specification. A child must never consume sibling
bytes merely because the physical file still has data.

### F03 — P1: zero-sized stsd entries amplify attacker-controlled counts (reproduced small case)

Location: `src/isobmff/boxes/sample_table.rs:27–45`.
An entry size of zero leaves the offset unchanged. Count 3 yields three identical
`avc1` entries from one header; a huge count can allocate repeatedly for billions
of iterations. Oversized entries are also accepted after adding the format name.

Fix: validate each entry's size, minimum sample-entry header, parent bounds and
forward progress before storing it. Bound count by available bytes. Require the
claimed number of entries to be present. Test 0, 1–7, truncated base headers,
`u32::MAX` counts, overlong entries and count mismatches. Do not run the dangerous
large-count variant without an isolated resource budget.

### F04 — P1: embedded ID3v2 frames have no depth/resource bound (static)

Locations: `src/id3v2/tools.rs:290–348`, `frames/chapter.rs:99–104`,
`frames/table_of_contents.rs:96–101`, `frame.rs:157–160`.
CHAP/CTOC recursively call `parse_embedded_frames`, which clones the remaining
nested payload on every level. Malicious nesting can exhaust the stack and cause
quadratic retained payload copying. Recursive display compounds the problem.

Fix: share a depth/node/byte budget across all embedded decoding; preserve a
bounded opaque remainder with a diagnostic on exhaustion. Avoid duplicate nested
payload ownership. Test mixed CHAP/CTOC nesting at and beyond the limit, wide
siblings, rendering, and dropping the resulting tree. Stack exhaustion was not
executed during this review.

### F05 — P1: decoding errors silently become successful analysis (reproduced)

Locations: `src/isobmff/dissector.rs:289–295,317–339`;
`src/id3v2/dissectors/v3.rs:50`, `v4.rs:50`; `src/id3v2/tools.rs:335–339`.
`.ok()` and ignored errors erase the difference between unsupported, malformed,
and successfully decoded content. A two-byte `mvhd` exits 0 without warning.
Valid UTF-16 content lost to F17 also produces no explanation. Structural ISOBMFF
errors abort the whole tree before any earlier boxes are displayed.

Fix: retain box/frame offset, path, type, reason and decode status. Define explicit
exit-status behavior for malformed input. Continue at validated sibling boundaries
when recovery is safe; never guess an offset following invalid sizes. Separate
opaque/unsupported data from malformed known structures. Test mixed good/bad/good
siblings and CLI stderr/status, including `--header` and filtered boxes.

### F06 — P2: dref content decoder is unreachable (reproduced)

Locations: `src/isobmff/box.rs:54`, `dissector.rs:260–279,324`,
`boxes/data_reference.rs:14–30`.
`dref` is always a container, while its decoder is only in the leaf branch. Its
FullBox version/count are skipped, never decoded or validated. Count 99 with one
URL child succeeds and omits the count. Missing container prefixes can also be
accepted or misread as children.

Fix: decode container prefixes separately from child traversal; validate dref's
8-byte prefix and reconcile entry count with actual entries. Retain raw prefix
bytes for dumping. Test empty valid dref, short prefixes, mismatched counts,
multiple URL/URN entries, and invalid versions.

### F07 — P2: ipro children start at the wrong offset (reproduced)

Location: `src/isobmff/dissector.rs:267–279`.
`ipro` is registered as a container but lacks its six-byte prefix handling.
A zero-entry payload consisting of FullBox fields and a 16-bit count fails as a
truncated child header. The prefix layout is corroborated by the Item Protection
Box definition in [ITU-T T.807](https://www.itu.int/epublications/publication/itu-t-t-807-v2-2023-02-information-technology-jpeg-2000-image-coding-system-secure-jpeg-2000).

Fix: decode version/flags and the count before descending into `sinf` children;
validate child count and bounds. Include 0/1/multiple entries and every short
prefix in tests.

### F08 — P2: meta and metadata dispatch lack dialect/parent context (partly reproduced)

Locations: `src/isobmff/dissector.rs:265–286,337–338`, `box.rs:44–126`.
Every `meta` skips four bytes, regardless of dialect. A QuickTime-style payload
starting directly with `hdlr` is consequently misaligned. Conversely an empty
ISO FullBox `meta` is accepted with no version/flags. Every `©...` is treated as
an iTunes container even outside `ilst`, and every `name` is interpreted as the
freeform iTunes FullBox layout, which is not universally appropriate.

Fix: carry ancestry and metadata-handler/dialect context. Support or explicitly
diagnose QuickTime versus ISO `meta`, legacy user-data text and freeform iTunes
layouts. Verify dialect rules with authoritative layouts/real fixtures before
implementation; the byte-offset failure is reproduced, but this review does not
claim a complete QuickTime compatibility audit.

### F09 — P2: UUID header and binary type identity are lost (reproduced/static)

Locations: `src/isobmff/dissector.rs:131–151,227–244`, `box.rs:8–12`.
`uuid`'s 16-byte user type is treated as payload rather than header, so data size
and dump origin are wrong and short UUID headers are accepted. Nonprintable type
bytes all become `?`, making distinct binary keys indistinguishable. `0xA9`
handling is a special display mapping, not a general MacRoman decoder.

Fix: store raw four-byte types; render escaped/annotated display separately.
Preserve UUID user type and correct 24/32-byte header sizes. Add ordinary and
extended UUID cases, short user types and distinct numeric metadata keys.

### F10 — P2: supported files are rejected by fixed detection rules (reproduced/static)

Locations: `src/dissector_builder.rs:26–28`, `src/isobmff/dissector.rs:393–418`.
A compulsory 12-byte read rejects valid ten-byte empty ID3v2 tags. ISOBMFF accepts
only first-box `ftyp` with a small major-brand allowlist. Leading `free` plus
`ftyp` and an `avif` brand both become Unknown. Extended-size ftyp reads the
largesize bytes as the brand. Standalone fragmented segments and older MOV
layouts have no detection path. MPEG sync is labelled ID3v2.3 without a tag.

Fix: tolerate short reads, distinguish insufficient evidence from I/O failure,
and use bounded structural probing. Unknown brands should not automatically
exclude a valid structure. Add explicit format override if ambiguous inputs need
inspection. Keep unsupported codecs separate from unsupported containers. Cover
short files, ftyp variants, compatible brands, leading boxes, MOV and segments.

### F11 — P2: sample/edit tables accept missing records and expose counts only (reproduced)

Locations: `src/isobmff/boxes/sample_table.rs:82–251`, `boxes/edit_list.rs:12–27`.
`stts`, `stsc`, `stco`, `co64`, `elst` only read version/count; `stsz` adds default
size/count but never validates variable-size entries. A recordless `stts` claiming
123 records succeeds. Verbose output cannot reveal actual timing/chunk/edit data.

Fix: check record lengths with bounded arithmetic, then expose useful summaries
and optional bounded record display. Decode signed media time and versioned edit
entries. Validate constant versus variable stsz rules, stsc ordering and positive
indices, duration/count totals and chunk offsets with file/track context.
Treat cross-box consistency as a separate validation pass, with diagnostics.

### F12 — P2: version/flag and fixed-length validation is incomplete (reproduced/static)

Locations: `boxes/movie_header.rs:27–78`, `track_header.rs:32–93`,
`media_header.rs:26–69`, and all FullBox parsers under `src/isobmff/boxes/`.
Movie/track/media headers interpret every non-1 version as 0. Other parsers mostly
record a version without enforcing a supported layout. `mvhd` accepts only 28/40
bytes despite the required tail (100/112-byte complete payloads), omitting matrix
and next-track-ID diagnostics. Zero timescale displays NaN/inf. All-ones unknown
duration is displayed as a huge ordinary duration. Packed language values are
converted to characters without validity checks. Reserved fields/required flags
are generally ignored.

Fix: validate complete layouts independently of how many fields are displayed;
use explicit version dispatch and preserve unsupported versions as opaque.
Diagnose invalid timescale, track ID, language, required flags and reserved bits;
render unknown duration intentionally. Keep QuickTime/ISO interpretations distinct.
Add min/exact/trailing lengths, v0/v1/unknown, sentinel and signed fixed-point cases.

### F13 — P2: trailing bytes and malformed strings are silently tolerated (static)

Locations: `boxes/file_type.rs:25–32`, `chapter.rs:21–28`,
`data_reference.rs:62–75,118–133`, `handler.rs:30–43`.
Incomplete brand/track-ID words are discarded. Missing required URL/URN
terminators or fields can yield successful empty strings. hdlr assumes one
null-terminated string dialect; QuickTime counted names need distinct handling.
Lossy UTF-8 and trimming all trailing NULs conceal encoding/structure defects.

Fix: distinguish permitted padding from invalid remainder, preserve raw bytes,
and emit encoding/termination diagnostics. Test 1–3-byte remainders, empty legal
strings, missing/interior terminators, malformed UTF-8 and counted QuickTime names.

### F14 — P2: blanket 1 MiB cutoff loses metadata; total memory remains unbounded (reproduced/static)

Location: `src/isobmff/dissector.rs:300–340`; ID3v2 `v3.rs:155–190`, `v4.rs:160–195`.
Every leaf above 1 MiB is skipped, not just mdat. Large artwork loses even its
format/size interpretation, large tables lose their headers, and `--dump` gives
no omission notice. Many smaller leaves are all retained, so total memory scales
with file payload. Small mdat/free payloads are unnecessarily copied. ID3v2
allocates the entire declared tag even for header-only output, and does so before
checking available file length. Unsynchronization/artwork add further copies.

Fix: use bounded prefix reads, lazy ranges or streaming summaries; skip media
payload by type and report skipped/truncated data explicitly. Establish aggregate
byte/node/output budgets and validate declared lengths before allocation. Test
threshold-1/exact/+1, many small boxes, sparse large mdat, large artwork, truncated
ID3v2 tags, and header-only resource usage.

### F15 — P2: iTunes values are incomplete and type information is truncated (reproduced/static)

Locations: `src/isobmff/dissector.rs:284–295`, `itunes_metadata.rs:20–38,104–149`.
Only the first `data` child is decoded; additional values are visible only as raw
children. The type indicator is reduced to its low byte, allowing unknown types
to alias known text/integer types. Locale/version are discarded. Implicit binary
values become lossy text, short track/disk tuples lack useful errors, and an odd
UTF-16 byte is dropped by `chunks_exact`. The two-value probe renders only `first`.

Fix: preserve full type and locale information, represent all values, and use
binary fallback for unrecognized implicit types. Validate integer sizes, tuples,
UTF-16 lengths/surrogates and encodings. Tests must include repeated/localized
values, unsupported type values, malformed integers, cover images and custom
`----` entries. Verify per-dialect type definitions before extending the mapping.

### F16 — P2: sample-entry and metadata-key hierarchies are missing (static)

Locations: `boxes/sample_table.rs:27–45`, `dissector.rs:317–340`, `box.rs:44–126`.
`stsd` returns format strings only, so nested codec configuration, encryption and
visual/audio parameters are unreachable as box children. `mdta`/`keys` and indexed
`ilst` entries are not decoded. Numeric types are destroyed by F09. Apple defines
metadata item types as key indices and permits arrays of value atoms in its
[metadata item layout](https://developer.apple.com/documentation/quicktime-file-format/metadata_item_atom).

Fix: dispatch sample entries by type/context with validated fixed prefixes before
children. Start with visual/audio bases, then AVC/HEVC/AAC/Opus/FLAC/ALAC and
protected entries. Add keys/index resolution and unknown-index diagnostics.
Do not globally classify sample entries as ordinary child-only containers.

### F17 — P1: UTF-16 description delimiters are searched at byte boundaries (reproduced)

Locations: `src/id3v2/text_encoding.rs:159–174`, `frames/attached_picture.rs:54–61`.
Both loops increment by one even for UTF-16. A little-endian `A` followed by a
terminator (`41 00 00 00`) matches `00 00` at the wrong alignment. Valid TXXX,
WXXX, COMM, USLT and APIC content can fail decoding or split at the wrong byte.
The TXXX probe exits 0 but loses both description and value through F05.

Fix: scan UTF-16 in two-byte steps relative to each string's start. Keep BOM/byte
order state explicit and validate required delimiters. Test BE/LE, empty strings,
odd lengths, surrogate pairs, BOM rules, and binary picture bytes following text.

### F18 — P1: ID3v2.4 extended-header offset skips the first frame (reproduced)

Location: `src/id3v2/dissectors/v4.rs:223–224`.
The code adds four to a size that already includes its own size field. A valid
six-byte extended header followed by TIT2 starts parsing at byte 10 rather than
6 and loses the title. See `docs/id3v2.4.0-structure.txt`, section 3.2.

Fix: use v4's inclusive size, keep v3's distinct size semantics, validate minimum
length, flag-byte count and optional fields. Add paired v3/v4 extended-header,
CRC/restriction, truncation and following-frame fixtures.

### F19 — P1: ID3v2 frame transformations are ignored/misapplied (reproduced/static)

Locations: `src/id3v2/dissectors/v3.rs:44–50,199–205`,
`v4.rs:44–50,204–210`; `src/id3v2/tools.rs:328–339`.
v4 reverses unsynchronization on the whole tag before using on-disk frame sizes;
individual frame unsync flags are ignored. Group IDs, encryption method bytes,
compression and data-length indicators are passed to content decoders as data.
The frame-unsync probe splits one title into two strings. Embedded frames repeat
the same errors. v4 sizes count the transformed on-disk data: see local structure
spec sections 4 and 4.1.2. v3 tag-level unsync must retain its different semantics.

Fix: slice frames by validated on-disk size, process version-specific additional
fields and transformations in specification order, and explicitly retain opaque
compressed/encrypted content when decoding is unsupported. Preserve raw bytes
separately from decoded data. Test each flag and permitted combinations, including
nested frames and adjacent frames after unsync expansion.

### F20 — P2: unknown ID3v2 frames and malformed headers are handled inconsistently (static)

Locations: `src/id3v2/tools.rs:148–205,237–348`, both version dissectors.
Hardcoded frame allowlists confuse unsupported IDs with invalid IDs; experimental
X/Y/Z frames are legitimate. Embedded parsing stops at the first unknown ID,
losing later known siblings. Alphabetic syntax checks allow lowercase even though
frame IDs use uppercase A–Z/digits. Invalid synchsafe bytes are printed as errors
but masked and used anyway. Footer/extended-header contents lack full validation;
truncated frames often stop with success. Header I/O errors become “no header”.

Fix: separate syntax, known-version constraints and decoder availability. Preserve
valid unknown frames, validate synchsafe bytes and reserved flags, propagate I/O
errors, and validate footer identity/size when flagged. Test unknown frames between
known siblings, experimental IDs, lowercase IDs, invalid size bytes and footers.

### F21 — P2: displayed raw bytes and offsets can be misleading (static)

Locations: `src/id3v2/tools.rs:351–397`, `dissectors/v3.rs:47`, `v4.rs:47`,
`tools.rs:332`, `src/isobmff/dissector.rs:91–109`.
ID3v2 frame offsets start at tag payload zero despite documentation saying file
offsets; embedded offsets start at the subframe slice, omitting its parent prefix.
Frame size bytes are reconstructed as big-endian even for v4 synchsafe encoding
(e.g. size 128 appears as `00 00 00 80`, not on-disk `00 00 01 00`). After unsync,
dumps may be decoded bytes labelled raw. ISOBMFF dumps always start at zero and
exclude container prefixes without saying so. Formatting a manually constructed
short frame ID also indexes four bytes without checking its public invariant.

Fix: distinguish absolute/relative/decoded offsets, preserve encoded header bytes,
label payload-relative dumps, and enforce four-byte IDs in types. Test v4 sizes
>=128, nonzero file offsets, embedded prefixes, unsync and UUID origins.

### F22 — P2: CLI output does not reliably obey options or handle output failures (static/probe)

Locations: `src/id3v2/tools.rs:170–185`, `src/isobmff/dissector.rs:48–51,360–386`,
`src/main.rs:34–49`, `src/hexdump.rs`.
ID3v2 raw headers print even with `--data`. `--header` still parses all ISOBMFF
boxes and can fail on irrelevant later content. `--dump` alone does not reveal
verbose-filtered boxes; all `data` payloads above 1 KiB are presumed images for
truncation. ANSI escapes occur in captured output. Standard print macros can panic
on broken pipes; untrusted metadata control characters are printed verbatim.
Missing-file errors lack operation/path context.

Fix: define option combinations, separate dissection from rendering through a
fallible writer, provide terminal-aware color and readable escaping, and handle
BrokenPipe deliberately. Limit dumps by actual content type with an explicit
notice. Test stdout/stderr, redirection, closed pipes, control characters, and all
flag combinations. Unknown-format exit policy should be documented explicitly.

### F23 — P2: no automated correctness coverage or release quality gate

Locations: all `src/`; `.github/workflows/build.yml`, `release.yml`.
There are no unit/integration tests. Build CI tests only on Linux; other runners
compile. Release CI checks branch ancestry but does not require tests/lints on the
release commit. Build CI does not trigger for main pushes/PRs. Both use an unpinned
nightly and Cargo.toml has no minimum Rust version despite modern language/library
features. The current nightly already reports two lint failures.

Fix: make meaningful tests and lint/format gates mandatory for release candidates,
run relevant tests on all supported OSes, and choose/document a reproducible
compiler/MSRV strategy. Consider `--locked` for verification. Verify release tag
version matches Cargo files. A changed CI policy is a project decision to record
when implemented; this review does not assert any remote run failed.

### F24 — P3: Rust conventions are only partially met

Locations: throughout `src/`, especially `cli.rs`, `content.rs`, `tools.rs`,
`frames/*.rs`, `boxes/sample_table.rs`, `boxes/data_reference.rs`, plus
`Cargo.toml` and `.rustfmt.toml`.
No direct `.unwrap()`, `.expect()`, or unsafe blocks were found in the original
review: positive findings. The updated skill adds these concrete migration gaps:

- Errors mix `Result<_, String>` and boxed Error. There is no `anyhow` dependency,
  `src/lib.rs`, `pub use anyhow::Result;`, or shared `require!` macro.
- Formatting is already aligned with the latest skill: `.rustfmt.toml:46` sets
  `max_width = 167`, and function signatures may remain on one line when they fit
  that width. The existing 167/133 width/alignment settings are not migration
  defects. Retain the configuration and check formatting after implementation.
- `Cargo.toml:6–7` uses package-level `[lints.clippy]`; the updated skill asks for
  documented crate-level allowances because of editor schema compatibility.
- Compound bare/negated conditions remain; AGENTS.md is stricter than the skill's
  direct-variable exception. Frame dispatch uses `continue` branches at
  `dissectors/v3.rs:276,284` and `v4.rs:279,289` rather than the required branch
  chains. Preserve offset advancement when restructuring these loops.
- Several public types/functions lack documentation; many frame type doc comments
  attach to imports rather than structs. Fallible APIs generally lack `# Errors`.
  Non-test glob imports and multiple independent box components per file remain.

Fix: add `anyhow` to Cargo.toml/Cargo.lock, re-export its Result from `src/lib.rs`,
construct errors with `anyhow!()` and preserve source/type/path/offset context.
Keep recoverable format diagnostics as structured domain data; an anyhow migration
must not erase F05's distinction between malformed and unsupported content.
Define the skill's exported `require!` once in lib.rs and use it only for
function-entry preconditions before any real work. Keep checks based on decoded
fields, inner-loop conditions and recovery decisions as ordinary conditional
logic. Do not use the macro as a blanket replacement for every early return.

Retain the existing 167-column formatting and signature-width convention; the
previously proposed width migration is no longer needed. Move the documented
`clippy::bool_comparison` allowance to every applicable crate root (library and
binary are separate crates); do not accidentally drop it during module migration.
Remove the package lint table after confirming equivalent coverage. Fix actual
Clippy findings rather than suppressing them. Attach rustdoc to the intended
items, use module docs/explicit imports and split independent major components
while keeping tightly coupled entry types together.

### F25 — P3: duplicated logic and redundant state violate the strengthened DRY rules

Locations: `src/dissector_builder.rs:31–32`, `id3v2/frame.rs:69–85,208–242`,
`id3v2/frames/chapter.rs:144–279`, `isobmff/dissector.rs:74–109,156–203`,
`isobmff/box.rs:75–126`, `isobmff/itunes_metadata.rs`, `cli.rs:58`, `hexdump.rs`.
Detection constructs three boxed dissectors just to choose one. Rendering builds
intermediate Strings and per-line allocations; hexdumps allocate per byte.
`embedded_frames: Option<Vec<Id3v2Frame>>` duplicates the CHAP/CTOC child model and
adds redundant absence/empty states. Content-less get_text/get_url fallbacks
cannot recover text. v3/v4 duplicate frame walking/rendering; iTunes metadata
classification is duplicated in box.rs/dissector.rs; track/disk tuple decoding is
repeated in itunes_metadata.rs. `DissectOptions::from_flags` takes five positional
booleans despite the new preference for grouped arguments. Large parent dumps can
duplicate nested artwork despite per-APIC truncation.

Fix: extract logic repeated in two or more places into focused shared helpers,
using explicit version/dialect parameters where semantics differ. Centralize
metadata classification/dispatch facts so descriptions, container rules and
available decoders cannot drift independently. Use option/context structs for
related output flags and read/depth/resource parameters; retain distinct on-disk
v3/v4 behavior behind the shared traversal rather than merging incompatible rules.

Remove redundant embedded_frames state if CHAP/CTOC owns all children; if a separate
collection remains necessary, use Vec with empty meaning absence. Return slices
from collection getters. Use Option for absent non-collection values; do not add
Invalid/Unknown/None enum variants merely to avoid Option. Opaque unknown protocol
types carrying raw identity/bytes remain legitimate domain states, as do explicit
malformed/unsupported/skipped diagnostic outcomes. No `&Vec` getter or string-based
filesystem-prefix/placeholder violation was found in the targeted scan; apply
slice getters, Path::starts_with and Path::join when introducing those APIs without
inventing unrelated path or serde features.

Write directly to a buffered writer and use byte ranges/shared ownership where
it simplifies bounded reading. Measure memory/throughput before claiming an
optimization; prioritize F03/F04/F14 over cosmetic micro-optimizations.

### F26 — P2: documented support exceeds actual decoding and validation

Locations: `README.md:9–28,281–316`, `AGENTS.md` Technical Implementation,
`src/isobmff/box.rs:129–399`.
The description table has 221 names, but only 21 typed decoder dispatch cases,
one unreachable. Several are count-only summaries. Codec/sample-entry labels do
not imply decoded configurations; fragmentation, encryption and item metadata
are largely opaque. “Full compliance”, “Memory Efficient — Streaming”, complete
frame-flag handling and general MacRoman claims conflict with F08–F20. Some codec
labels also overstate format/profile knowledge (e.g. `mp4a` always AAC, `dvhe`
always profile 8, and AVC entry distinctions need checking).

Fix: publish capability levels and limitations, correct descriptions against the
registration authority and applicable codec specification, and distinguish broad
structural recognition from semantic validation. Do not promise all registered
boxes: prioritize the coverage roadmap below. The [MP4 Registration Authority](https://mp4ra.org/registered-types/boxes)
is a naming/registration reference, not evidence that this tool supports a box.

## ISOBMFF decoder coverage matrix

Every row has **no automated tests** at baseline. All offsets below refer to
payload, excluding the ordinary box header. “Decoded” means implemented fields,
not proof of complete validation.

| Type | Current content | Missing/error coverage | Planned work |
| --- | --- | --- | --- |
| `ftyp` | major/minor/compatible brands | partial trailing brand, raw codes, detection layouts | F09/F10/F13 |
| `mvhd` | times/rate/volume | full tail, versions, matrix, next ID, sentinel/scale | F12 |
| `tkhd` | times/ID/flags/layer/group/volume/dimensions | crash bounds, matrix, dialect flags, versions | F01/F12 |
| `mdhd` | times/language | versions, language, scale/sentinel/reserved | F12 |
| `hdlr` | type/manufacturer/name | ISO/QT dialect, mdta label, termination | F08/F13/F16 |
| `vmhd` | graphics mode/opcolor | versions, flags and reserved semantics | F12 |
| `smhd` | balance | versions, flags/reserved | F12 |
| `nmhd` | version | flags/version/length | F12 |
| `dref` | decoder exists but never reached | prefix/count/children integration | F06 |
| `url ` | flags/location | terminators, flags/version, context | F13 |
| `urn ` | name/location | required fields/terminators, flags/version | F13 |
| `stsd` | count + format names | size/count validation, entry bodies/children | F03/F16 |
| `stts` | count only | duration records and totals | F11 |
| `stsc` | count only | chunk mapping records and invariants | F11 |
| `stsz` | default size/count | variable size array and totals | F11 |
| `stco` | count only | offsets, file bounds and chunk mapping | F11 |
| `co64` | count only | 64-bit offsets, bounds and mapping | F11 |
| `elst` | count only | v0/v1 records, signed media time, rate | F11 |
| `chap` | track IDs | trailing bytes, track reference resolution | F13 |
| `mean` | version/namespace | flags/version, parent-sensitive layout | F08/F12 |
| `name` | version/name | parent/dialect-sensitive layout | F08/F12 |
| `data` via iTunes parent | first typed value | all values, full type, locale, malformed/large data | F14/F15 |

Core pure containers (`moov`, `trak`, `mdia`, `minf`, `stbl`, `edts`, `dinf`,
`mvex`, `moof`, `traf`, `mfra`, `sinf`, `rinf`, `udta`, `tref`, `ilst`, `trgr`,
`grpl`, `schi`) recurse without checking placement/cardinality. `meta`, `dref` and
`ipro` require the distinct prefix/dialect repairs above. Metadata-named containers
are recognized globally, without validating ancestry. `mdat`, `free`, `skip` and
`wide` generally need structural handling and explicit payload policy, not full
payload decoding.

## Missing format coverage: separate features from defects

These are enhancement candidates unless existing claims require them. Each group
needs its own specification and version/flag/length fixtures before implementation.

| Order | Family | Initial scope and acceptance |
| --- | --- | --- |
| A | Existing ordinary sample tables | Repair all current decoders first; add `ctts` v0 unsigned/v1 signed offsets, `stss`, `stz2` 4/8/16-bit sizes; verify sample totals |
| B | Fragmented media | `styp`, `mehd`, `trex`, `mfhd`, `tfhd`, `tfdt`, `trun`; interpret defaults and optional fields, signed data offsets and versioned composition offsets |
| C | Indexing/streaming | `sidx`, `ssix`, `tfra`, `mfro`, `prft`, `emsg`; versioned widths, offsets, timescales and event strings; `pdin` as lower priority |
| D | Codec/sample entries | visual/audio/subtitle prefixes; `avcC`, `hvcC`, `av1C`, `vpcC`, `esds`, `dac3`, `dec3`, Opus/FLAC/ALAC config; bounds and nested descriptors; `pasp`, `clap`, `colr`, `btrt`, HDR boxes |
| E | Protected media | protected sample entries, `frma`, `schm`, `schi`, `tenc`, `pssh`, `senc`, `saiz`, `saio`; IV/subsample sizes, scheme/version/flags; no decryption required |
| F | Metadata/items | `keys`, numeric `ilst`, `iinf`/`infe`, `iloc`, `pitm`, `iref`, `iprp`/`ipco`/`ipma`, `idat`, `xml `, `bxml`; version-dependent ID/offset widths and references |
| G | Advanced tables | `sdtp`, `sbgp`, `sgpd`, `subs`, `stsh`, `padb`, `stdp`; consistent sample counts and bounded entries |
| H | References and legacy formats | generalize `chap`-style track IDs for applicable tref types; legacy MOV containers/metadata and UUID-specific formats by confirmed demand |

Types such as `keys`, `pssh`, `tenc`, `senc`, `saiz`, `saio`, `iprp`, `ipco`,
`ipma`, `infe`, `dOps` and `dfLa` have no named support in the current registry.
Descriptions `tfxd`/`tfrf` do not implement the UUID-based Smooth Streaming forms.
Codec support does not require decoding audio/video bitstreams: inspect their
container/configuration structures and clearly report opaque payloads.

## Ordered implementation checklist

Each numbered step is independently reviewable. Add regression tests before its
behavior change, update documentation for observable behavior, apply the semantic
versioning skill to code changes, and keep Cargo.toml/Cargo.lock synchronized.
Commit only when explicitly requested. Checkboxes refer to implementation, not
completion of this review. The updated skill is the target coding standard;
listed dependency, source and configuration migrations are still pending.
Additional architectural proposals become conventions when implemented and
recorded in AGENTS.md/UPDATES.md. Preserve the 26 finding IDs and 16 step IDs for
tracking; steps 03/04 now put the shared library foundation before diagnostic
migration.

For steps 01/02, introduce the minimal lib.rs Result re-export and require! macro
from step 03 when first needed by new entry guards; a full library refactor must
not delay the crash fixes. Record that prerequisite as partially done, and do not
copy temporary macro definitions into separate modules.

### Execution order (adopted 2026-11-06)

Step IDs stay stable for tracking, but work runs in this order: the small P1
ID3v2 fixes (F17, F18) move ahead of the large refactors, and step 16 is split so
CI enforces tests as soon as tests exist. Each step uses its own
`feature/step-NN-<slug>` branch.

| Phase | Steps |
| --- | --- |
| A — CI green and P1 fixes | 00, 01, 10a (F17), 10b (F18), 02 |
| B — Foundation | 03, 16a (CI gates, README overclaims), 04 |
| C — Correct existing features | 05, 06, 07, 10c–f (F19/F20), 11, 08, 09 |
| D — Coverage | 12, 13, 14 |
| Throughout / closing | 15, 16b |

Decisions taken with this order: exit status 0 = clean, 1 = fatal error,
2 = completed with malformed known structures (unsupported, opaque or skipped
content stays 0); robustness tooling is a `proptest` dev-dependency plus a
manually run `cargo-fuzz` crate in `fuzz/`.

- [x] **00 — Clippy baseline.** Fixed `needless_bool` in `detect_mpeg_sync` and
  replaced `chunks_exact(2)` with `as_chunks::<2>()` for iTunes UTF-16 values, so
  strict Clippy (and therefore CI) passes again. The dropped odd byte remains
  F15 work.
- [x] **01 — Crash and progress guards (F01–F03).** Done in 3.0.1: new
  bounds-checked `ByteReader` (`src/byte_reader.rs`); tkhd requires the complete
  84/96-byte layout and rejects unknown versions; the box walker validates
  headers and sizes against the bytes left in the parent before any offset
  arithmetic and accepts any `Read + Seek` source; stsd rejects entry sizes
  below 8, overlong entries, missing entries and counts that cannot fit. The
  step 03 prerequisite is partially done: `src/lib.rs` with `pub use
  anyhow::Result;`, the exported `require!`, and the documented
  `clippy::bool_comparison` allowance in both crate roots (the Cargo.toml lint
  table is removed). Trailing bytes after the tkhd layout or the last stsd entry
  are still accepted silently (F13). Original step text follows.
  **01 — Crash and progress guards (F01–F03).** Repair tkhd bounds, checked box
  arithmetic and stsd entry progress. Start with colocated tests so this does not
  depend on a library refactor. Acceptance: every truncation and overflow fixture
  returns a controlled error; huge declared counts do bounded work; debug/release
  agree. Files: track_header.rs, sample_table.rs, dissector.rs.
- [x] **02 — Resource limits (F04/F14).** Done in 3.0.4: `src/limits.rs` adds
  `DissectLimits` (box depth 32, embedded frame depth 4, 1,000,000 nodes,
  256 MiB retained payload) and a per-dissection `Budget` that records each
  exhausted limit once as a printed warning. ID3v2 CHAP/CTOC decoding passes a
  `FrameContext` (version, depth, budget) and stops below the limits while the
  parent keeps its raw bytes; the unused `embedded_frames` field is removed.
  ISOBMFF aborts beyond the node limit and stops reading leaf payloads beyond
  the byte limit. ID3v2 tag sizes are checked against the file length before
  allocation, and header-only output no longer reads the tag body. A 56 KB
  probe with 2,000 nested CHAP frames dropped from 434 MiB to 2.3 MiB peak
  memory. Lazy payload ranges remain step 09. Original step text follows.
  **02 — Resource limits (F04/F14).** Bound embedded depth/nodes/bytes, validate
  declared tag length before allocation, and make header-only paths avoid payload
  buffering. Acceptance: nested/large/truncated fixtures stay within documented
  budgets and report limit exhaustion. Files: ID3v2 tools/dissectors/frames and
  ISOBMFF dissector. Depends on 01; later lazy payload work can be a second patch.
- [x] **03 — Shared library/error foundation (F24/F25).** Done in 3.0.5: every
  fallible function returns `anyhow::Result` (`String` and `Box<dyn Error>`
  errors are gone); dissectors read `&mut dyn ReadSeek`; `dissect_file` and
  `dissect_source` are the public entry points and `main.rs` only parses the
  CLI; `DissectArgs` (clap `Args`) converts into `DissectOptions`; detection
  uses a static dissector list. Shared fixtures live in `src/test_fixtures.rs`;
  `tests/robustness.rs` holds 6 proptest properties; `fuzz/` has three
  cargo-fuzz targets. First fuzz run (2026-11-06, cargo-fuzz 0.13.2, 5 minutes
  per target in parallel, seeded with the fixture samples, max input 16 KiB,
  10 s timeout): `dissect_any` 3.9M runs, `dissect_isobmff` 1.7M runs,
  `dissect_id3v2` 2.2M runs; no crashes, timeouts or out-of-memory reports. `require!` semantics are tested. Rendering still
  prints during dissection, so robustness and fuzz runs write to stdout until
  step 04. Original step text follows.
  **03 — Shared library/error foundation (F24/F25).** Add anyhow to
  Cargo.toml/Cargo.lock and `pub use anyhow::Result;` plus the documented exported
  require! macro to src/lib.rs. Organize private modules before public re-exports
  and any remaining aliases; make main.rs delegate to the library. Migrate
  fallible application/dissection APIs to the shared Result and anyhow! errors,
  retaining standard trait-required return types such as fmt::Result. Share
  fixture builders and grouped option/context types. Move the documented boolean
  lint allowance to applicable crate roots. Acceptance: caller-visible error
  context survives; require! evaluates its condition once, returns only when
  false, evaluates its return expression only on failure, and works for Result,
  Option and bare return values. Exercise both library and binary compilation.
  Depends on 01; the minimal prerequisite may accompany 01/02 as described above.
- [x] **04 — Error and decoding status contract (F05).** Done in 3.1.0:
  dissectors return a `DissectedFormat` model and record problems in a
  `DissectSession`; `Dissection::render` writes to any `Write`, so nothing
  prints during dissection. Diagnostics are `Malformed`, `Unsupported` or
  `LimitExceeded` with path and offset (the plan's separate `Skipped` kind was
  not needed: payload skips are a documented policy, not a finding). The CLI
  prints them on stderr after the output and exits 0/1/2. ISOBMFF leaf and
  iTunes decode failures keep the raw box; an invalid box header ends only its
  parent. ID3v2.3/2.4 share one walker (`id3v2/walker.rs`), model
  (`id3v2/tag.rs`) and renderer (`id3v2/render.rs`), replacing the two
  duplicated 500-line dissectors and their `continue` guards; frame decode
  failures, zero-size and oversized frames, invalid extended headers,
  synchsafe violations and tags larger than the file are diagnostics.
  Frame IDs defined only for the other version are `Unsupported` (exit 0)
  until 10d. `--data` no longer prints the raw tag header (part of F22).
  `tests/cli.rs` covers status and stderr through the real binary; fuzzing
  (3 minutes per target, 6.3M runs) found no failures. Original step text
  follows.
  **04 — Error and decoding status contract (F05).** Separate decoding from
  a fallible output writer; expose previously discarded errors and specify CLI
  exit semantics. Preserve malformed, unsupported, skipped and decoded outcomes
  with type/path/offset context as meaningful domain states. Use Option for absent
  decoded values and plain collections for diagnostics/children; do not add
  sentinel enum variants just to represent absence. Acceptance: bad known payloads
  never appear silently successful, safe siblings remain inspectable, and
  subprocess tests verify stderr/status through actual dispatch. Files:
  media_dissector.rs, frame.rs, box.rs, format dissectors, diagnostic component and
  main.rs. Depends on 03.
- [x] **05 — Box identity and container prefixes (F06–F09).** Done in 3.2.0:
  box types are raw `FourCc` bytes with escaped display; `uuid` user types are
  part of the 24/32-byte header and truncated user types are malformed.
  `container.rs` decides container kinds from the box and its parent: every
  `ilst` child is a metadata item (including binary key indices), item codes
  elsewhere are leaves, and `mean`/`name` use the iTunes layout only inside
  `----`. `dref` (FullBox + u32 count) and `ipro` (FullBox + u16 count)
  prefixes are decoded, kept as raw prefix bytes and compared with the actual
  children; `meta` is detected as QuickTime (first child `hdlr`) or ISO
  FullBox, and a missing FullBox header is malformed. The parent type is passed
  down as a `Scope`; the full ancestry and `keys` handler context are left for
  step 09, which needs them. Fuzzing the ISOBMFF targets for 3 minutes each
  (5.2M runs, seeded with the new structures) found no failures. Original step
  text follows.
  **05 — Box identity and container prefixes (F06–F09).** Raw FourCC/UUID
  representation; bounded dref/ipro prefixes; parent/dialect context for meta and
  metadata entries. Acceptance: header sizes, count validation and child offsets
  are correct for both normal/extended forms. Depends on 03/04.
- [x] **06 — Detection (F10).** Done in 3.3.0: `can_handle` receives the
  source instead of a fixed 12-byte header, and short sources are "not this
  format" rather than errors. ID3v2 needs only its 10-byte header. ISOBMFF is
  detected structurally by walking up to 4 top-level headers with the
  validated header parser: `ftyp`, `styp`, `moov`, `moof` or `sidx` after only
  `free`/`skip`/`wide`/`mdat`/`uuid`, so any brand, leading `free`,
  extended-size `ftyp`, fragment segments and old MOV layouts are found; the
  brand allowlist is gone (the brand stays visible in the `ftyp` output, so no
  separate notice was added). MPEG frame sync without a tag is its own "MPEG
  audio" result instead of ID3v2.3. `--format id3v2.3|id3v2.4|isobmff`
  overrides detection and fails with exit 1 if the source does not match.
  Fuzzing `dissect_any` for 3 minutes (2.7M runs, seeded with the new
  layouts) found no failures. Original step text follows.
  **06 — Detection (F10).** Implement bounded structural probing, short-file
  handling and brand-independent recognition; decide explicit override behavior.
  Acceptance: ten-byte ID3v2 and supported ISOBMFF layouts select the right
  dissector without classifying arbitrary bytes as a known format. Depends on 05.
- [x] **07 — Existing header/string decoders (F12/F13).** Done in 3.4.0 for
  ftyp/styp, mvhd, tkhd, mdhd, hdlr, vmhd, smhd, nmhd, dref, url, urn, chap,
  mean, name, ipro and meta; the sample and edit tables stay with step 08.
  Decoders read through `ByteReader` and `FullBoxHeader::read` with explicit
  supported versions; other versions raise `diagnostic::Unsupported`, which
  the report classifies as unsupported. Complete layouts are required (mvhd
  100/112 bytes with matrix and next track ID). Defects that still allow
  decoding go to a `problems` list and become malformed diagnostics beside the
  decoded fields: zero timescale (durations then omit seconds instead of
  NaN), zero track or next-track ID, invalid packed language (QuickTime
  Macintosh codes and 0x7FFF are accepted), vmhd flags other than 1, partial
  ftyp brands or chap IDs, track ID 0 in chap, unterminated or non-UTF-8
  strings and non-zero bytes after them. hdlr reads QuickTime counted names
  for `mhlr`/`dhlr` components; `url` locations and `urn` names are required
  unless self-contained. All-ones durations display as unknown. Shared
  helpers live in `src/isobmff/fields.rs`. A table-driven test checks 22
  outcomes through the real dispatcher; fuzzing the ISOBMFF targets for 3
  minutes each (5.4M runs) found no failures. Mac-epoch date formatting was
  not added; timestamps stay raw. Original step text follows.
  **07 — Existing header/string decoders (F12/F13).** Validate all 21 current
  decoder layouts and supported versions/flags; fix sentinel/timing/language and
  context-sensitive strings. Acceptance: each matrix row has valid, boundary and
  malformed tests, with errors exposed through the real dispatcher. Depends on 05.
- [x] **08 — Sample/edit tables (F11, coverage A).** Done in 3.5.0: stts,
  ctts (v0 unsigned, v1 signed), stsc, stsz, stz2 (4/8/16-bit), stco, co64,
  stss and elst (v0/v1, signed media time, rate) decode every record after
  checking `count x record size` against the payload, report trailing bytes,
  ordering and index problems, and display totals plus the first 10 entries.
  `track_check.rs` compares sample counts (stts/ctts/stss against stsz),
  the stsc chunk mapping against the chunk offsets, stsc description indexes
  against stsd, and chunk offsets against the file length. sample_table.rs
  was split into one file per box family; stco/co64 and stsz/stz2 share
  one type each. Tables above the 1 MiB leaf limit are still not read
  (step 09). Original step text follows.
  **08 — Sample/edit tables (F11, coverage A).** Decode and validate current
  records, then ctts/stss/stz2; introduce a separate track-consistency pass.
  Acceptance: v0/v1, constant/variable size, record totals, signed edits and chunk
  bounds are covered. Depends on 07; split by box into small changes.
- [x] **09 — Metadata fidelity and lazy payloads (F14–F16).** Done in 3.6.0:
  every `data` box inside an `ilst` item decodes into its own `ItunesValue`
  with the full 24-bit type code, type set and locale; Apple's fixed-width
  integer and float types are decoded, unknown and implicit types are shown
  as binary, track/disk pairs share one decoder, and odd-length UTF-16 or
  invalid UTF-8 is malformed. The separate `itunes_content` field is gone.
  `keys` boxes are decoded and indexed `ilst` items are resolved after the
  `meta` box is walked; a missing index is malformed. A `Walker` reads leaf
  payloads only when a decoder needs them (up to `max_decoded_payload`,
  64 MiB, reported as a limit beyond that) or for `--dump`, which keeps at
  most 4 KiB per box (128 bytes for images) with a "shown" note; the blanket
  1 MiB cutoff is gone, decoded payloads are dropped, and only dump prefixes
  count against the retained-byte budget. Instead of storing byte ranges and
  reading during rendering, the dump policy is applied during dissection,
  which needs no source access while rendering. Original step text follows.
  **09 — Metadata fidelity and lazy payloads (F14–F16).** Preserve all values,
  type/locale/raw bytes, implement keys/indexed ilst, and bounded artwork previews.
  Acceptance: multi-value/localized/custom metadata and >1 MiB artwork remain
  informative with explicit omission notices. Depends on 05/07.
- [x] **10 — ID3v2 correctness (F17–F20).** Sub-patch status: [x] 10a UTF-16
  alignment (F17, v3.0.2): one `find_terminator_offset` scanner advances in whole
  code units and is used by TXXX, WXXX, COMM/USLT, multi-value text and APIC;
  [x] 10b extended header
  (F18, v3.0.3): v2.4 uses the inclusive synchsafe size (minimum 6, one flag
  byte), v2.3 keeps `4 + size`, and both are bounds-checked; [x] 10c–f (F19/F20, v3.7.0): `FrameFormat` undoes v2.4 per-frame and tag-wide
  unsynchronisation per frame (sizes stay on-disk) and reads group,
  encryption and data length additions in flag order; v2.3 reads
  decompressed size, encryption and group bytes and keeps whole-tag
  unsynchronisation; compressed or encrypted frames stay opaque as
  unsupported; unknown flags and data length mismatches are malformed. One
  `walk_frame_list` serves top-level and embedded frames: frame IDs must be
  A-Z/0-9, unknown but valid frames are kept (other-version and undefined
  ones reported as unsupported, experimental ones silently), padding must
  be zero, and non-synchsafe v2.4 sizes end the list. `decode_synchsafe_int`
  is strict. The v2.4 footer is read and compared with the header, padding
  next to a footer is malformed, and the extended header flags, CRC,
  restrictions and v2.3 declared padding size are validated. Required-terminator
  diagnostics and BOM rules stay with 10c–f/F13. Original step text follows.
  Separate patches for UTF-16 alignment,
  extended-header sizes, frame flags/unsync, unknown IDs, synchsafe validation and
  footers. Acceptance: both versions and nested cases have paired golden fixtures;
  transformed input retains the following frame boundary. Depends on 02/04.
- [x] **11 — Trustworthy output (F21/F22).** Done in 3.8.0: ID3v2 frame,
  padding and diagnostic offsets are absolute file offsets; ID3v2.3
  tag-level unsynchronisation is mapped back through the removed byte
  positions, and frames inside transformed parent data are marked "in
  decoded data". Frame header lines show the size bytes as stored
  (synchsafe in v2.4). Dumps are labelled "Raw data" with file offsets or
  "Decoded data", APIC dumps note "... N of M bytes shown", and ISOBMFF dumps
  start at the payload's file offset, labelling container prefixes. A
  single `HexDump` display replaces the string-building hexdump functions
  and the duplicated embedded-frame dump. `--color auto|always|never` with
  per-stream terminal detection, `Printable` escaping of file-provided text
  (also in paths and diagnostics), and a quiet exit 0 on a closed output
  pipe were added. `--header` still walks the whole ISOBMFF tree, because
  diagnostics are reported regardless of the output selection. Original
  step text follows.
  **11 — Trustworthy output (F21/F22).** Correct raw size bytes and offsets,
  container prefix/UUID dump origins, flag combinations, escaping, color and broken
  pipes. Acceptance: exact-byte fixtures and CLI integration snapshots match,
  diagnostics retain context, redirected output is readable. Depends on 04/05/10.
- [x] **12 — Fragmentation/indexing (coverage B/C).** Done in 3.9.0:
  typed decoders for `mehd`, `trex`, `mfhd`, `tfhd`, `tfdt`, `trun`, `sidx`,
  `ssix`, `tfra`, `mfro`, `prft` and `emsg` (`styp` was already decoded),
  with every optional field following its flag and version, signed `trun`
  data and v1 composition offsets, decoded `SampleFlags`, and undefined
  flags reported as malformed. A new `fragment_check` pass resolves sample
  durations and sizes through trex, tfhd and trun, and checks tracks
  against trex, increasing sequence numbers, the mfro size and sample data
  within the file. Values were compared with ffprobe on ffmpeg-generated
  fragmented MP4, ISMV (tfra/mfro) and DASH init and media segments. Original
  step text follows.
  **12 — Fragmentation/indexing (coverage B/C).** Add each decoder with
  version/flag-dependent tests and cross-box default resolution. Acceptance:
  minimal init+media segments and malformed optional fields; compare summaries
  with a second mature implementation. Depends on 06/08.
- [x] **13 — Sample entries/configuration (F16, coverage D).** Done in 3.10.0:
  `stsd` is a container whose children are sample entries. Their layout
  follows the track handler recorded from `hdlr` (visual for `vide`, audio
  for `soun`, whatever the format code), with known format codes only as a
  fallback, so sample entries are not classified globally. Visual, audio
  (ISO v0/v1, QuickTime v0/v1/v2), `tx3g` and `wvtt` prefixes are validated
  before the children are walked; other entries keep their common fields.
  Typed decoders for `avcC`, `hvcC`, `av1C`, `vpcC`, `esds` (bounded
  descriptor tree, AudioSpecificConfig), `dac3`, `dec3`, `dOps`, `dfLa`,
  `alac`, `pasp`, `clap`, `colr`, `btrt`, `mdcv` and `clli`. F26 labels:
  `mp4a` no longer claims AAC, `dvhe` no longer claims profile 8, and the AVC
  variants describe in-band parameter sets and extractors correctly. Values
  were compared with ffprobe on ffmpeg-generated H.264/AAC, HEVC HDR10, AV1,
  VP9, Opus, FLAC, ALAC, AC-3, E-AC-3, MOV AAC and ProRes/PCM and tx3g files.
  Original step text follows.
  **13 — Sample entries/configuration (F16, coverage D).** Implement base
  visual/audio layouts before codec-specific children. Acceptance: nested config
  boxes are reachable and validated under correct parents. Depends on 05/08.
- [x] **14 — Protected/item/advanced formats (coverage E–H).** Family E done in
  3.11.0: `frma`, `schm` (with URI), `tenc` v0/v1 (pattern, constant IV),
  `pssh` v0/v1, `senc`, `saiz` and `saio` v0/v1. Protected `encv`/`enca`
  entries use the visual/audio layout of their track. `senc` records are
  decoded after the walk with the IV size of the track's `tenc` (found through
  `tkhd` or `tfhd`); without it they stay undecoded and say why. A new
  `protection_check` pass compares the `senc` sample count and subsample
  totals with `trun`/`stsz` sizes, `saiz` sizes with the `senc` records, and a
  single `saio` offset with the record position. ffmpeg CENC files decrypt as
  expected; the check found an ffmpeg 9.0.2 fragmented-CENC defect (audio
  `senc`/`saiz` accumulate earlier fragments, so ffmpeg itself decrypts them
  wrongly). Not covered: `enct` and other protected entries without a
  visual/audio handler, `seig` sample groups that override the IV size, and
  PIFF `uuid` boxes. Family F done in 3.12.0: `pitm` v0/v1, `iinf` (a
  container with a 16- or 32-bit entry count), `infe` v0–v3 (`mime` and
  `uri ` items), `iloc` v0–v2 with validated field widths and construction
  methods, `iref` v0/v1 (decoded with its reference boxes, whose ID width
  follows the `iref` version), `iprp`/`ipco` containers, `ipma` with 7- or
  15-bit property indexes, the properties `ispe`, `pixi`, `irot`, `imir` and
  `auxC`, and `xml `/`bxml`. A new `item_check` pass resolves item IDs of
  `pitm`, `iloc`, `iref` and `ipma` against `iinf`, property indexes against
  `ipco`, and file and `idat` extents. Checked against Apple HEIC files from
  `sips` (2x2 tile grid with `dimg` references and `idat`, alpha item with
  `auxl`/`auxC`) and ffmpeg AVIF files. `idat` contents and grid
  descriptors are not decoded. 3.12.0 also fixes a resource exhaustion from
  step 12: `trun` (and `senc`) records without fields were allocated once per
  declared sample, up to 2^32 times. Family G done in 3.13.0: `sdtp`, `stdp`
  and `padb` (sample count implied by their size), `stsh`, `subs` v0/v1,
  `sbgp` v0/v1 and `sgpd` v0-v3 with decoded `roll`, `prol`, `rap `, `sync`,
  `tele` and `seig` descriptions; version 0 and 2 descriptions of other types
  cannot be delimited and stay opaque. Sample tables and track fragments
  check these counts against `stsz` or the `trun` samples and resolve `sbgp`
  indexes against their own `sgpd` (fragment-local above 0x10000) or the
  track's. Compared with ffprobe on ffmpeg files (`sdtp` of AV1 and HEVC,
  `roll` groups of AAC and Opus). Family H done in 3.14.0: every child of
  `tref` is decoded as a track reference type box (`chap`, `hint`, `cdsc`,
  `tmcd`, `subt`, ...) and checked against the movie's track IDs; QuickTime
  `udta` text atoms with their language list (UTF-8 for packed ISO codes,
  Mac OS Roman for Roman-script Mac language codes, other Mac scripts left
  undecoded), ISO `cprt`, `gmhd`/`gmin`, the timecode track (`tmcd` sample
  entry, `tcmi`), `tapt` (`clef`, `prof`, `enof`), `chan` and `enda`.
  Checked against an ffmpeg MOV with a timecode track and metadata, whose
  timecode entry ends with an empty 16-bit source reference size that is
  now kept as padding. UUID-specific formats remain opaque: no demand has
  been confirmed. Original step text follows.
  **14 — Protected/item/advanced formats (coverage E–H).** Choose one family
  per work session, specify exact version support, and leave unrelated payloads
  explicitly opaque. Acceptance: family-specific fixtures and reference resolution
  with bounded arrays. Depends on 09/12/13 as relevant.
- [x] **15 — Conventions and performance cleanup (F24/F25).** Done in 3.14.1:
  the last bare boolean conditions got explicit comparisons, function-entry
  guards in the ID3v2 frame decoders use `require!`, every public function
  returning `Result` documents `# Errors`, doc comments that sat on `use`
  lines now document their types (or the module), the last glob import is
  explicit, and rustdoc builds without warnings. Indented content display
  (`Indented`) and the embedded ID3v2 frame heading (`EmbeddedFrameHeading`)
  replace four and two copies. A box family with its record types counts as
  one component per file, as decided for this step. Measured with
  `/usr/bin/time -l` on an hour-long MP4 (90,000 samples, 8.9 MB) and its
  fragmented form (360 fragments): a full verbose dissection takes about
  0.01 s and 4-11 MB of memory, so no performance change was made. Golden
  output of all fixtures is unchanged. Original step text follows.
  **15 — Conventions and performance cleanup (F24/F25).** Complete any
  remaining anyhow/require! adoption, rustdoc, imports, explicit booleans and
  component-file cleanup. Apply require! only at function entry; replace dispatch
  continue guards with if/else or let-chains, retaining legitimate log-and-skip
  match error arms. Extract repeated metadata/tuple/frame/rendering logic and
  replace positional flag groups with option structs. Remove redundant optional
  collections, expose slices and preserve meaningful unknown-format data.
  Retain max_width = 167 and single-line signatures that fit within that width;
  run rustfmt on implementation changes. No width-migration patch is needed.
  Confirm crate-root lint allowances replace Cargo.toml's table.
  Acceptance: docs, existing-width formatting and strict lint pass for all targets;
  tests preserve frame advancement, empty-child behavior, version-specific
  dissection and CLI flag semantics; measurements support performance changes.
  Depends on 03/04 for shared infrastructure. Apply the new conventions in every
  earlier step; this step closes remaining legacy gaps, not deferred compliance.
- [x] **16 — Documentation and release gates (F23/F26).** Sub-step status:
  [x] 16a (early CI gates and README claims): `rust-toolchain.toml` pins
  `nightly-2026-10-31`; build CI covers `main`, `develop`, `feature/**` and pull
  requests, runs fmt and strict Clippy once and `cargo test --locked
  --all-targets` on Linux, Windows and macOS before building; the release
  workflow adds a check job and per-OS tests before building and rejects tags
  that differ from the Cargo.toml version. README/AGENTS overclaims (complete
  compliance, streaming, MacRoman, frame flags) were replaced by measured
  statements and a Current limitations section. [x] 16b (v3.14.2): README
  output examples are produced by the binary and checked by `tests/readme.rs`
  (which builds the example files and refreshes the examples with
  `README_UPDATE=1`), including the `--help` text and a diagnostics example
  with its exit status; the capability matrix lists every decoded and walked
  box family and is checked against the dispatcher in both directions (it
  found `keys` without a name); resource limits, remaining limitations,
  toolchain notes and AGENTS.md's project structure are current. Making the
  examples real also aligned the ID3v2 frame layout (content indented below
  its frame line, CHAP/CTOC titles with `--dump`) and fixed the usage name for
  renamed or Windows binaries. Original step text follows.
  **16 — Documentation and release gates (F23/F26).** Replace overclaims with
  a tested capability matrix, document resource/error policies, select toolchain
  strategy, and gate release commits on format/lint/tests across supported OSes.
  Acceptance: published examples match CLI output; release/tag/version rules are
  validated. Correct inaccurate claims early; update final coverage after features.

**Dedicated fuzzing pass (after step 15, no version change).** All three cargo-fuzz
targets ran for 30 minutes each with four workers: 40 million ISOBMFF inputs,
29 million any-format inputs and 85 million ID3v2 inputs, without a crash,
timeout or out-of-memory. Seeds were the real-world fixtures of steps 12-14
(fragments, CENC, HEIC/AVIF, codec configurations, a timecode MOV) and a
dictionary of all 270 named box types; the grown corpus contains hundreds of
inputs with each new box family. Inputs that run longer than 10 seconds or
allocate more than 1 GiB count as failures: with these limits the step-12 build
fails at once on the 50-byte `trun` input fixed in 3.12.0, which libFuzzer's
default limits let through as merely slow. `fuzz/run.sh` and `fuzz/isobmff.dict`
keep this configuration.

## Verification strategy for each step

1. Unit fixtures: legal minimal payload, meaningful nonzero values, every shorter
   length, unsupported versions, flags, reserved bits, numeric boundaries,
   malformed encoding, count mismatches and permitted trailing data.
2. Integration: invoke actual selection/dispatch/rendering so unreachable decoders
   like dref cannot pass via isolated unit coverage. Verify stdout, stderr, status
   and offsets for mixed valid/malformed/unsupported/skipped input.
3. Corpus: progressive MP4, fragmented MP4, audio M4A, MOV dialects, iTunes and mdta
   metadata, protected tracks, ID3v2.3/2.4 with chapters/artwork. Record provenance
   and expected outcomes; do not commit private media.
4. Robustness: property/fuzz checks for no panics, forward progress, parent bounds,
   bounded nesting/count/allocation, preserved raw bytes and deterministic errors.
   Execute resource-abuse cases in isolated subprocesses with budgets.
5. Cross-check: compare structural offsets/counts/times with authoritative layouts
   and a mature independent inspector; investigate differences instead of treating
   another implementation as normative.
6. Gates: cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test
   --all-targets; debug/release builds at relevant milestones; CLI help and focused
   dissection smoke tests. Repeat on Windows/Linux/macOS through CI. Coverage
   percentages may assist tracking but cannot replace the format matrix.
7. Updated-skill checks: confirm anyhow Result imports and contextual errors,
   require! location/behavior, 167-column formatter configuration, documented
   crate-root lint exceptions, absence of Option-wrapped collections and &Vec
   getters, branch progress after removing continue guards, and shared helpers
   for repeated patterns. Test grouped CLI flags against existing behavior;
   ensure unknown raw types remain inspectable without absence sentinels.

## Updated-skill migration map

Source: [rust-coding-conventions](../.agents/skills/rust-coding-conventions/SKILL.md).
This revision changes the remediation plan; it does not install anyhow, create
lib.rs, change formatting/lint settings, or implement any parser fix.

| Updated requirement | Finding / implementation step | Completion evidence |
| --- | --- | --- |
| anyhow Result re-export and anyhow! construction | F24; 03, 15 | Cargo files agree; public fallible APIs use shared Result; diagnostic context retained |
| Single exported require! at function entry only | F24; minimal prerequisite for 01/02, completed in 03 | macro semantics tested; nested data-dependent validation remains ordinary conditionals |
| DRY for patterns appearing 2+ times; grouped parameters | F25; 03, 05, 10, 15 | shared metadata classification, tuple decoding, frame/rendering helpers; option/context structs |
| Loop dispatch without continue guards | F24; 10, 15 | malformed/zero-size/valid adjacent frames advance correctly; match error-arm exception retained |
| Plain collections and slice getters | F25; 03, 04, 15 | redundant embedded state removed or plain Vec; no Option<Vec/Map> or &Vec getters |
| Option for absence; raw unknown protocol states allowed | F25; 04, 05, 09 | absent decoded content distinguished from preserved unknown type/payload and diagnostics |
| 167-character formatting/signature width | F24; 15 | existing config already matches; preserve it and pass formatter checks after code changes |
| Documented crate-level Clippy allowances | F24; 03, 15 | library/binary roots covered; package lint table removed; strict Clippy passes |
| Path operations use Path APIs | F25; relevant new APIs | existing PathBuf handling preserved; path joins/prefixes use Path APIs if introduced |

Documentation revision checks: preserve original probe evidence and the complete
box inventory; verify finding/step references, Markdown fences, local links,
append-only update history and whitespace. Re-run code checks when implementation
changes, not merely to restate the earlier baseline.

## Reproduction evidence

Synthetic probes were run against target/debug/the-drill with
`dissect <fixture> --all --verbose --dump`. Temporary fixture/output files are
in `/tmp/the-drill-review/` and are not durable repository artifacts. The table
records enough payload information to reconstruct them; sizes are payload bytes.
For ISOBMFF probes, prepend a 20-byte ftyp containing `isom`, minor version zero,
and compatible brand `isom`, except the detection cases. Some boxes were deliberately
placed at top level to isolate the current context-free dispatch; embedding them
in their proper parents reaches the same leaf code.

| Fixture | Construction | Observed |
| --- | --- | --- |
| tkhd-short-v0 | tkhd: 76 zero bytes | panic, exit 101 |
| tkhd-short-v1 | tkhd: version 1 + 87 zero bytes | panic, exit 101 |
| overflow-size | size=1, type=free, largesize=u64::MAX | debug overflow panic; release wraps to offset 19 then errors |
| dref-count | FullBox zero + count 99 + one self-contained url child | success; no count diagnostic |
| ipro-empty | six zero bytes | child-header error |
| meta-quicktime | meta containing hdlr directly | misaligned child size error |
| stts-truncated | FullBox zero + count 123, no entries | success, displays 123 |
| stsd-zero | FullBox zero + count 3 + size 0/type avc1 | success, three duplicate avc1 entries |
| mvhd-short | 28 zero bytes | success, NaN duration |
| mvhd-bad | two zero bytes | success, no decode/error |
| unknown-brand | ftyp avif, minor zero, compatible mif1 | Unknown |
| leading-free | empty free followed by ftyp | Unknown |
| uuid | bytes 0..15 as user type, then abcd | user type dumped as payload |
| empty-meta | no payload | success despite missing ISO FullBox prefix |
| id3-ext | v4 extended header size 6/flag-byte-count 1/flags 0, then TIT2 UTF-8 hello | skips title |
| id3-utf16 | TXXX encoding 1, FF FE 41 00 00 00 FF FE 42 00 | description/value silently absent |
| id3-unsync | TIT2 flags 0x0002, payload 00 41 FF 00 E0 42 | one string incorrectly split into two |
| id3-tenbytes | empty ID3v2.4 tag, exactly 10 bytes | UnexpectedEof before detection |
| metadata-repeat | ilst/©nam with two UTF-8 data children first/second | only first value decoded |
| metadata-large | ilst/covr/data type JPEG, 1 MiB image bytes plus 8-byte prefix | no artwork type/size decode or skip explanation |

A minimal reproducible crash probe (run from the repository root after cargo build):

```python
from pathlib import Path
import struct
import subprocess


def box(kind, payload):
    return struct.pack('>I', 8 + len(payload)) + kind + payload


ftyp = box(b'ftyp', b'isom' + bytes(4) + b'isom')
fixture = Path('/tmp/the-drill-tkhd-review.mp4')
fixture.write_bytes(ftyp + box(b'tkhd', bytes(76)))
result = subprocess.run(['target/debug/the-drill', 'dissect', str(fixture)])
print('exit status:', result.returncode)
```

## Complete current named-type inventory

The following inventory is derived from every explicit description arm in
`src/isobmff/box.rs`, in source order, and checked against container recognition
and the content dispatcher. It inventories the local implementation, not every
box ever registered. Unlisted arbitrary types can still appear as opaque leaves;
all `©`-prefixed types additionally receive the global metadata-container heuristic.

Legend: **D** typed leaf decoder (may be partial); **S** summary/count decoder;
**C** structural container only; **M** metadata container, first data value only;
**X** known integration defect; **O** description/opaque payload only. All rows
have zero automated tests. Codec-entry names inside stsd are merely strings;
their presence here does not make their child boxes reachable.

| Type | Description | Current path |
| --- | --- | --- |
| `ftyp` | File Type and Compatibility | D |
| `moov` | Movie Metadata Container | C |
| `mdat` | Media Data | O |
| `free` | Free Space | O |
| `skip` | Free Space | O |
| `moof` | Movie Fragment | C |
| `mfra` | Movie Fragment Random Access | C |
| `meta` | Metadata Container | X: dialect/prefix |
| `pdin` | Progressive Download Information | O |
| `styp` | Segment Type | O |
| `sidx` | Segment Index | O |
| `mvhd` | Movie Header | D |
| `trak` | Track Container | C |
| `mvex` | Movie Extends | C |
| `udta` | User Data | C |
| `iods` | Initial Object Descriptor | O |
| `tkhd` | Track Header | D |
| `tref` | Track Reference | C |
| `edts` | Edit List Container | C |
| `mdia` | Media Container | C |
| `chap` | Chapter Track Reference | D |
| `tmcd` | Timecode Track Reference | O |
| `sync` | Sync Track Reference | O |
| `scpt` | Script Track Reference | O |
| `ssrc` | Non-Primary Source | O |
| `cdsc` | Content Description Track Reference | O |
| `elst` | Edit List | S |
| `mdhd` | Media Header | D |
| `hdlr` | Handler Reference | D |
| `minf` | Media Information | C |
| `vmhd` | Video Media Header | D |
| `smhd` | Sound Media Header | D |
| `hmhd` | Hint Media Header | O |
| `nmhd` | Null Media Header | D |
| `dinf` | Data Information | C |
| `stbl` | Sample Table | C |
| `dref` | Data Reference | X: unreachable decoder |
| `url ` | Data Entry URL | D |
| `urn ` | Data Entry URN | D |
| `stsd` | Sample Description | S |
| `stts` | Time-to-Sample | S |
| `ctts` | Composition Time-to-Sample | O |
| `stsc` | Sample-to-Chunk | S |
| `stsz` | Sample Sizes | S |
| `stz2` | Compact Sample Sizes | O |
| `stco` | Chunk Offset (32-bit) | S |
| `co64` | Chunk Offset (64-bit) | S |
| `stss` | Sync Sample Table | O |
| `stsh` | Shadow Sync Sample | O |
| `padb` | Padding Bits | O |
| `stdp` | Sample Degradation Priority | O |
| `sdtp` | Sample Dependency | O |
| `sbgp` | Sample-to-Group | O |
| `sgpd` | Sample Group Description | O |
| `subs` | Sub-Sample Information | O |
| `mehd` | Movie Extends Header | O |
| `trex` | Track Extends Defaults | O |
| `leva` | Level Assignment | O |
| `mfhd` | Movie Fragment Header | O |
| `traf` | Track Fragment | C |
| `tfhd` | Track Fragment Header | O |
| `trun` | Track Fragment Run | O |
| `tfdt` | Track Fragment Decode Time | O |
| `tfra` | Track Fragment Random Access | O |
| `mfro` | Movie Fragment Random Access Offset | O |
| `iloc` | Item Location | O |
| `ipro` | Item Protection | X: missing prefix |
| `iinf` | Item Information | O |
| `xml ` | XML Metadata | O |
| `bxml` | Binary XML Metadata | O |
| `pitm` | Primary Item | O |
| `idat` | Item Data | O |
| `iref` | Item Reference | O |
| `cprt` | Copyright | O |
| `name` | Name | D |
| `©nam` | Name (iTunes) | M |
| `©ART` | Artist (iTunes) | M |
| `©alb` | Album (iTunes) | M |
| `©day` | Year (iTunes) | M |
| `©cmt` | Comment (iTunes) | M |
| `©gen` | Genre (iTunes) | M |
| `©too` | Encoding Tool (iTunes) | M |
| `©wrt` | Composer (iTunes) | M |
| `©grp` | Grouping (iTunes) | M |
| `©lyr` | Lyrics (iTunes) | M |
| `trkn` | Track Number (iTunes) | M |
| `disk` | Disk Number (iTunes) | M |
| `tmpo` | Tempo (iTunes) | M |
| `covr` | Cover Art (iTunes) | M |
| `aART` | Album Artist (iTunes) | M |
| `----` | Custom iTunes Metadata | M |
| `ilst` | iTunes Metadata List | C |
| `mean` | iTunes Metadata Mean | D |
| `data` | iTunes Metadata Data | O |
| `keyw` | Keywords | M |
| `catg` | Category | M |
| `purl` | Podcast URL | M |
| `egid` | Episode Global Unique ID | M |
| `desc` | Description | M |
| `ldes` | Long Description | M |
| `sdes` | Short Description | M |
| `avc1` | AVC/H.264 Video | O |
| `avc2` | AVC/H.264 Video (parameter sets in-band) | O |
| `avc3` | AVC/H.264 Video (no parameter sets) | O |
| `avc4` | AVC/H.264 Video (parameter sets in-band, no SPS/PPS) | O |
| `hvc1` | HEVC/H.265 Video | O |
| `hev1` | HEVC/H.265 Video (parameter sets in-band) | O |
| `mp4v` | MPEG-4 Visual | O |
| `s263` | H.263 Video | O |
| `vp08` | VP8 Video | O |
| `vp09` | VP9 Video | O |
| `av01` | AV1 Video | O |
| `dvh1` | Dolby Vision H.265 | O |
| `dvhe` | Dolby Vision H.265 (profile 8) | O |
| `mjp2` | Motion JPEG 2000 | O |
| `mp4a` | MPEG-4 Audio (AAC) | O |
| `samr` | AMR Narrow-Band Audio | O |
| `sawb` | AMR Wide-Band Audio | O |
| `sawp` | AMR Wide-Band+ Audio | O |
| `ac-3` | AC-3 Audio (Dolby Digital) | O |
| `ec-3` | Enhanced AC-3 Audio (Dolby Digital Plus) | O |
| `dtsc` | DTS Coherent Acoustics | O |
| `dtsh` | DTS-HD High Resolution | O |
| `dtsl` | DTS-HD Master Audio | O |
| `dtse` | DTS Express | O |
| `alac` | Apple Lossless Audio | O |
| `fLaC` | FLAC Audio | O |
| `Opus` | Opus Audio | O |
| `mp3 ` | MPEG-1/2 Audio Layer III | O |
| `alaw` | A-law Audio | O |
| `ulaw` | μ-law Audio | O |
| `sowt` | PCM Signed Little-Endian | O |
| `twos` | PCM Signed Big-Endian | O |
| `raw ` | PCM Uncompressed | O |
| `lpcm` | Linear PCM | O |
| `tx3g` | 3GPP Timed Text | O |
| `text` | QuickTime Text | O |
| `wvtt` | WebVTT Subtitle | O |
| `stpp` | XML Subtitle | O |
| `c608` | CEA-608 Closed Captions | O |
| `c708` | CEA-708 Closed Captions | O |
| `mett` | Metadata Text | O |
| `metx` | Metadata XML | O |
| `urim` | URI Metadata | O |
| `sinf` | Protection Scheme Information | C |
| `frma` | Original Format | O |
| `schm` | Scheme Type | O |
| `schi` | Scheme Information | C |
| `encv` | Encrypted Video Sample Entry | O |
| `enca` | Encrypted Audio Sample Entry | O |
| `enct` | Encrypted Text Sample Entry | O |
| `rinf` | Restricted Scheme Information | C |
| `trgr` | Track Grouping | C |
| `grpl` | Group List | C |
| `wide` | QuickTime Wide Atom (deprecated) | O |
| `pnot` | Preview | O |
| `clip` | Clipping | O |
| `crgn` | Clipping Region | O |
| `matt` | Matte | O |
| `kmat` | Compressed Matte | O |
| `load` | Track Load Settings | O |
| `imap` | Track Input Map | O |
| `uuid` | User Extension (UUID) | O |
| `esds` | MPEG-4 Elementary Stream Descriptor | O |
| `avcC` | AVC Configuration | O |
| `hvcC` | HEVC Configuration | O |
| `vpcC` | VP Codec Configuration | O |
| `av1C` | AV1 Configuration | O |
| `dac3` | AC-3 Specific Box | O |
| `dec3` | Enhanced AC-3 Specific Box | O |
| `dvc1` | VC-1 Configuration | O |
| `btrt` | Bit Rate | O |
| `colr` | Color Information | O |
| `pasp` | Pixel Aspect Ratio | O |
| `clap` | Clean Aperture | O |
| `mdcv` | Mastering Display Color Volume | O |
| `clli` | Content Light Level | O |
| `fiel` | Field/Frame Information | O |
| `©cpy` | Copyright (iTunes) | M |
| `©dir` | Director (iTunes) | M |
| `©ed1` | Edit Date 1 (iTunes) | M |
| `©ed2` | Edit Date 2 (iTunes) | M |
| `©ed3` | Edit Date 3 (iTunes) | M |
| `©fmt` | Format (iTunes) | M |
| `©inf` | Information (iTunes) | M |
| `©prd` | Producer (iTunes) | M |
| `©prf` | Performers (iTunes) | M |
| `©req` | Requirements (iTunes) | M |
| `©src` | Source (iTunes) | M |
| `©swr` | Software (iTunes) | M |
| `gnre` | Genre (iTunes old) | M |
| `hdvd` | HD Video (iTunes) | M |
| `pgap` | Gapless Playback (iTunes) | M |
| `pcst` | Podcast (iTunes) | M |
| `cpil` | Compilation (iTunes) | M |
| `rtng` | Rating (iTunes) | M |
| `stik` | Media Type (iTunes) | M |
| `tven` | TV Episode (iTunes) | M |
| `tves` | TV Episode Number (iTunes) | M |
| `tvnn` | TV Network Name (iTunes) | M |
| `tvsh` | TV Show Name (iTunes) | M |
| `tvsn` | TV Season (iTunes) | M |
| `apID` | Apple Store Account (iTunes) | M |
| `akID` | Apple Store Kind (iTunes) | M |
| `atID` | Album iTunes ID (iTunes) | M |
| `cnID` | iTunes Catalog ID (iTunes) | M |
| `geID` | Genre iTunes ID (iTunes) | M |
| `plID` | Playlist iTunes ID (iTunes) | M |
| `sfID` | Store Front ID (iTunes) | M |
| `soaa` | Sort Album Artist (iTunes) | M |
| `soal` | Sort Album (iTunes) | M |
| `soar` | Sort Artist (iTunes) | M |
| `soco` | Sort Composer (iTunes) | M |
| `sonm` | Sort Name (iTunes) | M |
| `sosn` | Sort Show (iTunes) | M |
| `xid ` | Vendor ID (iTunes) | M |
| `tfxd` | Track Fragment Extended Decode Time | O |
| `tfrf` | Track Fragment Reference | O |
| `ssix` | Sub-Sample Index | O |
| `prft` | Producer Reference Time | O |
| `emsg` | Event Message | O |
