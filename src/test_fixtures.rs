//! Byte-level builders for synthetic ISOBMFF and ID3v2 test fixtures
//!
//! Shared by unit tests (`crate::test_fixtures`) and integration tests, which include this file with
//! `#[path = "../src/test_fixtures.rs"]`, so every fixture layout is defined once.

// Each test crate uses only a subset of the builders.
#![allow(dead_code)]
// Project style requires explicit boolean comparisons; integration test crates include this file without the crate-level
// allowance of src/lib.rs.
#![allow(clippy::bool_comparison)]

/// Builds a box with an ordinary 32-bit size header
pub fn isobmff_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8>
{
    let mut bytes = (8 + payload.len() as u32).to_be_bytes().to_vec();
    bytes.extend(kind);
    bytes.extend(payload);
    bytes
}

/// Builds a box header with an explicit size field and optional largesize, without validating either
pub fn raw_box_header(size: u32, kind: &[u8; 4], largesize: Option<u64>) -> Vec<u8>
{
    let mut bytes = size.to_be_bytes().to_vec();
    bytes.extend(kind);
    if let Some(largesize) = largesize
    {
        bytes.extend(largesize.to_be_bytes());
    }
    bytes
}

/// Builds a FullBox payload: version, 24-bit flags, then `payload`
pub fn full_box_payload(version: u8, flags: u32, payload: &[u8]) -> Vec<u8>
{
    let mut bytes = vec![version];
    bytes.extend(&flags.to_be_bytes()[1..]);
    bytes.extend(payload);
    bytes
}

/// Builds the 20-byte `ftyp` box with major and compatible brand `isom`
pub fn ftyp() -> Vec<u8>
{
    isobmff_box(b"ftyp", b"isom\0\0\0\0isom")
}

/// Builds a 16x16 visual sample entry of `format` with data reference index 1, followed by `children`
pub fn visual_sample_entry(format: &[u8; 4], children: &[u8]) -> Vec<u8>
{
    let mut prefix = vec![0u8; 78];
    prefix[7] = 1;
    prefix[24..28].copy_from_slice(&[0, 16, 0, 16]);
    prefix[28..36].copy_from_slice(&[0, 0x48, 0, 0, 0, 0x48, 0, 0]);
    prefix[41] = 1;
    prefix[74..78].copy_from_slice(&[0, 0x18, 0xFF, 0xFF]);
    isobmff_box(format, &[prefix, children.to_vec()].concat())
}

/// Encodes `value` as a 4-byte ID3v2 synchsafe integer
pub fn synchsafe(value: u32) -> [u8; 4]
{
    [(value >> 21) as u8 & 0x7F, (value >> 14) as u8 & 0x7F, (value >> 7) as u8 & 0x7F, value as u8 & 0x7F]
}

/// Builds an ID3v2 frame with flags 0; version 4 uses a synchsafe size, version 3 a plain big-endian size
pub fn id3_frame(version: u8, id: &[u8; 4], payload: &[u8]) -> Vec<u8>
{
    let size = payload.len() as u32;
    let mut frame = id.to_vec();
    if version == 4
    {
        frame.extend(synchsafe(size));
    }
    else
    {
        frame.extend(size.to_be_bytes());
    }
    frame.extend([0, 0]);
    frame.extend(payload);
    frame
}

/// Builds a complete ID3v2 tag: 10-byte header with the given version and flags, followed by `body`
pub fn id3_tag(version: u8, flags: u8, body: &[u8]) -> Vec<u8>
{
    let mut tag = vec![b'I', b'D', b'3', version, 0, flags];
    tag.extend(synchsafe(body.len() as u32));
    tag.extend(body);
    tag
}

/// Builds a CHAP payload with element ID `c`, zero times and offsets, and the given embedded frames
pub fn chap_payload(sub_frames: &[u8]) -> Vec<u8>
{
    let mut payload = b"c\0".to_vec();
    payload.extend([0; 16]);
    payload.extend(sub_frames);
    payload
}

