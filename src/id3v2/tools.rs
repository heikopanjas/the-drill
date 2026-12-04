use std::{
    fmt,
    io::{ErrorKind, SeekFrom}
};

use anyhow::{Context, anyhow};

use crate::{
    Result,
    id3v2::{frame::Id3v2Frame, tag::TAG_HEADER_SIZE},
    media_dissector::ReadSeek
};

/// Get a human-readable description for an ID3v2 frame ID (unified for v2.3 and v2.4)
pub fn get_frame_description(frame_id: &str) -> &'static str
{
    match frame_id
    {
        | "TIT1" => "Content group description",
        | "TIT2" => "Title/songname/content description",
        | "TIT3" => "Subtitle/Description refinement",
        | "TALB" => "Album/Movie/Show title",
        | "TOAL" => "Original album/movie/show title",
        | "TRCK" => "Track number/Position in set",
        | "TPOS" => "Part of a set",
        | "TSST" => "Set subtitle",
        | "TSRC" => "ISRC (international standard recording code)",
        | "TPE1" => "Lead performer(s)/Soloist(s)",
        | "TPE2" => "Band/orchestra/accompaniment",
        | "TPE3" => "Conductor/performer refinement",
        | "TPE4" => "Interpreted, remixed, or otherwise modified by",
        | "TOPE" => "Original artist(s)/performer(s)",
        | "TEXT" => "Lyricist/Text writer",
        | "TOLY" => "Original lyricist(s)/text writer(s)",
        | "TCOM" => "Composer",
        | "TMCL" => "Musician credits list",
        | "TIPL" => "Involved people list",
        | "TENC" => "Encoded by",
        | "TBPM" => "BPM (beats per minute)",
        | "TLEN" => "Length",
        | "TKEY" => "Initial key",
        | "TLAN" => "Language(s)",
        | "TCON" => "Content type",
        | "TFLT" => "File type",
        | "TMED" => "Media type",
        | "TMOO" => "Mood",
        | "TCOP" => "Copyright message",
        | "TPRO" => "Produced notice",
        | "TPUB" => "Publisher",
        | "TOWN" => "File owner/licensee",
        | "TRSN" => "Internet radio station name",
        | "TRSO" => "Internet radio station owner",
        | "TOFN" => "Original filename",
        | "TDLY" => "Playlist delay",
        | "TDEN" => "Encoding time",
        | "TDOR" => "Original release time",
        | "TDRC" => "Recording time",
        | "TDRL" => "Release time",
        | "TDTG" => "Tagging time",
        | "TSSE" => "Software/Hardware and settings used for encoding",
        | "TSOA" => "Album sort order",
        | "TSOP" => "Performer sort order",
        | "TSOT" => "Title sort order",
        | "TXXX" => "User defined text information frame",

        // ID3v2.3 specific frames
        | "TDAT" => "Date",
        | "TIME" => "Time",
        | "TORY" => "Original release year",
        | "TRDA" => "Recording dates",
        | "TSIZ" => "Size",
        | "TYER" => "Year",
        | "IPLS" => "Involved people list",
        | "RVAD" => "Relative volume adjustment",
        | "EQUA" => "Equalisation",

        // ID3v2.4 specific frames
        | "RVA2" => "Relative volume adjustment (2)",
        | "EQU2" => "Equalisation (2)",
        | "SEEK" => "Seek frame",
        | "ASPI" => "Audio seek point index",
        | "SIGN" => "Signature frame",

        // URL frames
        | "WCOM" => "Commercial information",
        | "WCOP" => "Copyright/Legal information",
        | "WOAF" => "Official audio file webpage",
        | "WOAR" => "Official artist/performer webpage",
        | "WOAS" => "Official audio source webpage",
        | "WORS" => "Official internet radio station homepage",
        | "WPAY" => "Payment",
        | "WPUB" => "Publishers official webpage",
        | "WXXX" => "User defined URL link frame",

        // Other frames
        | "MCDI" => "Music CD identifier",
        | "ETCO" => "Event timing codes",
        | "MLLT" => "MPEG location lookup table",
        | "SYTC" => "Synchronized tempo codes",
        | "USLT" => "Unsychronized lyric/text transcription",
        | "SYLT" => "Synchronized lyric/text",
        | "COMM" => "Comments",
        | "RVRB" => "Reverb",
        | "PCNT" => "Play counter",
        | "POPM" => "Popularimeter",
        | "RBUF" => "Recommended buffer size",
        | "AENC" => "Audio encryption",
        | "LINK" => "Linked information",
        | "POSS" => "Position synchronisation frame",
        | "USER" => "Terms of use",
        | "OWNE" => "Ownership frame",
        | "COMR" => "Commercial frame",
        | "ENCR" => "Encryption method registration",
        | "GRID" => "Group identification registration",
        | "PRIV" => "Private frame",
        | "GEOB" => "General encapsulated object",
        | "UFID" => "Unique file identifier",
        | "APIC" => "Attached picture",

        // Chapter frames (ID3v2 Chapter Frame Addendum)
        | "CHAP" => "Chapter frame",
        | "CTOC" => "Table of contents frame",

        | _ => "Unknown frame type"
    }
}

