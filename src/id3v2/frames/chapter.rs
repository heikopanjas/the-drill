use std::fmt;

/// Chapter Frame (CHAP)
///
/// Structure: Element ID + Start time + End time + Start offset + End offset + Sub-frames
/// Part of ID3v2 Chapter Frame Addendum specification
use anyhow::anyhow;

use crate::{
    Result,
    id3v2::{
        frame::{FrameContext, Id3v2Frame},
        text_encoding::decode_iso88591_string,
        tools::{FrameHeaderLine, get_frame_description}
    },
    printable::Printable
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
    pub fn parse(data: &[u8], context: &mut FrameContext) -> Result<Self>
    {
        if data.is_empty()
        {
            return Err(anyhow!("Chapter frame data is empty"));
        }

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
    write!(f, "{}", FrameHeaderLine { frame, indent: "        " })?;
    writeln!(f, "        Frame: {} ({}) - Size: {} bytes", frame.id, get_frame_description(&frame.id), frame.size)?;
    if let Some(content) = &frame.content
    {
        for line in content.to_string().lines()
        {
            if line.is_empty() == false
            {
                writeln!(f, "            {}", line)?;
            }
            else
            {
                writeln!(f)?;
            }
        }
    }
    Ok(())
}
