use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    diagnostic::DissectSession,
    id3v2::{
        frame_format::FrameFormat,
        frames::{
            attached_picture::AttachedPictureFrame, chapter::ChapterFrame, comment::CommentFrame, table_of_contents::TableOfContentsFrame, text::TextFrame,
            unique_file_id::UniqueFileIdFrame, url::UrlFrame, user_text::UserTextFrame, user_url::UserUrlFrame
        },
        tools::get_frame_description
    },
    indented::Indented
};

/// Position of a frame header
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOffset
{
    /// Absolute offset in the file
    File(u64),
    /// Offset within transformed data of the containing frame, which has no direct file position
    Decoded(u64)
}

impl FrameOffset
{
    /// Returns the numeric offset, absolute or within decoded data
    pub fn value(&self) -> u64
    {
        match self
        {
            | FrameOffset::File(offset) | FrameOffset::Decoded(offset) => *offset
        }
    }
}

impl fmt::Display for FrameOffset
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | FrameOffset::File(offset) => write!(f, "0x{:08X}", offset),
            | FrameOffset::Decoded(offset) => write!(f, "0x{:08X} (in decoded data)", offset)
        }
    }
}

/// Decoding state of one frame, shared with the frames embedded in it
///
/// Top-level frames have depth 0; each CHAP/CTOC level increments it. The session is shared by the whole tag so
/// nested and sibling frames together stay within the dissection limits and report into one diagnostics list.
#[derive(Debug)]
pub struct FrameContext<'a>
{
    /// ID3v2 major version (3 or 4)
    pub version_major: u8,
    /// Embedding depth of the frame being decoded
    pub depth:         usize,
    /// Diagnostic path of the frame being decoded, such as `CHAP/TIT2`
    pub path:          String,
    /// Position of the frame being decoded
    pub offset:        FrameOffset,
    /// File offset of the frame data, when the data are the bytes stored in the file
    pub data_offset:   Option<u64>,
    /// Budget and diagnostics of the current dissection
    pub session:       &'a mut DissectSession
}

/// Parsed content of an ID3v2 frame
#[derive(Debug, Clone)]
pub enum Id3v2FrameContent
{
    /// Text information frame (T*** except TXXX)
    Text(TextFrame),
    /// URL link frame (W*** except WXXX)
    Url(UrlFrame),
    /// User-defined text frame (TXXX)
    UserText(UserTextFrame),
    /// User-defined URL frame (WXXX)
    UserUrl(UserUrlFrame),
    /// Comment frame (COMM, USLT)
    Comment(CommentFrame),
    /// Attached picture frame (APIC)
    Picture(AttachedPictureFrame),
    /// Unique file identifier (UFID)
    UniqueFileId(UniqueFileIdFrame),
    /// Chapter frame (CHAP)
    Chapter(ChapterFrame),
    /// Table of contents frame (CTOC)
    TableOfContents(TableOfContentsFrame),
    /// Raw binary data for unsupported/unknown frames
    Binary
}

impl fmt::Display for Id3v2FrameContent
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | Id3v2FrameContent::Text(text_frame) => write!(f, "{}", text_frame),
            | Id3v2FrameContent::Url(url_frame) => write!(f, "{}", url_frame),
            | Id3v2FrameContent::UserText(user_text_frame) => write!(f, "{}", user_text_frame),
            | Id3v2FrameContent::UserUrl(user_url_frame) => write!(f, "{}", user_url_frame),
            | Id3v2FrameContent::Comment(comment_frame) => write!(f, "{}", comment_frame),
            | Id3v2FrameContent::Picture(picture_frame) => write!(f, "{}", picture_frame),
            | Id3v2FrameContent::UniqueFileId(ufid_frame) => write!(f, "{}", ufid_frame),
            | Id3v2FrameContent::Chapter(chapter_frame) => write!(f, "{}", chapter_frame),
            | Id3v2FrameContent::TableOfContents(toc_frame) => write!(f, "{}", toc_frame),
            | Id3v2FrameContent::Binary => Ok(())
        }
    }
}