/// Check if the given header indicates an ID3v2 file and return the version
pub fn detect_id3v2_version(header: &[u8]) -> Option<(u8, u8)>
{
    if header.len() >= 5 && header[0..3] == [0x49, 0x44, 0x33]
    {
        // "ID3" found
        let major_version = header[3];
        let minor_version = header[4];
        return Some((major_version, minor_version));
    }
    None
}

/// Check if the given header indicates an MPEG file (which might contain ID3v2)
pub fn detect_mpeg_sync(header: &[u8]) -> bool
{
    // Check for MPEG sync pattern (0xFF followed by 0xFB, 0xFA, 0xF3, 0xF2)
    header.len() >= 2 && header[0] == 0xFF && (header[1] & 0xE0) == 0xE0
}

/// Reads the 10-byte ID3v2 tag header at the start of `file`
///
/// Returns `None` if the file is shorter than a tag header or does not start with `ID3`. Leaves the position after the
/// header.
///
/// # Errors
///
/// Returns an error if seeking or reading fails for a reason other than the file being too short
pub fn read_id3v2_header(file: &mut dyn ReadSeek) -> Result<Option<[u8; TAG_HEADER_SIZE]>>
{
    file.seek(SeekFrom::Start(0))?;
    let mut header = [0u8; TAG_HEADER_SIZE];

    match file.read_exact(&mut header)
    {
        | Ok(()) if header.starts_with(b"ID3") == true => Ok(Some(header)),
        | Ok(()) => Ok(None),
        | Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(None),
        | Err(error) => Err(error).context("Failed to read the ID3v2 tag header")
    }
}

/// Verifies that a tag body of `tag_size` bytes after the 10-byte header fits in a file of `file_len` bytes
///
/// Called before the tag body is allocated, so a corrupt size cannot trigger a large allocation that the file can
/// never fill.
///
/// # Errors
///
/// Returns an error if the tag body extends beyond the end of the file
pub fn check_tag_fits(file_len: u64, tag_size: u32) -> Result<()>
{
    let available = file_len.saturating_sub(TAG_HEADER_SIZE as u64);
    if u64::from(tag_size) > available
    {
        return Err(anyhow!("Tag size {} bytes exceeds the {} bytes that follow the header", tag_size, available));
    }
    Ok(())
}

/// Decodes a synchsafe integer, in which every byte carries 7 bits, from the low 7 bits of each byte
///
/// Use [`decode_synchsafe_int`] unless invalid bytes are reported separately.
pub fn decode_synchsafe_masked(bytes: &[u8]) -> u32
{
    bytes.iter().fold(0, |value, &byte| (value << 7) | u32::from(byte & 0x7F))
}

