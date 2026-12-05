# drill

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
- **Descriptions for 271 named box types**, covering ISO/IEC 14496-12 structure, iTunes metadata items, codec sample entries and configuration boxes, subtitles, protection, fragmentation and QuickTime boxes. A description names a box; it does not mean its content is decoded
- **Validated decoders**: every decoder checks its complete layout for its version (for example 100 or 112 bytes for `mvhd`), reports unknown versions as unsupported, and reports defects that still allow decoding, such as a zero timescale or track ID, an invalid language code, an unterminated or non-UTF-8 string, or a partial brand or track ID, as malformed while showing the decoded fields
- **Typed decoders for 87 box types**, plus sample entries, every track reference type, QuickTime user data text, iTunes `data` values and freeform names in their contexts; the [capability matrix](#capability-matrix) lists them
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

A November 2026 code review and the fixes that followed are recorded in
[docs/CODE_REVIEW_FIX_PLAN.md](docs/CODE_REVIEW_FIX_PLAN.md). These gaps remain:

- A box with an invalid size ends the walk of its parent, because the next sibling cannot be located; the boxes before it and the parent's own siblings are still shown
- ID3v2.2 tags are reported as Unknown; MPEG audio frames are recognized but not dissected; ISOBMFF files whose first boxes are of other types are reported as Unknown unless `--format isobmff` is given
- `idat` contents (such as image grid descriptors) are shown as opaque data, and sample entries of formats other than visual, audio, `tx3g`, `wvtt` and `tmcd` show only their data reference index, including encrypted text entries (`enct`); the IV size of `seig` sample groups is not applied when decoding `senc` records, and PIFF `uuid` encryption boxes are not interpreted; codec bitstreams and parameter sets are not parsed; the fragment check does not resolve the implicit base offset of a track fragment that follows another one in the same `moof`
- Compressed (zlib) and encrypted ID3v2 frames are not decompressed or decrypted, and the extended header CRC is shown but not verified

## Installation

### Prerequisites

- [rustup](https://rustup.rs) with Cargo. Inside the repository, rustup selects the nightly toolchain pinned in
  `rust-toolchain.toml`, which development needs for formatting; the program itself also builds with stable Rust
  (checked with 1.99)

### From Source

```bash
git clone https://github.com/heikopanjas/drill.git
cd drill
cargo build --release
```

The binary will be available at `target/release/drill` (`drill.exe` on Windows).

### Development Build

```bash
cargo build
```

## Usage

### Basic Analysis

```bash
# Analyze an MP3 file with full output
drill dissect song.mp3

# Analyze an M4A/MP4 file
drill dissect podcast.m4a

# Analyze a video file
drill dissect movie.mp4
```

### Granular Output Control

```bash
# Show only header information (ID3v2 header or ISOBMFF ftyp)
drill dissect --header podcast.mp3
drill dissect --header video.mp4

# Show only data structures (frames/boxes content)
drill dissect --data audiobook.mp3
drill dissect --data movie.m4a

# Show everything (default)
drill dissect --all music.mp3
drill dissect --all audio.m4a

# Show verbose output (includes technical boxes like mdat, free, sample tables)
drill dissect --verbose podcast.m4a

# Display hexdump of frame/box data
drill dissect --dump song.mp3
drill dissect --dump audio.m4a

# Combine options
drill dissect --data --dump podcast.m4a
drill dissect --all --verbose --dump video.mp4
```

### Command Reference

<!-- example -->
```text
$ drill dissect --help
Dissect and analyze media files

Usage: drill dissect [OPTIONS] <FILE>

Arguments:
  <FILE>
          Path to the media file to analyze

Options:
      --header
          Show only file header information

      --data
          Show only data structures (ID3v2 frames, ISOBMFF boxes)

      --all
          Show both header and data (default if no options specified)

  -v, --verbose
          Show verbose output including media data, free space and per-sample tables (sample tables, track runs, sample groups and encryption records)

  -d, --dump
          Show hexdump of frame/box data

      --format <FORMAT>
          Dissect as this format instead of detecting it

          Possible values:
          - id3v2.3: ID3v2.3 tag
          - id3v2.4: ID3v2.4 tag
          - isobmff: ISO Base Media File Format (MP4, MOV, M4A, ...)

      --color <COLOR>
          When to color the output

          Possible values:
          - auto:   Color streams that are terminals
          - always: Always color
          - never:  Never color

          [default: auto]

  -h, --help
          Print help (see a summary with '-h')
```

### Shell Completions

`drill completions <SHELL>` prints a completion script for commands, options and option values to standard output:

<!-- example -->
```text
$ drill completions --help
Print a shell completion script for drill

Usage: drill completions <SHELL>

Arguments:
  <SHELL>  Shell to complete drill commands in [possible values: bash, elvish, fish, powershell, zsh]

Options:
  -h, --help  Print help
```

Load it in the shell's startup file, or save it where the shell looks for completions:

```bash
# Bash (~/.bashrc)
source <(drill completions bash)

# Zsh: save into a directory on $fpath, then restart the shell
drill completions zsh > ~/.zfunc/_drill

# Fish
drill completions fish > ~/.config/fish/completions/drill.fish

# Elvish (~/.config/elvish/rc.elv)
eval (drill completions elvish | slurp)

# PowerShell ($PROFILE)
drill completions powershell | Out-String | Invoke-Expression
```

### Diagnostics and Exit Status

The dissection is written to standard output. Problems are listed afterwards on standard error, one
line each, with the path and offset of the affected box or frame. For a file with a truncated movie header and a
sample table whose durations cover one sample more than it holds:

<!-- example -->
```text
$ drill dissect broken.mp4 > /dev/null; echo "exit status $?"
✗ malformed 'moov/mvhd' at offset 0x00000020: 20-byte payload: Need 4 bytes at offset 20, only 0 remain
✗ malformed 'moov/trak/mdia/minf/stbl' at offset 0x00000054: stts covers 4 samples, but the sample size table declares 3
exit status 2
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

### Resource Limits

Every dissection runs within fixed limits, so a malformed or hostile file cannot make it run unbounded or exhaust
memory. Reaching a limit is reported once as `limit exceeded`, and the content beyond it is not dissected:

| Limit | Value |
| --- | --- |
| ISOBMFF box nesting depth | 32 levels |
| ID3v2 frames embedded in CHAP/CTOC frames | 4 levels |
| Boxes and frames per file | 1,000,000 |
| Payload bytes kept for hexdumps per file | 256 MiB |
| Largest payload a decoder reads | 64 MiB |
| Hexdump bytes per box or frame | 4 KiB (128 bytes for images and attached pictures) |

Declared sizes and counts are checked against the bytes actually present before anything is allocated, and records
without fields (such as a track run without per-sample values) are counted rather than stored.

## Sample Output

The examples below are produced by the current binary: `tests/readme.rs` builds the example files, runs each command
and fails when the output differs (run it with `README_UPDATE=1` to refresh the examples after an output change).

### ID3v2 Analysis

<!-- example -->
```text
$ drill dissect podcast.mp3
Analyzing file: podcast.mp3
Detected format: ID3v2.4 (ID3v2.4 Dissector)
  Raw header bytes: [0x49, 0x44, 0x33, 0x04, 0x00, 0x00, 0x00, 0x00, 0x02, 0x45]
  Size bytes: [0x00, 0x00, 0x02, 0x45]

ID3v2 Header Found:
  Version: 2.4.0
  Flags: 0x00
  Tag Size: 325 bytes

Dissecting ID3v2.4 tag (size: 325 bytes, flags: 0x00)...
Successfully read 325 bytes of tag data

ID3v2.4 Frames:
    Frame offset 0x0000000A, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x1D] = 29, Flags: 0x0000
    Frame: TIT2 (Title/songname/content description) - Size: 29 bytes
        Encoding: UTF-8
        Value: "Episode 42: Inside the Drill"

    Frame offset 0x00000031, ID: [0x54, 0x50, 0x45, 0x31] = "TPE1", Size: [0x00, 0x00, 0x00, 0x12] = 18, Flags: 0x0000
    Frame: TPE1 (Lead performer(s)/Soloist(s)) - Size: 18 bytes
        Encoding: UTF-8
        Value: "The Drill Podcast"

    Frame offset 0x0000004D, ID: [0x43, 0x4F, 0x4D, 0x4D] = "COMM", Size: [0x00, 0x00, 0x00, 0x1E] = 30, Flags: 0x0000
    Frame: COMM (Comments) - Size: 30 bytes
        Encoding: UTF-8
        Language: "eng"
        Text: "Show notes at example.com"

    Frame offset 0x00000075, ID: [0x41, 0x50, 0x49, 0x43] = "APIC", Size: [0x00, 0x00, 0x00, 0x1E] = 30, Flags: 0x0000
    Frame: APIC (Attached picture) - Size: 30 bytes
        Encoding: ISO-8859-1
        MIME type: image/jpeg
        Picture type: 3 (Cover (front))
        Description: "Cover"
        Data size: 11 bytes

    Frame offset 0x0000009D, ID: [0x43, 0x48, 0x41, 0x50] = "CHAP", Size: [0x00, 0x00, 0x00, 0x2B] = 43, Flags: 0x0000
    Frame: CHAP (Chapter frame) - Size: 43 bytes
        Element ID: "ch1"
        Time: 00:00:00.000 - 00:15:30.500 (duration: 00:15:30.500)
        Sub-frames: 1 embedded frame(s)

                Frame offset 0x000000BB, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x0D] = 13, Flags: 0x0000
                Frame: TIT2 (Title/songname/content description) - Size: 13 bytes
                    Encoding: UTF-8
                    Value: "Introduction"

    Frame offset 0x000000D2, ID: [0x43, 0x48, 0x41, 0x50] = "CHAP", Size: [0x00, 0x00, 0x00, 0x28] = 40, Flags: 0x0000
    Frame: CHAP (Chapter frame) - Size: 40 bytes
        Element ID: "ch2"
        Time: 00:15:30.500 - 00:30:00.000 (duration: 00:14:29.500)
        Sub-frames: 1 embedded frame(s)

                Frame offset 0x000000F0, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x0A] = 10, Flags: 0x0000
                Frame: TIT2 (Title/songname/content description) - Size: 10 bytes
                    Encoding: UTF-8
                    Value: "Interview"

    Frame offset 0x00000104, ID: [0x43, 0x54, 0x4F, 0x43] = "CTOC", Size: [0x00, 0x00, 0x00, 0x21] = 33, Flags: 0x0000
    Frame: CTOC (Table of contents frame) - Size: 33 bytes
        Element ID: "toc"
        Flags: Top-level: true, Ordered: true
        Child elements (2): [1] "ch1", [2] "ch2"
        Sub-frames: 1 embedded frame(s)

                Frame offset 0x0000011C, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x09] = 9, Flags: 0x0000
                Frame: TIT2 (Title/songname/content description) - Size: 9 bytes
                    Encoding: UTF-8
                    Value: "Chapters"

  Reached padding or end of frames at position 0x0000012F