/// ID3v2 frame representation for all versions
#[derive(Debug, Clone)]
pub struct Id3v2Frame
{
    /// Four-character frame identifier (e.g., "TIT2", "TPE1", "TALB")
    pub id:          String,
    /// Size bytes as stored in the frame header: synchsafe in ID3v2.4, big-endian in ID3v2.3
    pub size_bytes:  [u8; 4],
    /// Size of the frame on disk, excluding the header
    pub size:        u32,
    /// Frame flags (meaning varies by ID3v2 version)
    pub flags:       u16,
    /// Position of the frame header
    pub offset:      FrameOffset,
    /// Frame data after its format transformations were undone, without the additions after the header
    pub data:        Vec<u8>,
    /// File offset of `data`, when the data are the bytes stored in the file rather than a transformed copy
    pub data_offset: Option<u64>,
    /// Format flags and the additions they introduce
    pub format:      FrameFormat,
    /// Parsed frame content (if successfully parsed)
    pub content:     Option<Id3v2FrameContent>
}

impl Id3v2Frame
{
    /// Creates a frame from its header fields, without data
    pub fn new(id: String, size_bytes: [u8; 4], size: u32, flags: u16, offset: FrameOffset) -> Self
    {
        Self { id, size_bytes, size, flags, offset, data: Vec::new(), data_offset: None, format: FrameFormat::default(), content: None }
    }

    /// Parse frame content based on frame ID
    ///
    /// CHAP and CTOC frames decode their embedded frames within the context's depth and resource limits.
    ///
    /// # Errors
    ///
    /// Returns an error if a supported frame type is malformed or uses an encoding invalid for the version
    pub fn parse_content(&mut self, context: &mut FrameContext) -> Result<()>
    {
        let version_major = context.version_major;

        // Validate that this frame is valid for the given ID3v2 version
        if crate::id3v2::tools::is_valid_frame_for_version(&self.id, version_major) == false
        {
            // Invalid frame for this version, store as binary data
            self.content = Some(Id3v2FrameContent::Binary);
            return Ok(());
        }

        let content = match self.id.as_str()
        {
            // Text information frames
            | id if id.starts_with('T') == true && id != "TXXX" =>
            {
                let text_frame = TextFrame::parse(&self.data)?;
                // Validate text encoding for this ID3v2 version
                if text_frame.encoding.is_valid_for_version(version_major) == false
                {
                    return Err(anyhow!("Text encoding {:?} is not valid for ID3v2.{}", text_frame.encoding, version_major));
                }
                Id3v2FrameContent::Text(text_frame)
            }
            // URL link frames (no encoding to validate)
            | id if id.starts_with('W') == true && id != "WXXX" => Id3v2FrameContent::Url(UrlFrame::parse(&self.data)),
            // User-defined frames
            | "TXXX" =>
            {
                let user_text_frame = UserTextFrame::parse(&self.data)?;
                // Validate text encoding for this ID3v2 version
                if user_text_frame.encoding.is_valid_for_version(version_major) == false
                {
                    return Err(anyhow!("Text encoding {:?} is not valid for ID3v2.{}", user_text_frame.encoding, version_major));
                }
                Id3v2FrameContent::UserText(user_text_frame)
            }
            | "WXXX" =>
            {
                let user_url_frame = UserUrlFrame::parse(&self.data)?;
                // Validate text encoding for this ID3v2 version
                if user_url_frame.encoding.is_valid_for_version(version_major) == false
                {
                    return Err(anyhow!("Text encoding {:?} is not valid for ID3v2.{}", user_url_frame.encoding, version_major));
                }
                Id3v2FrameContent::UserUrl(user_url_frame)
            }
            // Comment frames
            | "COMM" | "USLT" =>
            {
                let comment_frame = CommentFrame::parse(&self.data)?;
                // Validate text encoding for this ID3v2 version
                if comment_frame.encoding.is_valid_for_version(version_major) == false
                {
                    return Err(anyhow!("Text encoding {:?} is not valid for ID3v2.{}", comment_frame.encoding, version_major));
                }
                Id3v2FrameContent::Comment(comment_frame)
            }
            // Attached picture
            | "APIC" =>
            {
                let picture_frame = AttachedPictureFrame::parse(&self.data)?;
                // Validate text encoding for this ID3v2 version
                if picture_frame.encoding.is_valid_for_version(version_major) == false
                {
                    return Err(anyhow!("Text encoding {:?} is not valid for ID3v2.{}", picture_frame.encoding, version_major));
                }
                Id3v2FrameContent::Picture(picture_frame)
            }
            // Unique file identifier (no encoding)
            | "UFID" => Id3v2FrameContent::UniqueFileId(UniqueFileIdFrame::parse(&self.data)?),
            // Chapter frames (may contain sub-frames with their own validation)
            | "CHAP" => Id3v2FrameContent::Chapter(ChapterFrame::parse(&self.data, context)?),
            | "CTOC" => Id3v2FrameContent::TableOfContents(TableOfContentsFrame::parse(&self.data, context)?),
            // Other frames remain as binary data
            | _ => Id3v2FrameContent::Binary
        };

        self.content = Some(content);
        Ok(())
    }

