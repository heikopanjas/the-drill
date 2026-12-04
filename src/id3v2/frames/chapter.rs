use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::{
        frame::{FrameContext, Id3v2Frame},
        text_encoding::decode_iso88591_string,
        tools::EmbeddedFrameHeading
    },
    indented::Indented,
    printable::Printable,
    require
};

/// Format a timestamp from milliseconds to "hh:mm:ss.ms" format
pub fn format_timestamp(ms: u32) -> String
{
    let total_seconds = ms / 1000;
    let milliseconds = ms % 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, seconds, milliseconds)
}

/// Chapter Frame (CHAP)
///
/// Structure: Element ID + Start time + End time + Start offset + End offset + Sub-frames
/// Part of ID3v2 Chapter Frame Addendum specification
#[derive(Debug, Clone)]
pub struct ChapterFrame
{
    /// Element ID (null-terminated)
    pub element_id:   String,
    /// Start time in milliseconds
    pub start_time:   u32,
    /// End time in milliseconds
    pub end_time:     u32,
    /// Start byte offset (0xFFFFFFFF if not used)
    pub start_offset: u32,
    /// End byte offset (0xFFFFFFFF if not used)
    pub end_offset:   u32,
    /// Embedded sub-frames (optional)
    pub sub_frames:   Vec<Id3v2Frame>
}

impl ChapterFrame
{
    /// Parse a CHAP frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty, the element ID is unterminated, or the times are truncated
    pub fn parse(data: &[u8], context: &mut FrameContext) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("Chapter frame data is empty")));

        let mut pos = 0;

        // Element ID (null-terminated ISO-8859-1)
        let element_id_start = pos;
        while pos < data.len() && data[pos] != 0
        {
            pos += 1;
        }
        if pos >= data.len()
        {
            return Err(anyhow!("Chapter frame element ID not null-terminated"));
        }
        let element_id = decode_iso88591_string(&data[element_id_start..pos]);
        pos += 1; // Skip null terminator

        // Start time (4 bytes)
        if pos + 4 > data.len()
        {
            return Err(anyhow!("Chapter frame missing start time"));
        }
        let start_time = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;

        // End time (4 bytes)
        if pos + 4 > data.len()
        {
            return Err(anyhow!("Chapter frame missing end time"));
        }
        let end_time = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;

        // Start offset (4 bytes)
        if pos + 4 > data.len()
        {
            return Err(anyhow!("Chapter frame missing start offset"));
        }
        let start_offset = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;

        // End offset (4 bytes)
        if pos + 4 > data.len()
        {
            return Err(anyhow!("Chapter frame missing end offset"));
        }
        let end_offset = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;

        // Parse embedded sub-frames (rest of the data)
        let sub_frames = if pos < data.len()
        {
            crate::id3v2::walker::parse_embedded_frames(&data[pos..], pos, context)
        }
        else
        {
            Vec::new()
        };

        Ok(ChapterFrame { element_id, start_time, end_time, start_offset, end_offset, sub_frames })
    }

    /// Check if byte offsets are used (not 0xFFFFFFFF)
    pub fn has_byte_offsets(&self) -> bool
    {
        self.start_offset != 0xFFFFFFFF && self.end_offset != 0xFFFFFFFF
    }

    /// Get chapter duration in milliseconds
    pub fn duration(&self) -> u32
    {
        self.end_time.saturating_sub(self.start_time)
    }
}

impl fmt::Display for ChapterFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Element ID: \"{}\"", Printable(&self.element_id))?;
        let start_formatted = format_timestamp(self.start_time);
        let end_formatted = format_timestamp(self.end_time);
        let duration_formatted = format_timestamp(self.duration());
        writeln!(f, "Time: {} - {} (duration: {})", start_formatted, end_formatted, duration_formatted)?;
        if self.has_byte_offsets() == true
        {
            writeln!(f, "Byte offsets: {} - {}", self.start_offset, self.end_offset)?;
        }
        if self.sub_frames.is_empty() == false
        {
            writeln!(f, "Sub-frames: {} embedded frame(s)", self.sub_frames.len())?;
            writeln!(f)?; // Add newline before first embedded frame
            for (i, sub_frame) in self.sub_frames.iter().enumerate()
            {
                // Display content with embedded frame formatting helper
                display_embedded_frame_content(f, sub_frame)?;
                // Add newline between embedded frames but not after the last one
                if i < self.sub_frames.len() - 1
                {
                    writeln!(f)?;
                }
            }
        }
        Ok(())
    }
}