```

### ISOBMFF Analysis

Technical boxes such as `mdat` and the sample tables are hidden unless `--verbose` is given.

<!-- example -->
```text
$ drill dissect clip.m4a
Analyzing file: clip.m4a
Detected format: ISOBMFF (ISO Base Media File Format Dissector)

ISO Base Media File Format Header:
Box at offset 0x00000000: 'ftyp' (File Type and Compatibility) - Size: 28 bytes
    Major Brand: 'M4A '
    Minor Version: 0
    Compatible Brands: 'M4A ', 'mp42', 'isom'


Box Structure:

Box at offset 0x00000000: 'ftyp' (File Type and Compatibility) - Size: 28 bytes
    Major Brand: 'M4A '
    Minor Version: 0
    Compatible Brands: 'M4A ', 'mp42', 'isom'
Box at offset 0x0000001C: 'moov' (Movie Metadata Container) - Size: 738 bytes
    Box at offset 0x00000024: 'mvhd' (Movie Header) - Size: 108 bytes
        Version: 0
        Creation Time: 3845318400 (Mac epoch)
        Modification Time: 3845318400 (Mac epoch)
        Timescale: 1000 units/second
        Duration: 70 units (0.07 seconds)
        Preferred Rate: 1.00
        Preferred Volume: 1.00
        Matrix: identity
        Next Track ID: 2
    Box at offset 0x00000090: 'trak' (Track Container) - Size: 448 bytes
        Box at offset 0x00000098: 'tkhd' (Track Header) - Size: 92 bytes
            Version: 0
            Flags: 0x000003 (Track enabled: true, In movie: true, In preview: false)
            Creation Time: 3845318400 (Mac epoch)
            Modification Time: 3845318400 (Mac epoch)
            Track ID: 1
            Duration: 70 units
            Layer: 0
            Alternate Group: 0
            Volume: 1.00
            Matrix: identity
            Width: 0.00 pixels
            Height: 0.00 pixels
        Box at offset 0x000000F4: 'mdia' (Media Container) - Size: 348 bytes
            Box at offset 0x000000FC: 'mdhd' (Media Header) - Size: 32 bytes
                Version: 0
                Creation Time: 3845318400 (Mac epoch)
                Modification Time: 3845318400 (Mac epoch)
                Timescale: 44100 units/second
                Duration: 3072 units (0.07 seconds)
                Language: eng
            Box at offset 0x0000011C: 'hdlr' (Handler Reference) - Size: 45 bytes
                Version: 0
                Handler Type: 'soun' (Audio Track)
                Name: "SoundHandler"
            Box at offset 0x00000149: 'minf' (Media Information) - Size: 263 bytes
                Box at offset 0x00000151: 'smhd' (Sound Media Header) - Size: 16 bytes
                    Version: 0
                    Balance: 0.00 (0=center, -1=full left, 1=full right)
                Box at offset 0x00000161: 'dinf' (Data Information) - Size: 36 bytes
                    Box at offset 0x00000169: 'dref' (Data Reference) - Size: 28 bytes
                        Version: 0
                        Entry Count: 1
                        Box at offset 0x00000179: 'url ' (Data Entry URL) - Size: 12 bytes
                            Version: 0
                            Flags: 0x000001
                            Location: (data in same file)
                Box at offset 0x00000185: 'stbl' (Sample Table) - Size: 203 bytes
                    Box at offset 0x0000018D: 'stsd' (Sample Description) - Size: 91 bytes
                        Version: 0
                        Entry Count: 1
                        Box at offset 0x0000019D: 'mp4a' (MPEG-4 Audio (codec in esds)) - Size: 75 bytes
                            Data Reference Index: 1
                            Version: 0
                            Channels: 2
                            Sample Size: 16 bits
                            Sample Rate: 44100 Hz
                            Box at offset 0x000001C1: 'esds' (MPEG-4 Elementary Stream Descriptor) - Size: 39 bytes
                                Version: 0
                                ES Descriptor: ES ID 1, priority 0
                                  Decoder Config: object type 0x40 (MPEG-4 Audio), stream type 5
                                    Buffer Size: 0 bytes, Max Bit Rate: 128000 bits/s, Average Bit Rate: 128000 bits/s
                                    Decoder Specific Info: 2 bytes
                                      Audio Object Type: 2 (AAC LC)
                                      Sampling Frequency: 44100 Hz
                                      Channel Configuration: 2
                                  SL Config: predefined 2
    Box at offset 0x00000250: 'udta' (User Data) - Size: 174 bytes
        Box at offset 0x00000258: 'meta' (Metadata Container) - Size: 166 bytes
            Layout: ISO FullBox (version 0, flags 0x000000)
            Box at offset 0x00000264: 'hdlr' (Handler Reference) - Size: 33 bytes
                Version: 0
                Handler Type: 'mdir' (Metadata Directory)
            Box at offset 0x00000285: 'ilst' (iTunes Metadata List) - Size: 121 bytes
                Box at offset 0x0000028D: '©nam' (Name (iTunes)) - Size: 40 bytes
                    Box at offset 0x00000295: 'data' (iTunes Metadata Data) - Size: 32 bytes
                        Data Type: UTF-8
                        Value: "Inside the Drill"
                Box at offset 0x000002B5: '©ART' (Artist (iTunes)) - Size: 41 bytes
                    Box at offset 0x000002BD: 'data' (iTunes Metadata Data) - Size: 33 bytes
                        Data Type: UTF-8
                        Value: "The Drill Podcast"
                Box at offset 0x000002DE: 'trkn' (Track Number (iTunes)) - Size: 32 bytes
                    Box at offset 0x000002E6: 'data' (iTunes Metadata Data) - Size: 24 bytes
                        Data Type: Implicit
                        Value: Track 42
