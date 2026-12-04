use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::{
        frame::{FrameContext, Id3v2Frame},
        text_encoding::decode_iso88591_string
    },
    printable::Printable,
    require
};

/// Table of Contents Frame (CTOC)
///
/// Structure: Element ID + TOC flags + Entry count + Child element IDs + Sub-frames
/// Part of ID3v2 Chapter Frame Addendum specification
#[derive(Debug, Clone)]
pub struct TableOfContentsFrame
{
    /// Element ID (null-terminated)
    pub element_id:        String,
    /// Top-level flag (true if this is a top-level TOC)
    pub top_level:         bool,
    /// Ordered flag (true if child elements are ordered)
    pub ordered:           bool,
    /// Child element IDs
    pub child_element_ids: Vec<String>,
    /// Embedded sub-frames (optional)
    pub sub_frames:        Vec<Id3v2Frame>
}

impl TableOfContentsFrame
{
    /// Parse a CTOC frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty, the element ID is unterminated, or the child element IDs are truncated
    pub fn parse(data: &[u8], context: &mut FrameContext) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("Table of contents frame data is empty")));

        let mut pos = 0;

        // Element ID (null-terminated ISO-8859-1)
        let element_id_start = pos;
        while pos < data.len() && data[pos] != 0
        {
            pos += 1;
        }
        if pos >= data.len()
        {
            return Err(anyhow!("TOC frame element ID not null-terminated"));
        }
        let element_id = decode_iso88591_string(&data[element_id_start..pos]);
        pos += 1; // Skip null terminator

        // TOC flags (1 byte)
        if pos >= data.len()
        {
            return Err(anyhow!("TOC frame missing flags"));
        }
        let flags = data[pos];
        pos += 1;

        let top_level = (flags & 0x02) != 0;
        let ordered = (flags & 0x01) != 0;

        // Entry count (1 byte)
        if pos >= data.len()
        {
            return Err(anyhow!("TOC frame missing entry count"));
        }
        let entry_count = data[pos];
        pos += 1;

        // Child element IDs (null-terminated strings)
        let mut child_element_ids = Vec::new();
        for _ in 0..entry_count
        {
            let id_start = pos;
            while pos < data.len() && data[pos] != 0
            {
                pos += 1;
            }
            if pos >= data.len()
            {
                return Err(anyhow!("TOC frame child element ID not null-terminated"));
            }
            let child_id = decode_iso88591_string(&data[id_start..pos]);
            child_element_ids.push(child_id);
            pos += 1; // Skip null terminator
        }

        // Parse embedded sub-frames (rest of the data)
        let sub_frames = if pos < data.len()
        {
            crate::id3v2::walker::parse_embedded_frames(&data[pos..], pos, context)
        }
        else
        {
            Vec::new()
        };

        Ok(TableOfContentsFrame { element_id, top_level, ordered, child_element_ids, sub_frames })
    }

    /// Get number of child elements
    pub fn child_count(&self) -> usize
    {
        self.child_element_ids.len()
    }

    /// Check if this TOC has sub-frames
    pub fn has_sub_frames(&self) -> bool
    {
        !self.sub_frames.is_empty()
    }
}

impl fmt::Display for TableOfContentsFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Element ID: \"{}\"", Printable(&self.element_id))?;
        writeln!(f, "Flags: Top-level: {}, Ordered: {}", self.top_level, self.ordered)?;

        // Display child elements on a single line
        write!(f, "Child elements ({}): ", self.child_count())?;
        for (i, child_id) in self.child_element_ids.iter().enumerate()
        {
            if i > 0
            {
                write!(f, ", ")?;
            }
            write!(f, "[{}] \"{}\"", i + 1, Printable(child_id))?;
        }
        writeln!(f)?; // End the line after all child elements

        if self.has_sub_frames() == true
        {
            writeln!(f, "Sub-frames: {} embedded frame(s)", self.sub_frames.len())?;
            writeln!(f)?; // Add newline before first embedded frame
            for (i, sub_frame) in self.sub_frames.iter().enumerate()
            {
                // Display content with embedded frame formatting helper (same as CHAP)
                crate::id3v2::frames::chapter::display_embedded_frame_content(f, sub_frame)?;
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

    /// Parses a top-level ID3v2.4 CTOC frame from `data`
    fn parse(data: &[u8]) -> Result<TableOfContentsFrame>
    {
        let mut session = DissectSession::default();
        let mut context = FrameContext {
            version_major: 4,
            depth:         0,
            path:          "CTOC".to_string(),
            offset:        FrameOffset::File(10),
            data_offset:   Some(20),
            session:       &mut session
        };
        TableOfContentsFrame::parse(data, &mut context)
    }

    #[test]
    fn test_parse_children_without_sub_frames()
    {
        let toc = parse(b"toc\0\x02\x02ch1\0ch2\0").unwrap();
        assert_eq!((toc.top_level, toc.ordered), (true, false));
        assert_eq!(toc.child_element_ids, ["ch1", "ch2"]);
        assert!(toc.has_sub_frames() == false);
        assert_eq!(display_with_failures(&toc), "Element ID: \"toc\"\nFlags: Top-level: true, Ordered: false\nChild elements (2): [1] \"ch1\", [2] \"ch2\"\n");
    }

    #[test]
    fn test_display_sub_frames()
    {
        let sub_frames = [id3_frame(4, b"TIT2", b"\x03Chapters"), id3_frame(4, b"TIT3", b"\x03All")].concat();
        let toc = parse(&[&b"toc\0\x01\x00"[..], &sub_frames].concat()).unwrap();
        assert_eq!(toc.child_count(), 0);
        let expected = [
            "Element ID: \"toc\"\n", "Flags: Top-level: false, Ordered: true\n", "Child elements (0): \n", "Sub-frames: 2 embedded frame(s)\n", "\n",
            "        Frame offset 0x0000001A, ID: [0x54, 0x49, 0x54, 0x32] = \"TIT2\", Size: [0x00, 0x00, 0x00, 0x09] = 9, Flags: 0x0000\n",
            "        Frame: TIT2 (Title/songname/content description) - Size: 9 bytes\n", "            Encoding: UTF-8\n", "            Value: \"Chapters\"\n", "\n",
            "        Frame offset 0x0000002D, ID: [0x54, 0x49, 0x54, 0x33] = \"TIT3\", Size: [0x00, 0x00, 0x00, 0x04] = 4, Flags: 0x0000\n",
            "        Frame: TIT3 (Subtitle/Description refinement) - Size: 4 bytes\n", "            Encoding: UTF-8\n", "            Value: \"All\"\n"
        ];
        assert_eq!(display_with_failures(&toc), expected.concat());
    }

    #[test]
    fn test_truncated_payload_errors()
    {
        let payload = b"t\0\x03\x02a\0b\0";
        let errors: Vec<String> = (0..payload.len()).map(|len| parse(&payload[..len]).unwrap_err().to_string()).collect();
        let child = "TOC frame child element ID not null-terminated";
        assert_eq!(errors, [
            "Table of contents frame data is empty", "TOC frame element ID not null-terminated", "TOC frame missing flags", "TOC frame missing entry count", child,
            child, child, child
        ]);
    }
}