/// Displays an embedded frame like a top-level frame, indented one level deeper
pub fn display_embedded_frame_content(f: &mut fmt::Formatter<'_>, frame: &Id3v2Frame) -> fmt::Result
{
    write!(f, "{}", EmbeddedFrameHeading { frame, indent: "        " })?;
    match &frame.content
    {
        | Some(content) => write!(f, "{}", Indented { content, indent: "            " }),
        | None => Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{
        diagnostic::DissectSession,
        id3v2::frame::FrameOffset,
        test_fixtures::{display_with_failures, id3_frame}
    };

    /// Builds a CHAP payload with element ID `ch1`, 1.000 s to 61.500 s, the given byte offsets and embedded frames
    fn chapter_payload([start_offset, end_offset]: [u32; 2], sub_frames: &[u8]) -> Vec<u8>
    {
        [&b"ch1\0"[..], &1000u32.to_be_bytes(), &61500u32.to_be_bytes(), &start_offset.to_be_bytes(), &end_offset.to_be_bytes(), sub_frames].concat()
    }

    /// Parses a top-level ID3v2.4 CHAP frame from `data`
    fn parse(data: &[u8]) -> Result<ChapterFrame>
    {
        let mut session = DissectSession::default();
        let mut context = FrameContext {
            version_major: 4,
            depth:         0,
            path:          "CHAP".to_string(),
            offset:        FrameOffset::File(10),
            data_offset:   Some(20),
            session:       &mut session
        };
        ChapterFrame::parse(data, &mut context)
    }

    #[test]
    fn test_format_timestamp()
    {
        assert_eq!(format_timestamp(0), "00:00:00.000");
        assert_eq!(format_timestamp(3_723_004), "01:02:03.004");
    }

    #[test]
    fn test_parse_without_sub_frames_or_byte_offsets()
    {
        let chapter = parse(&chapter_payload([0, 0xFFFF_FFFF], &[])).unwrap();
        assert_eq!((chapter.start_time, chapter.end_time, chapter.duration()), (1000, 61500, 60500));
        assert!(chapter.sub_frames.is_empty());
        assert!(chapter.has_byte_offsets() == false);
        assert_eq!(display_with_failures(&chapter), "Element ID: \"ch1\"\nTime: 00:00:01.000 - 00:01:01.500 (duration: 00:01:00.500)\n");
    }

    #[test]
    fn test_display_with_byte_offsets_and_sub_frames()
    {
        // The second embedded frame has an invalid encoding, so it has no content
        let sub_frames = [id3_frame(4, b"TIT2", b"\x03Intro"), id3_frame(4, b"TIT3", b"\x09bad")].concat();
        let chapter = parse(&chapter_payload([4096, 8192], &sub_frames)).unwrap();
        assert_eq!(chapter.sub_frames.len(), 2);
        assert!(chapter.sub_frames[1].content.is_none());
        let expected = [
            "Element ID: \"ch1\"\n", "Time: 00:00:01.000 - 00:01:01.500 (duration: 00:01:00.500)\n", "Byte offsets: 4096 - 8192\n",
            "Sub-frames: 2 embedded frame(s)\n", "\n",
            "        Frame offset 0x00000028, ID: [0x54, 0x49, 0x54, 0x32] = \"TIT2\", Size: [0x00, 0x00, 0x00, 0x06] = 6, Flags: 0x0000\n",
            "        Frame: TIT2 (Title/songname/content description) - Size: 6 bytes\n", "            Encoding: UTF-8\n", "            Value: \"Intro\"\n", "\n",
            "        Frame offset 0x00000038, ID: [0x54, 0x49, 0x54, 0x33] = \"TIT3\", Size: [0x00, 0x00, 0x00, 0x04] = 4, Flags: 0x0000\n",
            "        Frame: TIT3 (Subtitle/Description refinement) - Size: 4 bytes\n"
        ];
        assert_eq!(display_with_failures(&chapter), expected.concat());
    }

    #[test]
    fn test_truncated_payload_errors()
    {
        let payload = chapter_payload([0, 0], &[]);
        let errors: Vec<String> = (0..payload.len()).map(|len| parse(&payload[..len]).unwrap_err().to_string()).collect();
        let expected: Vec<&str> = (0..payload.len())
            .map(|len| match len
            {
                | 0 => "Chapter frame data is empty",
                | 1..=3 => "Chapter frame element ID not null-terminated",
                | 4..=7 => "Chapter frame missing start time",
                | 8..=11 => "Chapter frame missing end time",
                | 12..=15 => "Chapter frame missing start offset",
                | _ => "Chapter frame missing end offset"
            })
            .collect();
        assert_eq!(errors, expected);
    }
}