```

### Header-Only Output

<!-- example -->
```text
$ drill dissect --header podcast.mp3
Analyzing file: podcast.mp3
Detected format: ID3v2.4 (ID3v2.4 Dissector)
  Raw header bytes: [0x49, 0x44, 0x33, 0x04, 0x00, 0x00, 0x00, 0x00, 0x02, 0x45]
  Size bytes: [0x00, 0x00, 0x02, 0x45]

ID3v2 Header Found:
  Version: 2.4.0
  Flags: 0x00
  Tag Size: 325 bytes
```

<!-- example -->
```text
$ drill dissect --header clip.m4a
Analyzing file: clip.m4a
Detected format: ISOBMFF (ISO Base Media File Format Dissector)

ISO Base Media File Format Header:
Box at offset 0x00000000: 'ftyp' (File Type and Compatibility) - Size: 28 bytes
    Major Brand: 'M4A '
    Minor Version: 0
    Compatible Brands: 'M4A ', 'mp42', 'isom'
```

### Hexdump Output

<!-- example -->
```text
$ drill dissect --data --dump song.mp3
Analyzing file: song.mp3
Detected format: ID3v2.3 (ID3v2.3 Dissector)

Dissecting ID3v2.3 tag (size: 29 bytes, flags: 0x00)...
Successfully read 29 bytes of tag data