    /// Get text content if this is a text frame
    pub fn get_text(&self) -> Option<&str>
    {
        match &self.content
        {
            | Some(Id3v2FrameContent::Text(text_frame)) => Some(text_frame.primary_text()),
            | Some(Id3v2FrameContent::UserText(user_text_frame)) => Some(&user_text_frame.value),
            | Some(Id3v2FrameContent::Comment(comment_frame)) => Some(&comment_frame.text),
            | _ => None
        }
    }

    /// Get URL if this is a URL frame
    pub fn get_url(&self) -> Option<&str>
    {
        match &self.content
        {
            | Some(Id3v2FrameContent::Url(url_frame)) => Some(&url_frame.url),
            | Some(Id3v2FrameContent::UserUrl(user_url_frame)) => Some(&user_url_frame.url),
            | _ => None
        }
    }
}

/// Displays the title line of a frame without a line break: its ID, description, size and format flags
pub struct FrameTitle<'a>(pub &'a Id3v2Frame);

impl fmt::Display for FrameTitle<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let frame = self.0;
        write!(f, "Frame: {} ({}) - Size: {} bytes", frame.id, get_frame_description(&frame.id), frame.size)?;
        if frame.flags != 0
        {
            write!(f, " - Flags: 0x{:04X}", frame.flags)?;
            let format = frame.format.describe();
            if format.is_empty() == false
            {
                write!(f, " ({})", format.join(", "))?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Id3v2Frame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "{}", FrameTitle(self))?;

        // Show detailed parsed content using the frame's own Display implementation
        if let Some(content) = &self.content
        {
            writeln!(f)?;
            write!(f, "{}", Indented { content, indent: "    " })?;
        }

        writeln!(f)?; // Add newline at the end of frame display
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a frame with `data` and decodes its content for `version`
    fn parse(id: &str, version: u8, data: &[u8]) -> (Id3v2Frame, Result<()>)
    {
        let mut frame = Id3v2Frame::new(id.to_string(), [0, 0, 0, data.len() as u8], data.len() as u32, 0, FrameOffset::File(10));
        frame.data = data.to_vec();
        let mut session = DissectSession::default();
        let mut context = FrameContext {
            version_major: version,
            depth:         0,
            path:          id.to_string(),
            offset:        frame.offset,
            data_offset:   Some(20),
            session:       &mut session
        };
        let result = frame.parse_content(&mut context);
        (frame, result)
    }

    /// Returns the error of decoding a frame for `version`
    fn error(id: &str, version: u8, data: &[u8]) -> String
    {
        parse(id, version, data).1.unwrap_err().to_string()
    }

    #[test]
    fn test_offset_display_and_value()
    {
        assert_eq!(FrameOffset::File(0x1A).to_string(), "0x0000001A");
        assert_eq!(FrameOffset::Decoded(18).to_string(), "0x00000012 (in decoded data)");
        assert_eq!(FrameOffset::Decoded(18).value(), 18);
    }

    #[test]
    fn test_encodings_of_other_version_are_rejected()
    {
        assert_eq!(error("TIT2", 3, b"\x03title"), "Text encoding Utf8 is not valid for ID3v2.3");
        assert_eq!(error("TXXX", 3, b"\x03key\0value"), "Text encoding Utf8 is not valid for ID3v2.3");
        assert_eq!(error("WXXX", 3, b"\x02\0\0https://example.com"), "Text encoding Utf16Be is not valid for ID3v2.3");
        assert_eq!(error("COMM", 3, b"\x03engdesc\0text"), "Text encoding Utf8 is not valid for ID3v2.3");
        assert_eq!(error("APIC", 3, b"\x03image/png\0\x03\0"), "Text encoding Utf8 is not valid for ID3v2.3");
    }

    #[test]
    fn test_malformed_typed_frames_error()
    {
        assert_eq!(error("TXXX", 4, b""), "User text frame data is empty");
        assert_eq!(error("WXXX", 4, b""), "User URL frame data is empty");
        assert_eq!(error("USLT", 4, b""), "Comment frame data too short");
        assert_eq!(error("APIC", 4, b""), "Picture frame data too short");
        assert_eq!(error("UFID", 4, b""), "UFID frame data is empty");
        assert_eq!(error("CHAP", 4, b""), "Chapter frame data is empty");
        assert_eq!(error("CTOC", 4, b""), "Table of contents frame data is empty");
    }

    #[test]
    fn test_text_and_url_accessors()
    {
        let decoded = |id: &str, data: &[u8]| parse(id, 4, data).0;
        assert_eq!(decoded("TIT2", b"\x03title").get_text(), Some("title"));
        assert_eq!(decoded("TXXX", b"\x03key\0value").get_text(), Some("value"));
        assert_eq!(decoded("COMM", b"\x03engdesc\0comment").get_text(), Some("comment"));
        assert_eq!(decoded("WOAR", b"https://example.com/artist").get_url(), Some("https://example.com/artist"));
        assert_eq!(decoded("WXXX", b"\x03desc\0https://example.com").get_url(), Some("https://example.com"));

        let identifier = decoded("UFID", b"owner\0id");
        assert_eq!((identifier.get_text(), identifier.get_url()), (None, None));
    }

    #[test]
    fn test_frames_without_decoder_are_binary()
    {
        // PCNT is defined but has no decoder; TYER is defined only for ID3v2.3
        for (id, version) in [("PCNT", 4), ("TYER", 4)]
        {
            let (frame, result) = parse(id, version, &[0, 0, 0, 1]);
            assert!(result.is_ok());
            assert!(matches!(frame.content, Some(Id3v2FrameContent::Binary)), "{}", id);
            assert_eq!(display_with_failures(frame.content.as_ref().unwrap()), "");
        }
    }

    #[test]
    fn test_display_title_flags_and_content()
    {
        let title = "Frame: TIT2 (Title/songname/content description) - Size: 6 bytes";
        let content = "    Encoding: UTF-8\n    Value: \"title\"\n\n";
        let (mut frame, _) = parse("TIT2", 4, b"\x03title");
        assert_eq!(display_with_failures(&frame), format!("{}\n{}", title, content));

        // A status flag adds no format description
        frame.flags = 0x4000;
        assert_eq!(display_with_failures(&FrameTitle(&frame)), format!("{} - Flags: 0x4000", title));

        frame.flags = 0x0040;
        frame.format.group_id = Some(9);
        assert_eq!(display_with_failures(&frame), format!("{} - Flags: 0x0040 (group 9)\n{}", title, content));

        frame.content = None;
        assert_eq!(display_with_failures(&frame), format!("{} - Flags: 0x0040 (group 9)\n", title));
    }
}