/// Builds a top-level, ordered CTOC payload with element ID `t`, no child IDs, and the given embedded frames
pub fn ctoc_payload(sub_frames: &[u8]) -> Vec<u8>
{
    let mut payload = b"t\0\x03\x00".to_vec();
    payload.extend(sub_frames);
    payload
}

/// Builds the 80 version 0 `tkhd` fields after the FullBox header, with an identity matrix
pub fn tkhd_fields(track_id: u32) -> Vec<u8>
{
    let mut tkhd = vec![0u8; 80];
    tkhd[8..12].copy_from_slice(&track_id.to_be_bytes());
    for (index, value) in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000].iter().enumerate()
    {
        tkhd[36 + index * 4..40 + index * 4].copy_from_slice(&value.to_be_bytes());
    }
    tkhd
}

/// Builds a small but complete progressive ISOBMFF file covering every box with a typed decoder
pub fn sample_isobmff_file() -> Vec<u8>
{
    let tkhd = tkhd_fields(1);
    let mut mvhd = vec![0u8; 96];
    mvhd[8..12].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[92..96].copy_from_slice(&2u32.to_be_bytes());
    for (index, value) in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000].iter().enumerate()
    {
        mvhd[32 + index * 4..36 + index * 4].copy_from_slice(&value.to_be_bytes());
    }
    let mut mdhd = vec![0u8; 20];
    mdhd[8..12].copy_from_slice(&1000u32.to_be_bytes());

    let hdlr = |handler: &[u8; 4], name: &[u8]| isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], handler, &[0; 12], name].concat()));

    let mut stsd_entries = 1u32.to_be_bytes().to_vec();
    let avcc = isobmff_box(b"avcC", &[1, 77, 0, 31, 0xFF, 0xE1, 0, 4, 0x67, 77, 0, 31, 1, 0, 2, 0x68, 0xEE]);
    let colr = isobmff_box(b"colr", b"nclx\0\x01\0\x01\0\x01\0");
    let configuration = [avcc, colr, isobmff_box(b"pasp", &[0, 0, 0, 1, 0, 0, 0, 1]), isobmff_box(b"btrt", &[0; 12])].concat();
    stsd_entries.extend(visual_sample_entry(b"avc1", &configuration));

    let stbl = [
        isobmff_box(b"stsd", &full_box_payload(0, 0, &stsd_entries)),
        isobmff_box(b"stts", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0x03, 0xE8])),
        isobmff_box(b"stsc", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1])),
        isobmff_box(b"stsz", &full_box_payload(0, 0, &[0, 0, 0, 4, 0, 0, 0, 1])),
        isobmff_box(b"stco", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 0])),
        isobmff_box(b"sdtp", &full_box_payload(0, 0, &[0x20])),
        isobmff_box(b"sgpd", &full_box_payload(1, 0, &[&b"roll"[..], &[0, 0, 0, 2, 0, 0, 0, 1, 0xFF, 0xFF]].concat())),
        isobmff_box(b"sbgp", &full_box_payload(0, 0, &[&b"roll"[..], &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]].concat()))
    ]
    .concat();

    let dref = isobmff_box(b"dref", &[full_box_payload(0, 0, &1u32.to_be_bytes()), isobmff_box(b"url ", &full_box_payload(0, 1, &[]))].concat());
    let minf = [isobmff_box(b"vmhd", &full_box_payload(0, 1, &[0; 8])), isobmff_box(b"dinf", &dref), isobmff_box(b"stbl", &stbl)].concat();
    let mdia = [isobmff_box(b"mdhd", &full_box_payload(0, 0, &mdhd)), hdlr(b"vide", b"Video\0"), isobmff_box(b"minf", &minf)].concat();
    let edts = isobmff_box(b"elst", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0x03, 0xE8, 0, 0, 0, 0, 0, 1, 0, 0]));
    let trak = [isobmff_box(b"tkhd", &full_box_payload(0, 3, &tkhd)), isobmff_box(b"edts", &edts), isobmff_box(b"mdia", &mdia)].concat();

    let title = isobmff_box(b"\xA9nam", &isobmff_box(b"data", &[0, 0, 0, 1, 0, 0, 0, 0, b'T', b'i', b't', b'l', b'e']));
    let meta = [full_box_payload(0, 0, &[]), hdlr(b"mdir", b"\0"), isobmff_box(b"ilst", &title)].concat();
    let udta = isobmff_box(b"meta", &meta);

    let moov = [isobmff_box(b"mvhd", &full_box_payload(0, 0, &mvhd)), isobmff_box(b"trak", &trak), isobmff_box(b"udta", &udta)].concat();
    [ftyp(), isobmff_box(b"moov", &moov), isobmff_box(b"free", &[]), isobmff_box(b"mdat", &[0xAB; 16])].concat()
}