/// Decodes a 4-byte synchsafe integer, in which every byte carries 7 bits
///
/// # Errors
///
/// Returns an error if a byte has its most significant bit set, which the synchsafe format forbids
pub fn decode_synchsafe_int(bytes: &[u8]) -> Result<u32>
{
    if let Some(byte) = bytes.iter().find(|&&byte| byte & 0x80 != 0)
    {
        return Err(anyhow!("synchsafe integer {:02X?} has byte 0x{:02X} with its most significant bit set", bytes, byte));
    }
    Ok(decode_synchsafe_masked(bytes))
}

/// How a syntactically valid frame ID relates to the defined frames of a version
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameIdStatus
{
    /// Defined for this version
    Defined,
    /// Experimental frame (`X`, `Y` or `Z` prefix), free for everyone to use
    Experimental,
    /// Defined only for the other ID3v2 version
    OtherVersion,
    /// Not defined by any supported version
    Undefined
}

/// Returns true if `id` is a syntactically valid frame ID: four characters from `A`-`Z` and `0`-`9`
pub fn is_frame_id(id: &[u8]) -> bool
{
    id.len() == 4 && id.iter().all(|&byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

/// Classifies a syntactically valid frame ID for `version_major`
pub fn frame_id_status(id: &str, version_major: u8) -> FrameIdStatus
{
    let other_version = if version_major == 4
    {
        3
    }
    else
    {
        4
    };
    if is_valid_frame_for_version(id, version_major) == true
    {
        FrameIdStatus::Defined
    }
    else if id.starts_with(['X', 'Y', 'Z']) == true
    {
        FrameIdStatus::Experimental
    }
    else if is_valid_frame_for_version(id, other_version) == true
    {
        FrameIdStatus::OtherVersion
    }
    else
    {
        FrameIdStatus::Undefined
    }
}

/// Removes unsynchronisation (0xFF 0x00 -> 0xFF) from ID3v2 data
///
/// Returns the restored data and, in ascending order, the positions in the restored data of each 0xFF that was followed
/// by a removed 0x00, so positions can be mapped back to the original bytes.
pub fn remove_unsynchronization(data: &[u8]) -> (Vec<u8>, Vec<usize>)
{
    let mut result = Vec::with_capacity(data.len());
    let mut removed = Vec::new();
    let mut i = 0;

    while i < data.len()
    {
        result.push(data[i]);
        if data[i] == 0xFF && data.get(i + 1) == Some(&0x00)
        {
            removed.push(result.len() - 1);
            i += 2;
        }
        else
        {
            i += 1;
        }
    }

    (result, removed)
}

/// Check if a frame ID is valid for ID3v2.3
pub fn is_valid_id3v2_3_frame(frame_id: &str) -> bool
{
    const VALID_ID3V2_3_FRAME_IDS: &[&str] = &[
        // Text information frames
        "TALB", "TBPM", "TCOM", "TCON", "TCOP", "TDAT", "TDLY", "TENC", "TEXT", "TFLT", "TIME", "TIT1", "TIT2", "TIT3", "TKEY", "TLAN", "TLEN", "TMED", "TOAL", "TOFN",
        "TOLY", "TOPE", "TORY", "TOWN", "TPE1", "TPE2", "TPE3", "TPE4", "TPOS", "TPUB", "TRCK", "TRDA", "TRSN", "TRSO", "TSIZ", "TSRC", "TSSE", "TYER", "TXXX",
        // URL link frames
        "WCOM", "WCOP", "WOAF", "WOAR", "WOAS", "WORS", "WPAY", "WPUB", "WXXX", // Other frames
        "UFID", "MCDI", "ETCO", "MLLT", "SYTC", "USLT", "SYLT", "COMM", "RVAD", "EQUA", "RVRB", "PCNT", "POPM", "RBUF", "AENC", "LINK", "POSS", "USER", "OWNE",
        "COMR", "ENCR", "GRID", "PRIV", "GEOB", "IPLS", "APIC", // Chapter frames (ID3v2 Chapter Frame Addendum)
        "CHAP", "CTOC"
    ];

    VALID_ID3V2_3_FRAME_IDS.contains(&frame_id)
}

/// Check if a frame ID is valid for ID3v2.4
pub fn is_valid_id3v2_4_frame(frame_id: &str) -> bool
{
    const VALID_ID3V2_4_FRAME_IDS: &[&str] = &[
        // Text information frames
        "TALB", "TBPM", "TCOM", "TCON", "TCOP", "TDEN", "TDLY", "TDOR", "TDRC", "TDRL", "TDTG", "TENC", "TEXT", "TFLT", "TIPL", "TIT1", "TIT2", "TIT3", "TKEY", "TLAN",
        "TLEN", "TMCL", "TMED", "TMOO", "TOAL", "TOFN", "TOLY", "TOPE", "TOWN", "TPE1", "TPE2", "TPE3", "TPE4", "TPOS", "TPRO", "TPUB", "TRCK", "TRSN", "TRSO",
        "TSOA", "TSOP", "TSOT", "TSRC", "TSSE", "TSST", "TXXX", // URL link frames
        "WCOM", "WCOP", "WOAF", "WOAR", "WOAS", "WORS", "WPAY", "WPUB", "WXXX", // Other frames
        "UFID", "MCDI", "ETCO", "MLLT", "SYTC", "USLT", "SYLT", "COMM", "RVA2", "EQU2", "RVRB", "PCNT", "POPM", "RBUF", "AENC", "LINK", "POSS", "USER", "OWNE",
        "COMR", "ENCR", "GRID", "PRIV", "GEOB", "APIC", "SEEK", "ASPI", "SIGN", // Chapter frames (ID3v2 Chapter Frame Addendum)
        "CHAP", "CTOC"
    ];

    VALID_ID3V2_4_FRAME_IDS.contains(&frame_id)
}

/// Check if a frame ID is valid for a specific ID3v2 version
pub fn is_valid_frame_for_version(frame_id: &str, version_major: u8) -> bool
{
    match version_major
    {
        | 3 => is_valid_id3v2_3_frame(frame_id),
        | 4 => is_valid_id3v2_4_frame(frame_id),
        | _ => false // Unsupported version
    }
}

/// Displays a frame header line: offset, identifier, size bytes as stored, decoded size and flags
pub struct FrameHeaderLine<'a>
{
    pub frame:  &'a Id3v2Frame,
    pub indent: &'a str
}

impl fmt::Display for FrameHeaderLine<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("0x{:02X}", byte)).collect::<Vec<_>>().join(", ");
        let frame = self.frame;
        writeln!(
            f,
            "{}Frame offset {}, ID: [{}] = \"{}\", Size: [{}] = {}, Flags: 0x{:04X}",
            self.indent,
            frame.offset,
            hex(frame.id.as_bytes()),
            frame.id,
            hex(&frame.size_bytes),
            frame.size,
            frame.flags
        )
    }
}