ID3v2.3 Frames:
    Frame offset 0x0000000A, ID: [0x54, 0x49, 0x54, 0x32] = "TIT2", Size: [0x00, 0x00, 0x00, 0x13] = 19, Flags: 0x0000
    Frame: TIT2 (Title/songname/content description) - Size: 19 bytes
        Encoding: ISO-8859-1
        Value: "Amazing Song Title"

        Raw data:
        00000014  00 41 6D 61 7A 69 6E 67  20 53 6F 6E 67 20 54 69  |.Amazing Song Ti|
        00000024  74 6C 65                                          |tle             |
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
- **Other ISOBMFF variants** - HEIF/HEIC and AVIF images, CMAF and DASH segments, and other files whose first boxes are ISOBMFF, whatever their brand

### Capability Matrix

How far each ISOBMFF box is understood. **Decoded** boxes have typed decoders that validate their layout and report
defects; **Children walked** containers are checked for valid child sizes, and their children are dissected; all other
of the 271 named box types are shown with their name and size, and their payload as raw data with `--dump`. A unit test
checks this table against the decoders.

<!-- capability-matrix:start -->
| Family | Boxes | Support |
| --- | --- | --- |
| File and segment type | `ftyp` `styp` | Decoded |
| Movie and track headers | `mvhd` `tkhd` `mdhd` `hdlr` `vmhd` `smhd` `nmhd` `elst` | Decoded |
| Data references | `dref` `url ` `urn ` | Decoded |
| Sample tables | `stsd` `stts` `ctts` `stsc` `stsz` `stz2` `stco` `co64` `stss` | Decoded |
| Advanced sample tables and groups | `sdtp` `stdp` `padb` `stsh` `subs` `sbgp` `sgpd` | Decoded |
| Sample entries (by track handler, or by format code without one) | `avc1` `avc2` `avc3` `avc4` `hvc1` `hev1` `dvh1` `dvhe` `dva1` `dvav` `av01` `vp08` `vp09` `mp4v` `s263` `encv` `mjp2` `jpeg` `apch` `apcn` `apcs` `apco` `ap4h` `ap4x` `mp4a` `enca` `ac-3` `ec-3` `ac-4` `Opus` `fLaC` `alac` `samr` `sawb` `mha1` `mhm1` `lpcm` `sowt` `twos` `ipcm` `fpcm` `dtsc` `dtsh` `dtsl` `dtse` `.mp3` `mp3 ` `tx3g` `wvtt` `tmcd` | Decoded inside `stsd` |
| Codec configuration | `avcC` `hvcC` `av1C` `vpcC` `esds` `dac3` `dec3` `dOps` `dfLa` | Decoded |
| ALAC configuration | `alac` | Decoded inside audio sample entries |
| Visual properties | `pasp` `clap` `colr` `btrt` `mdcv` `clli` | Decoded |
| Fragments | `mehd` `trex` `mfhd` `tfhd` `tfdt` `trun` | Decoded |
| Indexes and events | `sidx` `ssix` `tfra` `mfro` `prft` `emsg` | Decoded |
| Common Encryption | `frma` `schm` `tenc` `pssh` `senc` `saiz` `saio` | Decoded |
| Items (HEIF, AVIF) | `pitm` `iinf` `infe` `iloc` `iref` `ipma` `ispe` `pixi` `irot` `imir` `auxC` `xml ` `bxml` | Decoded |
| Item protection | `ipro` | Decoded |
| Metadata containers and keys | `meta` `keys` | Decoded |
| iTunes metadata values | `data` | Decoded inside `ilst` items |
| iTunes freeform names | `mean` `name` | Decoded inside `----` items |
| Track references (any type) | `chap` `hint` `cdsc` `tmcd` `sync` `scpt` `ssrc` `subt` `thmb` `auxl` `vdep` `forc` `folw` | Decoded inside `tref` |
| QuickTime user data text | `©nam` `©ART` `©alb` `©day` `©cmt` `©des` `©too` | Decoded inside `udta` |
| QuickTime media and user data | `cprt` `gmin` `tcmi` `clef` `prof` `enof` `chan` `enda` | Decoded |
| QuickTime timecode media information | `tmcd` | Children walked inside `gmhd` |
| Containers | `moov` `trak` `edts` `mdia` `minf` `dinf` `stbl` `mvex` `moof` `traf` `mfra` `sinf` `rinf` `udta` `tref` `ilst` `trgr` `grpl` `schi` `wave` `iprp` `ipco` `gmhd` `tapt` | Children walked |
<!-- capability-matrix:end -->