/// Builds a small fragmented ISOBMFF file covering every fragmentation and indexing box with a typed decoder
pub fn sample_fragmented_file() -> Vec<u8>
{
    let fields = |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|value| value.to_be_bytes()).collect() };

    let mvex =
        [isobmff_box(b"mehd", &full_box_payload(0, 0, &fields(&[2000]))), isobmff_box(b"trex", &full_box_payload(0, 0, &fields(&[1, 1, 1000, 0, 0x0101_0000])))]
            .concat();
    let moov = isobmff_box(b"moov", &isobmff_box(b"mvex", &mvex));
    let sidx = isobmff_box(b"sidx", &full_box_payload(0, 0, &[fields(&[1, 1000, 0, 0]), vec![0, 0, 0, 1], fields(&[120, 2000, 0x9000_0000])].concat()));
    let prft = isobmff_box(b"prft", &full_box_payload(0, 0, &fields(&[1, 0xEB00_0000, 0, 0])));
    let emsg = isobmff_box(b"emsg", &full_box_payload(0, 0, &[&b"urn:example\0\0"[..], &fields(&[1000, 0, 500, 1])].concat()));

    // The trun data offset points past the moof and the mdat header to two 8-byte samples
    let traf = [
        isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &fields(&[1]))),
        isobmff_box(b"tfdt", &full_box_payload(1, 0, &fields(&[0, 0]))),
        isobmff_box(b"trun", &full_box_payload(0, 0x0301, &fields(&[2, 112, 1000, 8, 1000, 8])))
    ]
    .concat();
    let moof = isobmff_box(b"moof", &[isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[1]))), isobmff_box(b"traf", &traf)].concat());
    let mdat = isobmff_box(b"mdat", &[0xCD; 16]);

    let head = [ftyp(), moov, sidx, prft, emsg].concat();
    let moof_offset = head.len() as u32;
    let tfra = isobmff_box(b"tfra", &full_box_payload(0, 0, &[fields(&[1, 0, 1, 0, moof_offset]), vec![1, 1, 1]].concat()));
    let mfra = isobmff_box(b"mfra", &[tfra, isobmff_box(b"mfro", &full_box_payload(0, 0, &fields(&[59])))].concat());
    [head, moof, mdat, mfra].concat()
}