/// Displays the heading of an embedded frame: its header line and its ID, description and size
pub struct EmbeddedFrameHeading<'a>
{
    pub frame:  &'a Id3v2Frame,
    pub indent: &'a str
}

impl fmt::Display for EmbeddedFrameHeading<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let frame = self.frame;
        write!(f, "{}", FrameHeaderLine { frame, indent: self.indent })?;
        writeln!(f, "{}Frame: {} ({}) - Size: {} bytes", self.indent, frame.id, get_frame_description(&frame.id), frame.size)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_check_tag_fits_rejects_sizes_beyond_file()
    {
        assert!(check_tag_fits(110, 100).is_ok());
        assert!(check_tag_fits(110, 101).is_err());
        assert!(check_tag_fits(20, 0x0FFF_FFFF).is_err());
        assert!(check_tag_fits(5, 0).is_ok());
    }

    #[test]
    fn test_synchsafe_decoding()
    {
        assert_eq!(decode_synchsafe_int(&[0, 0, 1, 0]).unwrap(), 128);
        assert_eq!(decode_synchsafe_int(&[0x7F, 0x7F, 0x7F, 0x7F]).unwrap(), 0x0FFF_FFFF);
        assert!(decode_synchsafe_int(&[0, 0, 0, 0x80]).is_err());
        assert_eq!(decode_synchsafe_masked(&[0, 0, 0, 0x81]), 1);
    }

    #[test]
    fn test_frame_id_syntax_and_status()
    {
        assert!(is_frame_id(b"TIT2") && is_frame_id(b"XYZ1"));
        assert!(is_frame_id(b"tit2") == false && is_frame_id(b"TI T") == false && is_frame_id(b"\0\0\0\0") == false);

        assert_eq!(frame_id_status("TIT2", 4), FrameIdStatus::Defined);
        assert_eq!(frame_id_status("XABC", 4), FrameIdStatus::Experimental);
        assert_eq!(frame_id_status("TYER", 4), FrameIdStatus::OtherVersion);
        assert_eq!(frame_id_status("TDRC", 3), FrameIdStatus::OtherVersion);
        assert_eq!(frame_id_status("ABCD", 4), FrameIdStatus::Undefined);
        assert!(is_frame_id(b"TIT") == false);
        assert!(is_frame_id(b"TIT22") == false);
    }

    /// Returns the frame IDs that the frame overview of a specification lists on lines starting with `prefix`
    fn declared_frame_ids<'a>(spec: &'a str, prefix: &str) -> Vec<&'a str>
    {
        spec.lines()
            .filter_map(|line| line.strip_prefix(prefix))
            .filter_map(|line| line.split_whitespace().nth(1))
            .filter(|id| is_frame_id(id.as_bytes()) == true)
            .collect()
    }

    #[test]
    fn test_every_specified_frame_has_a_description()
    {
        let v3 = declared_frame_ids(include_str!("../../docs/id3v2.3.0.txt"), "  4.");
        let v4 = declared_frame_ids(include_str!("../../docs/id3v2.4.0-frames.txt"), "  4.");
        let chapters = declared_frame_ids(include_str!("../../docs/id3v2-chapters-1.0 - ID3.org.txt"), "3.");
        assert_eq!((v3.len(), v4.len()), (74, 83));
        assert_eq!(chapters, ["CHAP", "CTOC"]);

        for (ids, version) in [(&v3, 3), (&v4, 4), (&chapters, 3), (&chapters, 4)]
        {
            for id in ids.iter()
            {
                assert!(is_valid_frame_for_version(id, version) == true, "{} in ID3v2.{}", id, version);
                assert_ne!(get_frame_description(id), "Unknown frame type", "{}", id);
            }
        }
        assert_eq!(get_frame_description("TIT2"), "Title/songname/content description");
        assert_eq!(get_frame_description("CTOC"), "Table of contents frame");
        assert_eq!(get_frame_description("ABCD"), "Unknown frame type");
        assert_eq!(get_frame_description("XTST"), "Unknown frame type");
    }

    #[test]
    fn test_only_versions_3_and_4_define_frames()
    {
        assert!(is_valid_frame_for_version("TIT2", 2) == false);
        assert!(is_valid_frame_for_version("TIT2", 5) == false);
        assert_eq!(frame_id_status("TIT2", 2), FrameIdStatus::OtherVersion);
    }

    #[test]
    fn test_remove_unsynchronization_keeps_other_bytes()
    {
        let (restored, removed) = remove_unsynchronization(&[0xFF, 0x00, 0xFF, 0xE0, 0x00, 0xFF, 0x00, 0x00, 0xFF]);
        assert_eq!(restored, [0xFF, 0xFF, 0xE0, 0x00, 0xFF, 0x00, 0xFF]);
        assert_eq!(removed, [0, 4]);
    }
}