Every child of `ilst` is an iTunes metadata item whose `data` values are decoded, whatever its type code. Media data
(`mdat`), free space and boxes not listed above, such as `idat` contents, `uuid` extensions and QuickTime text media
headers, are shown without decoding.

## Technical Details

### Architecture

- **Modular Design** - Pluggable dissector system with trait-based architecture
- **Format Detection** - Automatic dissector selection from tag headers and box structure, with a `--format` override
- **Bounded Memory** - Payloads are read only when decoded or dumped, and a per-file budget limits nesting depth, box count, decoded payload size and retained dump bytes
- **Robustness Tested** - Property-based tests and fuzzing check that malformed input never panics
- **Hierarchical Module Structure** - Separate `id3v2/` and `isobmff/` module trees with frame/box type modules
- **One component per file** - Each file holds one struct, trait or box family with its record types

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
- **ISO/IEC 14496-12** - Box structure and the decoded box types in the [capability matrix](#capability-matrix)
- **ISO/IEC 14496-15, ISO/IEC 23001-7 (Common Encryption), ISO/IEC 23008-12 (HEIF)** - Codec configurations, encryption and item boxes as listed in the capability matrix
- **QuickTime File Format** - QuickTime metadata, sound descriptions, timecode tracks and track aperture boxes as listed in the capability matrix
- **iTunes Metadata** - `ilst` items with every typed `data` value, `mdta` items resolved through `keys`, and freeform `----` items; the `©` prefix byte is displayed as `©`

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
uses unstable rustfmt options and the coverage gate needs branch coverage; rustup installs it automatically.
CI runs formatting, strict Clippy and all tests on Linux, Windows and macOS, and the coverage gate on Linux,
for every push to `main`, `develop` and `feature/**` branches; release tags additionally must match the
`Cargo.toml` version and pass the same gates.

### Coverage

Every line, region, function and branch of the production code must be covered by tests. The gate needs
[cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) (`cargo install cargo-llvm-cov`) and `jq`:

```bash
# Fails unless coverage is 100%, listing the files with uncovered lines
scripts/coverage.sh

# Also write an HTML report to target/llvm-cov/html
scripts/coverage.sh --html
```

The gate measures the deterministic tests: unit tests, the CLI tests and the README examples. The
property-based robustness tests draw random inputs and are left out, so the result never depends on a seed.
Test modules (`#[coverage(off)]`) and the shared fixture builders in `src/test_fixtures.rs` are test code
and not measured. Code that no input can reach is removed instead of excluded.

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
- **clap_complete 4.6** - Shell completion scripts for the `completions` command
- **owo-colors 4.1** - Colored terminal output, with terminal detection (`supports-colors` feature)
- **proptest 1** (development only) - Property-based robustness tests

### Development Guidelines

- Follow Rust best practices and idioms
- Maintain cross-platform compatibility
- Use "dissect" terminology instead of "parse"
- Report problems as diagnostics with their box or frame path and offset
- Update documentation for new features; README examples and the capability matrix are checked by tests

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