/// Builds a fragmented file with one Common Encryption (`cenc`) video track and one fragment of two 10-byte samples
///
/// Each sample has an 8-byte IV and one subsample covering `subsample_bytes`; the `saio` offset points `saio_shift`
/// bytes past the first `senc` record.
pub fn sample_protected_fragment(subsample_bytes: u16, saio_shift: u32) -> Vec<u8>
{
    let fields = |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|value| value.to_be_bytes()).collect() };

    let tenc = isobmff_box(b"tenc", &full_box_payload(0, 0, &[&[0, 0, 1, 8][..], &[0x11; 16]].concat()));
    let schm = isobmff_box(b"schm", &full_box_payload(0, 0, &[&b"cenc"[..], &[0, 1, 0, 0]].concat()));
    let sinf = isobmff_box(b"sinf", &[isobmff_box(b"frma", b"avc1"), schm, isobmff_box(b"schi", &tenc)].concat());
    let stsd = isobmff_box(b"stsd", &full_box_payload(0, 0, &[&1u32.to_be_bytes()[..], &visual_sample_entry(b"encv", &sinf)].concat()));
    let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"vide", &[0; 12], b"\0"].concat()));
    let mdia = isobmff_box(b"mdia", &[hdlr, isobmff_box(b"minf", &isobmff_box(b"stbl", &stsd))].concat());
    let trak = isobmff_box(b"trak", &[isobmff_box(b"tkhd", &full_box_payload(0, 3, &tkhd_fields(1))), mdia].concat());
    let trex = isobmff_box(b"trex", &full_box_payload(0, 0, &fields(&[1, 1, 1000, 10, 0])));
    let pssh = isobmff_box(
        b"pssh",
        &full_box_payload(0, 0, &[&[0x10, 0x77, 0xEF, 0xEC, 0xC0, 0xB2, 0x4D, 0x02, 0xAC, 0xE3, 0x3C, 0x1E, 0x52, 0xE2, 0xFB, 0x4B][..], &[0, 0, 0, 0]].concat())
    );
    let moov = isobmff_box(b"moov", &[trak, isobmff_box(b"mvex", &trex), pssh].concat());

    // One subsample per sample: 2 clear bytes, the rest protected
    let record = [&[0xAA; 8][..], &[0, 1, 0, 2], &(u32::from(subsample_bytes) - 2).to_be_bytes()].concat();
    let senc = isobmff_box(b"senc", &full_box_payload(0, 2, &[&2u32.to_be_bytes()[..], &record, &record].concat()));
    let saiz = isobmff_box(b"saiz", &full_box_payload(0, 0, &[16, 0, 0, 0, 2]));
    let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[1])));
    let tfhd = isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &fields(&[1])));
    let trun_len = 8 + 12;
    let saio_len = 8 + 12;
    let traf_len = 8 + tfhd.len() + trun_len + saiz.len() + saio_len + senc.len();
    let moof_len = 8 + mfhd.len() + traf_len;
    // The senc records follow the moof, mfhd and traf headers, the other traf children, and the senc header fields
    let records = 8 + mfhd.len() + 8 + tfhd.len() + trun_len + saiz.len() + saio_len + 16;
    let trun = isobmff_box(b"trun", &full_box_payload(0, 1, &fields(&[2, moof_len as u32 + 8])));
    let saio = isobmff_box(b"saio", &full_box_payload(0, 0, &fields(&[1, records as u32 + saio_shift])));
    let moof = isobmff_box(b"moof", &[mfhd, isobmff_box(b"traf", &[tfhd, trun, saiz, saio, senc].concat())].concat());
    [ftyp(), moov, moof, isobmff_box(b"mdat", &[0; 20])].concat()
}

