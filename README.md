# The Drill

A versatile media file analysis tool that dissects ID3v2 tags (MP3 files) and ISO Base Media File Format (ISOBMFF) containers (MP4, MOV, M4A, etc.). Built in Rust for cross-platform compatibility with a focus on detailed diagnostic output. It is a structural inspector, not a conformance validator: see [Current limitations](#current-limitations) for what is decoded and checked today.

## Features

### ID3v2 Support

- **ID3v2.3 and ID3v2.4 dissection** of the tag header, extended header and frames
- **Typed frame decoding** for text, URL, COMM/USLT, APIC, UFID, TXXX and WXXX frames; other frames are shown as raw data
- **Frame format flags**: ID3v2.4 per-frame unsynchronisation, grouping identifiers, encryption methods and data length indicators, and the ID3v2.3 decompressed size, encryption and grouping bytes, are removed before decoding; compressed or encrypted frames are kept as data and reported as unsupported
- **Unknown frames are kept**: frames defined only for the other version or not defined at all are shown and reported as unsupported, experimental `X`/`Y`/`Z` frames silently; only malformed frame IDs or sizes end a frame list
- **Tag structure checks**: extended header flags, CRC and restrictions, the ID3v2.3 declared padding size, zero-filled padding, synchsafe sizes and the ID3v2.4 footer are validated
- **Chapter frame support** (CHAP/CTOC) from ID3v2 Chapter Frame Addendum
- **Embedded frame analysis** within chapter structures
- **Diagnostic output** with hex byte inspection and frame validation
- **Large tag handling** for podcasts with chapter images; declared tag sizes are checked against the file before reading

### ISOBMFF Support

- **Hierarchical box walking** for MP4, MOV, M4A, M4V, 3GP and related containers; every box size is validated against its parent (up to 32 nesting levels)
- **Descriptions for 270 named box types**, covering ISO/IEC 14496-12 structure, iTunes metadata items, codec sample entries and configuration boxes, subtitles, protection, fragmentation and QuickTime boxes. A description names a box; it does not mean its content is decoded
- **Validated decoders**: every decoder checks its complete layout for its version (for example 100 or 112 bytes for `mvhd`), reports unknown versions as unsupported, and reports defects that still allow decoding, such as a zero timescale or track ID, an invalid language code, an unterminated or non-UTF-8 string, or a partial brand or track ID, as malformed while showing the decoded fields
- **Typed decoders for 92 box types**: ftyp, styp, mvhd, tkhd, mdhd, hdlr, vmhd, smhd, nmhd, dref, url, urn, stsd, stts, ctts, stsc, stsz, stz2, stco, co64, stss, elst, every track reference type inside `tref` (such as chap, hint, cdsc and tmcd), the fragment and index boxes mehd, trex, mfhd, tfhd, tfdt, trun, sidx, ssix, tfra, mfro, prft and emsg, the codec configurations avcC, hvcC, av1C, vpcC, esds (descriptor tree with the AAC AudioSpecificConfig), dac3, dec3, dOps, dfLa and alac, the visual properties pasp, clap, colr, btrt, mdcv and clli, the Common Encryption boxes frma, schm, tenc, pssh, senc, saiz and saio, the item boxes pitm, iinf, infe, iloc, iref, ipma, ispe, pixi, irot, imir, auxC, xml and bxml, the sample tables sdtp, stdp, padb, stsh, subs, sbgp and sgpd (roll, prol, rap, sync, tele and seig descriptions), the QuickTime and user data boxes gmin, tcmi, clef, prof, enof, chan, enda and cprt, QuickTime `udta` text atoms (UTF-8, or Mac OS Roman for Roman-script Mac language codes), iTunes `data` values, and `mean`/`name` inside freeform `----` items; plus the `ipro` and `meta` headers before their children
- **Sample entries**: the children of `stsd` are decoded by the handler of their track: every entry of a video track has the visual layout and every entry of a sound track the audio layout (ISO, or QuickTime sound description version 0, 1 or 2), whatever its format code, and their configuration boxes are walked as children. `tx3g` and `wvtt` subtitle entries and QuickTime `tmcd` timecode entries are decoded too; entries of other formats show their data reference index and stay opaque
- **Sample and edit tables**: every record is decoded and shown as totals plus the first 10 entries; `ctts` offsets are signed in version 1, `stz2` sizes are unpacked from 4, 8 or 16-bit fields, and `elst` media times are signed with -1 shown as an empty edit
- **Track consistency checks**: after the walk, each sample table set is checked for matching sample counts across `stts`, `stsz`/`stz2`, `ctts`, `sdtp`, `stdp` and `padb`, sample groups whose `sbgp` stays within the samples and refers to existing `sgpd` descriptions (in fragments also the fragment-local ones), a chunk mapping in `stsc` that matches the chunk offsets, sync samples and description indexes in range, and chunk offsets inside the file
- **Common Encryption checks**: `senc` records are decoded with the IV size from the `tenc` of their track; the sample count and subsample sizes must match the samples in `trun` or `stsz`, `saiz` must declare each record's size, and a single `saio` offset must point at the first record. Nothing is decrypted
- **Track reference checks**: the track IDs of every `tref` reference must belong to a track of the movie
- **Item checks** (HEIF, AVIF and other `meta` boxes with items): item IDs used by `pitm`, `iloc`, `iref` and `ipma` must have an `infe` entry and be unique, property indexes must exist in `ipco`, and item extents must lie inside the file or the `idat` box
- **Fragment consistency checks**: sample durations and sizes that a `trun` leaves out are resolved through its `tfhd` and the movie's `trex` defaults; tracks without `trex`, sequence numbers that do not increase, an `mfro` size that differs from its `mfra`, and sample data beyond the end of the file are reported
- **Context-aware containers**: `meta` is read in both the ISO (FullBox) and QuickTime layouts; children of `ilst` are metadata items whatever their type code, while the same codes elsewhere (such as `©nam` user data in `udta`) are leaf boxes; `dref` and `ipro` entry counts are checked against their children
- **Exact box types**: binary type codes are shown escaped (`\x00\x00\x00\x01`), and `uuid` boxes show their 16-byte user type
- **Structural format detection**: the first top-level boxes are walked, and the file is ISOBMFF when an `ftyp`, `styp`, `moov`, `moof` or `sidx` box appears after at most `free`, `skip`, `wide`, `mdat` or `uuid` boxes, whatever the brand. This covers files with a leading `free` box, any brand (such as `avif`), fragment segments and older MOV files without `ftyp`
- **Color-coded hierarchical display** (containers in cyan, special boxes in yellow)
- **On-demand payload reads**: a payload is read only when a decoder needs it (up to 64 MiB per box) or a hexdump was requested; `mdat` and other undecoded boxes are never read otherwise. Decoded payloads are not kept, and `--dump` keeps at most 4 KiB per box (128 bytes for images) with a note when it is cut
- **iTunes metadata**: every `data` value of an item is decoded with its full type code and locale, including Apple's fixed-width integer and float types; unknown types are shown as binary, and items of `mdta` metadata are resolved to their names through the `keys` box

### Advanced Features

- **Automatic format detection**: ID3v2.3/2.4 tags from their 10-byte header, ISOBMFF structurally, and MPEG audio without a tag from its frame sync; files too short for any format are reported as Unknown. `--format` overrides detection
- **Modular architecture** with pluggable dissector system
- **Colored output on terminals only**: colors are used when the stream is a terminal, and `--color always|never` overrides the detection
- **Safe text output**: control and bidirectional formatting characters in file-provided text are shown escaped (`\u{1b}`, `\n`), so metadata cannot control the terminal
- **Pipe-friendly**: a reader that closes the output early, such as `head`, ends the dissection quietly with exit status 0
- **Granular output control** with `--header`, `--data`, `--verbose`, `--dump`, and `--all` options
- **Hexdump display** for low-level binary inspection, with file offsets: ID3v2 frame and dump offsets are absolute file positions (mapped back through ID3v2.3 tag-level unsynchronisation), frame headers show their size bytes as stored, data whose unsynchronisation was undone is labelled "Decoded data", and ISOBMFF dumps start at the payload's file offset
- **Technical box filtering** to focus on metadata (hides mdat, free, sample tables by default)
- **Diagnostics on standard error** for malformed, unsupported and resource-limited structures, each with its box or frame path and offset; dissection continues past problems wherever the next structure can be located
- **Scriptable exit status**: 0 when no known structure is malformed, 2 when the dissection completed but found malformed structures, 1 when the file could not be dissected at all

### Current limitations

A November 2026 code review recorded the known gaps and the plan to close them in
[docs/CODE_REVIEW_FIX_PLAN.md](docs/CODE_REVIEW_FIX_PLAN.md). The most important ones today:

- A box with an invalid size ends the walk of its parent, because the next sibling cannot be located; the boxes before it and the parent's own siblings are still shown
- ID3v2.2 tags and MPEG audio frames are recognized but not dissected; ISOBMFF files whose first boxes are of other types are reported as Unknown unless `--format isobmff` is given
- `idat` contents (such as image grid descriptors) and the sample entries of other than visual, audio, `tx3g` and `wvtt` formats are shown as opaque data, including encrypted text entries (`enct`); `seig` sample groups that change the IV size and PIFF `uuid` encryption boxes are not interpreted; codec bitstreams and parameter sets are not parsed; the fragment check does not resolve the implicit base offset of a track fragment that follows another one in the same `moof`
- Compressed (zlib) and encrypted ID3v2 frames are not decompressed or decrypted, and the extended header CRC is shown but not verified

## Installation

### Prerequisites

- Rust 1.70+ (stable toolchain)
- Cargo package manager

### From Source

```bash
git clone https://github.com/yourusername/the-drill.git
cd the-drill
cargo build --release
```

The binary will be available at `target/release/the-drill`.

### Development Build

```bash
cargo build
```

## Usage

### Basic Analysis

```bash
# Analyze an MP3 file with full output
the-drill dissect song.mp3

# Analyze an M4A/MP4 file
the-drill dissect podcast.m4a

# Analyze a video file
the-drill dissect movie.mp4
```

### Granular Output Control

```bash
# Show only header information (ID3v2 header or ISOBMFF ftyp)
the-drill dissect --header podcast.mp3
the-drill dissect --header video.mp4

# Show only data structures (frames/boxes content)
the-drill dissect --data audiobook.mp3
the-drill dissect --data movie.m4a

# Show everything (default)
the-drill dissect --all music.mp3
the-drill dissect --all audio.m4a

# Show verbose output (includes technical boxes like mdat, free, sample tables)
the-drill dissect --verbose podcast.m4a

# Display hexdump of frame/box data
the-drill dissect --dump song.mp3
the-drill dissect --dump audio.m4a

# Combine options
the-drill dissect --data --dump podcast.m4a
the-drill dissect --all --verbose --dump video.mp4
```

### Command Reference

```text
the-drill dissect [OPTIONS] <FILE>

Arguments:
  <FILE>  Path to the media file to analyze (MP3, MP4, M4A, MOV, M4V, 3GP, etc.)

Options:
  --header          Show only header information (ID3v2 header or ISOBMFF ftyp box)
  --data            Show only data structures (ID3v2 frames or ISOBMFF boxes)
  --all             Show both header and content (default if no options specified)
  -v, --verbose     Show verbose output including large technical boxes (mdat, free, stts, stsc, stsz, stz2, stco, co64, ctts, stss)
  -d, --dump        Display hexdump of frame/box data for low-level analysis
  --format <FORMAT> Dissect as this format instead of detecting it [possible values: id3v2.3, id3v2.4, isobmff]
  --color <COLOR>   When to color the output [default: auto] [possible values: auto, always, never]
  -h, --help        Print help
  -V, --version     Print version
```

### Diagnostics and Exit Status

The dissection is written to standard output. Problems are listed afterwards on standard error, one
line each, with the path and offset of the affected box or frame:

```text
✗ malformed 'moov/mvhd' at offset 0x00000024: 2-byte payload: Need 3 bytes at offset 1, only 1 remain
! unsupported 'TYER' at offset 0x00000000: 'TYER' is not a valid ID3v2.4 frame ID (may be from ID3v2.3 or other version)
! limit exceeded 'CHAP/CHAP/CHAP/CHAP/CHAP' at offset 0x00000000: Embedded frame depth limit of 4 reached; deeper sub-frames are not decoded
```

- **malformed** (`✗`) - a known structure violates its specification; it is shown without (or with partial) decoded content
- **unsupported** (`!`) - a structure is kept as raw data because it is not defined for this context, or uses a version the decoder does not support
- **limit exceeded** (`!`) - a resource limit was reached; later content of the same kind is not dissected

| Exit status | Meaning |
| --- | --- |
| 0 | Dissection completed; no malformed structures (unsupported content and limits only warn) |
| 1 | The file could not be dissected: it cannot be opened or read, or it does not hold the format given with `--format` |
| 2 | Dissection completed, but at least one known structure is malformed |

Diagnostics are reported regardless of the output selection: a malformed box hidden by `--header` or
without `--verbose` still produces its diagnostic and exit status 2.

## Sample Output

### ID3v2 Analysis

```text
Analyzing file: samples/podcast.mp3
Detected format: ID3v2.4 (ID3v2.4 Dissector)

ID3v2 Header Found:
  Version: 2.4.0
  Flags: 0x00
  Tag Size: 15458392 bytes
  INFO: Large tag size (> 10MB), possibly podcast with embedded chapter content

ID3v2.4 Frames:
    Frame offset 0x0000000A, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x2D] = 45, Flags: 0x0000
    TIT2 (Title/songname/content description) - Size: 45 bytes
        Encoding: UTF-8
        Value: "Episode 123: The Future of Technology"

    Frame offset 0x00000047, ID: [0x43, 0x48, 0x41, 0x50] = "CHAP", Size: [0x00, 0x05, 0x6C, 0xE3] = 355555, Flags: 0x0000
    CHAP (Chapter frame) - Size: 355555 bytes
        Element ID: "chapter_001"
        Time: 00:00:00.000 - 00:15:30.500 (duration: 00:15:30.500)
        Sub-frames: 3 embedded frame(s)

            Frame: TIT2 (Title/songname/content description) - Size: 28 bytes
                Encoding: UTF-8
                Value: "Introduction"

            Frame: APIC (Attached picture) - Size: 342856 bytes
                Encoding: UTF-8
                MIME type: "image/jpeg"
                Picture type: Cover (front)
                Description: "Chapter 1 Cover"
                Data size: 342825 bytes
```

### ISOBMFF Analysis

```text
Analyzing file: samples/podcast.m4a
Detected format: ISO Base Media File Format (ISOBMFF Dissector)

File Type Box (ftyp) Details:
  Major Brand: M4A
  Minor Version: 0
  Compatible Brands: M4A , mp42, isom

ISOBMFF Box Structure:
    Box: ftyp (File Type Box) - Size: 32 bytes, Offset: 0x00000000
    Box: free (Free Space) - Size: 8 bytes, Offset: 0x00000020
    Box: mdat (Media Data) - Size: 88475392 bytes, Offset: 0x00000028
        [Large mdat box - skipping data read for performance]
    Box: moov (Movie Container) - Size: 12458 bytes, Offset: 0x05459A48
        Box: mvhd (Movie Header) - Size: 108 bytes, Offset: 0x05459A50
        Box: trak (Track Container) - Size: 5234 bytes, Offset: 0x05459ABC
            Box: tkhd (Track Header) - Size: 92 bytes, Offset: 0x05459AC4
            Box: mdia (Media Container) - Size: 5134 bytes, Offset: 0x05459B20
                Box: mdhd (Media Header) - Size: 32 bytes, Offset: 0x05459B28
                Box: hdlr (Handler Reference) - Size: 45 bytes, Offset: 0x05459B48
                Box: minf (Media Information Container) - Size: 5049 bytes, Offset: 0x05459B75
                    Box: smhd (Sound Media Header) - Size: 16 bytes, Offset: 0x05459B7D
                    Box: dinf (Data Information Container) - Size: 36 bytes, Offset: 0x05459B8D
                        Box: dref (Data Reference) - Size: 28 bytes, Offset: 0x05459B95
                    Box: stbl (Sample Table Container) - Size: 4989 bytes, Offset: 0x05459BB1
                        Box: stsd (Sample Description) - Size: 103 bytes, Offset: 0x05459BB9
                        Box: stts (Time-to-Sample) - Size: 24 bytes, Offset: 0x05459C20
                        Box: stsc (Sample-to-Chunk) - Size: 28 bytes, Offset: 0x05459C38
        Box: udta (User Data Container) - Size: 2958 bytes, Offset: 0x0545A54C
            Box: meta (Metadata Container) - Size: 2950 bytes, Offset: 0x0545A554
                Box: hdlr (Handler Reference) - Size: 33 bytes, Offset: 0x0545A55C
                Box: ilst (Item List Container) - Size: 2909 bytes, Offset: 0x0545A57D
                    Box: ©nam (Name/Title) - Size: 45 bytes, Offset: 0x0545A585
                    Box: ©ART (Artist) - Size: 32 bytes, Offset: 0x0545A5B2
                    Box: ©alb (Album) - Size: 28 bytes, Offset: 0x0545A5D2
                    Box: ©gen (Genre) - Size: 22 bytes, Offset: 0x0545A5EE
                    Box: covr (Cover Art) - Size: 2734 bytes, Offset: 0x0545A604
```

### Header-Only Output

```bash
# ID3v2 file
the-drill dissect --header podcast.mp3
```

```text
Analyzing file: podcast.mp3
Detected format: ID3v2.4 (ID3v2.4 Dissector)

ID3v2 Header Found:
  Version: 2.4.0
  Flags: 0x00
  Tag Size: 15458392 bytes
  INFO: Large tag size (> 10MB), possibly podcast with embedded chapter content
```

```bash
# ISOBMFF file
the-drill dissect --header podcast.m4a
```

```text
Analyzing file: podcast.m4a
Detected format: ISO Base Media File Format (ISOBMFF Dissector)

File Type Box (ftyp) Details:
  Major Brand: M4A
  Minor Version: 0
  Compatible Brands: M4A , mp42, isom
```

### Hexdump Output

```bash
# Display hexdump of frame/box data
the-drill dissect --dump --data song.mp3
```

```text
Analyzing file: song.mp3
Detected format: ID3v2.3 (ID3v2.3 Dissector)

ID3v2.3 Frames:
    Frame offset 0x0000000A, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x1A] = 26, Flags: 0x0000
    TIT2 (Title/songname/content description) - Size: 26 bytes
        Encoding: UTF-8
        Value: "Amazing Song Title"

Hexdump:
00000000  01 41 6D 61 7A 69 6E 67  20 53 6F 6E 67 20 54 69  .Amazing Song Ti
00000010  74 6C 65 00                                       tle.
```

## Supported Formats

### ID3v2 Tags

- **ID3v2.3** - Frame dissection with big-endian frame sizes, extended header with CRC and padding size, frame format additions and tag-level unsynchronisation
- **ID3v2.4** - Frame dissection with synchsafe frame sizes, extended header flags, frame format flags with per-frame unsynchronisation, and footer
- **Chapter Frames** - CHAP and CTOC from ID3v2 Chapter Frame Addendum, with embedded sub-frames
- **Standard frame IDs** are recognized; typed decoders exist for text, URL, COMM, USLT, APIC, UFID, TXXX, WXXX, CHAP and CTOC

### ISOBMFF Containers

- **MP4** - MPEG-4 Part 14 container files
- **M4A** - MPEG-4 Audio files (AAC, ALAC, etc.)
- **M4V** - MPEG-4 Video files
- **MOV** - QuickTime Movie files
- **3GP** - 3GPP multimedia files
- **Other ISOBMFF variants** - Files whose first box is `ftyp` with a recognized major brand

### Box Types Recognized

Recognized boxes are named and walked; see [Current limitations](#current-limitations) for how much of their content is decoded.

- **Container boxes** - moov, trak, mdia, minf, stbl, meta, ilst, and 10+ more
- **Standard boxes** - 80+ boxes from ISO/IEC 14496-12 specification
- **iTunes metadata** - 50+ iTunes-specific boxes (©nam, ©ART, ©alb, etc.)
- **Codec boxes** - H.264, HEVC, VP8/9, AV1, AAC, Opus, FLAC, ALAC, DTS, Dolby
- **Subtitle boxes** - 3GPP timed text, WebVTT, CEA-608/708
- **Protection boxes** - DRM and encryption boxes (sinf, encv, enca)
- **Streaming boxes** - DASH and adaptive streaming boxes

## Technical Details

### Architecture

- **Modular Design** - Pluggable dissector system with trait-based architecture
- **Format Detection** - Automatic dissector selection from tag headers and box structure, with a `--format` override
- **Bounded Memory** - Payloads are read only when decoded or dumped, and a per-file budget limits nesting depth, box count, decoded payload size and retained dump bytes
- **Robustness Tested** - Property-based tests and fuzzing check that malformed input never panics
- **Hierarchical Module Structure** - Separate `id3v2/` and `isobmff/` module trees with frame/box type modules
- **"One Struct Per File"** - Clean separation of concerns following Rust best practices

### Frame Types Supported

- **Text Frames** (T***) - All standard text information frames
- **URL Frames** (W***) - Web link frames with descriptions
- **Comment Frames** (COMM, USLT) - Comments and unsynchronized lyrics
- **Picture Frames** (APIC) - Embedded artwork with type descriptions
- **Chapter Frames** (CHAP, CTOC) - Podcast/audiobook chapter structures
- **User-Defined Frames** (TXXX, WXXX) - Custom text and URL frames
- **Unique ID Frames** (UFID) - File identification frames

### Specifications

Implemented against these specifications. Conformance is partial; see [Current limitations](#current-limitations).

- **ID3v2.3** - Tag header, extended header, frame headers and tag-level unsynchronisation
- **ID3v2.4** - Synchsafe sizes, extended header, frame headers and tag-level unsynchronisation
- **ID3v2 Chapter Addendum** - CHAP and CTOC frames with embedded sub-frames
- **ISO/IEC 14496-12** - Box structure and the decoded box types listed above
- **iTunes Metadata** - `ilst` items with typed `data` values (first value only); the `©` prefix byte is displayed as `©`

## Development

### Building

```bash
# Debug build
cargo build

# Release build with optimizations
cargo build --release

# Run unit, integration and property-based robustness tests
cargo test

# Run the robustness properties with more cases
PROPTEST_CASES=10000 cargo test --test robustness

# Format code
cargo fmt

# Lint with clippy
cargo clippy --all-targets -- -D warnings
```

### Toolchain

The project builds with the nightly toolchain pinned in `rust-toolchain.toml`, because `.rustfmt.toml`
uses unstable rustfmt options; rustup installs it automatically. CI runs formatting, strict Clippy and
all tests on Linux, Windows and macOS for every push to `main`, `develop` and `feature/**` branches;
release tags additionally must match the `Cargo.toml` version.

### Fuzzing

The `fuzz/` crate holds libFuzzer targets for both dissectors. It needs a nightly toolchain and
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (`cargo install cargo-fuzz`):

```bash
cargo fuzz list
fuzz/run.sh dissect_isobmff 1800 path/to/media/samples
fuzz/run.sh dissect_any 1800
fuzz/run.sh dissect_id3v2 1800
```

`fuzz/run.sh` runs a target with four worker processes for the given number of seconds (default 300). It treats an
input that runs longer than 10 seconds or allocates more than 1 GiB as a failure, not only panics, and gives the
ISOBMFF targets a dictionary of all named box types (`fuzz/isobmff.dict`). An optional directory of real media files
is used as extra seed input. Crashing inputs are written to `fuzz/artifacts/`; add each one as a regression test before
fixing it.

## Dependencies

- **anyhow 1.0** - Error handling with context chains
- **clap 4.5** - Command-line argument parsing with derive features
- **owo-colors 4.1** - Colored terminal output, with terminal detection (`supports-colors` feature)
- **proptest 1** (development only) - Property-based robustness tests

### Development Guidelines

- Follow Rust best practices and idioms
- Maintain cross-platform compatibility
- Use "dissect" terminology instead of "parse"
- Add comprehensive diagnostic output
- Update documentation for new features

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Acknowledgments

- ID3v2 specification maintainers for comprehensive documentation
- ISO/IEC for the ISO Base Media File Format specification
- Apple for iTunes metadata format documentation
- Rust community for excellent tooling and libraries
- Podcast creators whose files helped test large tag handling

---

**Note**: This tool is designed for analysis and debugging purposes. It provides detailed diagnostic information about media file structures and metadata without modifying the original files.