/// Builds a small HEIF-style image file: a `meta` box with two items whose data is in `mdat`
///
/// Item 1 is an `hvc1` image with the properties `ispe` and `pixi`, item 2 an `Exif` block describing it. `primary`
/// names the primary item, `property` the second property index of item 1, and `extent_overrun` extends the extent
/// of item 1 beyond its data.
pub fn sample_item_file(primary: u16, property: u8, extent_overrun: u32) -> Vec<u8>
{
    let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"pict", &[0; 12], b"\0"].concat()));
    let pitm = isobmff_box(b"pitm", &full_box_payload(0, 0, &primary.to_be_bytes()));
    let infe = |id: u8, item_type: &[u8; 4]| isobmff_box(b"infe", &full_box_payload(2, 0, &[&[0, id, 0, 0][..], item_type, b"\0"].concat()));
    let iinf = isobmff_box(b"iinf", &[full_box_payload(0, 0, &[0, 2]), infe(1, b"hvc1"), infe(2, b"Exif")].concat());
    let iref = isobmff_box(b"iref", &[full_box_payload(0, 0, &[]), isobmff_box(b"cdsc", &[0, 2, 0, 1, 0, 1])].concat());
    let ipco = isobmff_box(
        b"ipco",
        &[isobmff_box(b"ispe", &full_box_payload(0, 0, &[0, 0, 0, 64, 0, 0, 0, 48])), isobmff_box(b"pixi", &full_box_payload(0, 0, &[3, 8, 8, 8]))].concat()
    );
    let ipma = isobmff_box(b"ipma", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 1, 2, 0x81, property]));
    let iprp = isobmff_box(b"iprp", &[ipco, ipma].concat());

    // iloc version 0 with 4-byte offsets and lengths: item 1 has 16 bytes of data, item 2 has 8
    let iloc = |data_start: u32| {
        let item = |id: u8, offset: u32, length: u32| [&[0, id, 0, 0, 0, 1][..], &offset.to_be_bytes(), &length.to_be_bytes()].concat();
        isobmff_box(b"iloc", &full_box_payload(0, 0, &[&[0x44, 0x00, 0, 2][..], &item(1, data_start, 16 + extent_overrun), &item(2, data_start + 16, 8)].concat()))
    };
    let meta_len = |iloc_len: usize| 8 + 4 + hdlr.len() + pitm.len() + iloc_len + iinf.len() + iref.len() + iprp.len();
    let data_start = (ftyp().len() + meta_len(iloc(0).len()) + 8) as u32;
    let meta = isobmff_box(b"meta", &[full_box_payload(0, 0, &[]), hdlr, pitm, iloc(data_start), iinf, iref, iprp].concat());
    [ftyp(), meta, isobmff_box(b"mdat", &[0x5A; 24])].concat()
}

/// Builds an ID3v2 tag of the given version covering every frame type with a typed decoder
pub fn sample_id3_tag(version: u8) -> Vec<u8>
{
    let utf16_text = [0x01, 0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00, 0xFF, 0xFE, 0x42, 0x00];
    let chapter = id3_frame(version, b"CHAP", &chap_payload(&id3_frame(version, b"TIT2", b"\x00Intro")));
    let toc = id3_frame(version, b"CTOC", &ctoc_payload(&id3_frame(version, b"TIT2", b"\x00Chapters")));

    let body = [
        id3_frame(version, b"TIT2", b"\x00Title"),
        id3_frame(version, b"TXXX", &utf16_text),
        id3_frame(version, b"WOAR", b"https://example.com"),
        id3_frame(version, b"WXXX", b"\x00desc\0https://example.com"),
        id3_frame(version, b"COMM", b"\x00engdesc\0comment"),
        id3_frame(version, b"APIC", b"\x00image/png\0\x03cover\0\x89PNG"),
        id3_frame(version, b"UFID", b"owner\0id"),
        chapter,
        toc,
        vec![0; 16]
    ]
    .concat();
    id3_tag(version, 0, &body)
}

/// Returns every complete sample file: the fixtures above plus MPEG audio without a tag and unrecognized bytes
pub fn sample_files() -> Vec<Vec<u8>>
{
    vec![
        sample_isobmff_file(),
        sample_fragmented_file(),
        sample_protected_fragment(10, 0),
        sample_item_file(1, 2, 0),
        sample_id3_tag(3),
        sample_id3_tag(4),
        vec![0xFF, 0xFB, 0x90, 0x00],
        b"plain text".to_vec(),
    ]
}

/// Writer that accepts `writes_left` write calls and refuses every later one
///
/// Implements both `io::Write` and `fmt::Write`, so the error path after each write of a renderer or a `Display`
/// implementation can be run; a flush counts as a write. `refused` records whether a write was refused.
pub struct FailingWriter
{
    pub writes_left: usize,
    pub refused:     bool,
    pub written:     Vec<u8>
}

impl FailingWriter
{
    /// Accepts the write of `bytes` unless no writes are left
    fn accept(&mut self, bytes: &[u8]) -> bool
    {
        self.refused |= self.writes_left == 0;
        if self.writes_left == 0
        {
            return false;
        }
        self.writes_left -= 1;
        self.written.extend(bytes);
        true
    }
}

impl std::io::Write for FailingWriter
{
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize>
    {
        match self.accept(buf)
        {
            | true => Ok(buf.len()),
            | false => Err(std::io::Error::other("injected write failure"))
        }
    }

    fn flush(&mut self) -> std::io::Result<()>
    {
        match self.accept(&[])
        {
            | true => Ok(()),
            | false => Err(std::io::Error::other("injected flush failure"))
        }
    }
}

impl std::fmt::Write for FailingWriter
{
    fn write_str(&mut self, text: &str) -> std::fmt::Result
    {
        match self.accept(text.as_bytes())
        {
            | true => Ok(()),
            | false => Err(std::fmt::Error)
        }
    }
}

/// Runs `write` with its first write refused, then its second, and so on until it succeeds; returns the output
///
/// Every error path after a write thus runs once. Panics if `write` succeeds although a write was refused, since that
/// output would be incomplete.
pub fn write_with_failures<E>(write: impl Fn(&mut FailingWriter) -> Result<(), E>) -> String
{
    let mut writes_left = 0;
    loop
    {
        let mut writer = FailingWriter { writes_left, refused: false, written: Vec::new() };
        if write(&mut writer).is_ok()
        {
            assert!(writer.refused == false, "write {} failed, but the writer reported success", writes_left + 1);
            return String::from_utf8(writer.written).expect("output is UTF-8");
        }
        writes_left += 1;
    }
}

/// Formats `value` with every write refused in turn, as [`write_with_failures`] does; returns the complete text
pub fn display_with_failures(value: &impl std::fmt::Display) -> String
{
    write_with_failures(|writer| std::fmt::Write::write_fmt(writer, format_args!("{}", value)))
}

/// In-memory source that accepts `operations_left` reads and seeks and refuses every later one
pub struct FailingSource<'a>
{
    pub source:          std::io::Cursor<&'a [u8]>,
    pub operations_left: usize,
    pub refused:         bool
}

impl FailingSource<'_>
{
    /// Counts one operation, returning an error if none are left
    fn operation(&mut self) -> std::io::Result<()>
    {
        self.refused |= self.operations_left == 0;
        if self.operations_left == 0
        {
            return Err(std::io::Error::other("injected read failure"));
        }
        self.operations_left -= 1;
        Ok(())
    }
}

impl std::io::Read for FailingSource<'_>
{
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize>
    {
        self.operation()?;
        std::io::Read::read(&mut self.source, buf)
    }
}

impl std::io::Seek for FailingSource<'_>
{
    fn seek(&mut self, position: std::io::SeekFrom) -> std::io::Result<u64>
    {
        self.operation()?;
        std::io::Seek::seek(&mut self.source, position)
    }
}

/// Runs `read` on `bytes` with its first read or seek refused, then its second, and so on until it succeeds
///
/// Every error path after a read or seek thus runs once. Panics if `read` succeeds although an operation was refused,
/// since an I/O error must not be mistaken for content. Returns the successful result.
pub fn read_with_failures<T, E>(bytes: &[u8], read: impl Fn(&mut FailingSource) -> Result<T, E>) -> T
{
    let mut operations_left = 0;
    loop
    {
        let mut source = FailingSource { source: std::io::Cursor::new(bytes), operations_left, refused: false };
        if let Ok(value) = read(&mut source)
        {
            assert!(source.refused == false, "operation {} failed, but the reader reported success", operations_left + 1);
            return value;
        }
        operations_left += 1;
    }
}
