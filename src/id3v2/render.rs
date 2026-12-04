//! Text rendering of dissected ID3v2 tags

use std::io::Write;

use crate::{
    Result,
    cli::DissectOptions,
    hexdump::HexDump,
    id3v2::{
        frame::{FrameTitle, Id3v2Frame, Id3v2FrameContent},
        frames::chapter::format_timestamp,
        tag::{FLAG_EXPERIMENTAL, FLAG_EXTENDED_HEADER, FLAG_FOOTER, FLAG_UNSYNCHRONISATION, Id3v2Tag, Id3v2TagBody},
        tools::{EmbeddedFrameHeading, FrameHeaderLine}
    },
    indented::Indented,
    printable::Printable
};

/// Hexdump byte limit for attached pictures, which are usually large binary images
const PICTURE_DUMP_LIMIT: usize = 128;

/// Writes the sections of `tag` selected by `options`
///
/// # Errors
///
/// Returns an error if writing fails
pub fn render_tag(tag: &Id3v2Tag, options: &DissectOptions, out: &mut dyn Write) -> Result<()>
{
    if options.show_header == true
    {
        render_header(tag, out)?;
    }
    if let Some(body) = &tag.body
    {
        render_body(tag, body, options, out)?;
    }
    Ok(())
}

/// Writes the raw header bytes and the interpreted header fields
fn render_header(tag: &Id3v2Tag, out: &mut dyn Write) -> Result<()>
{
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("0x{:02X}", byte)).collect::<Vec<_>>().join(", ");
    writeln!(out, "  Raw header bytes: [{}]", hex(&tag.header_bytes))?;
    writeln!(out, "  Size bytes: [{}]", hex(tag.size_bytes()))?;

    writeln!(out, "\nID3v2 Header Found:")?;
    writeln!(out, "  Version: 2.{}.{}", tag.version_major(), tag.version_minor())?;
    writeln!(out, "  Flags: 0x{:02X}", tag.flags())?;

    let mut flag_names = vec![(FLAG_UNSYNCHRONISATION, "unsynchronisation"), (FLAG_EXTENDED_HEADER, "extended_header"), (FLAG_EXPERIMENTAL, "experimental")];
    if tag.version_major() == 4
    {
        flag_names.push((FLAG_FOOTER, "footer_present"));
    }
    let active: Vec<&str> = flag_names.into_iter().filter(|&(flag, _)| tag.flags() & flag != 0).map(|(_, name)| name).collect();
    if active.is_empty() == false
    {
        writeln!(out, "    Active: {}", active.join(", "))?;
    }

    let size = tag.size();
    writeln!(out, "  Tag Size: {} bytes", size)?;
    if let Some(footer) = &tag.footer_bytes
    {
        writeln!(out, "  Footer bytes: [{}]", hex(footer))?;
    }
    if size > 100_000_000
    {
        writeln!(out, "  WARNING: Extremely large tag size (> 100MB), verify file integrity")?;
    }
    else if size > 50_000_000
    {
        writeln!(out, "  WARNING: Tag size is very large (> 50MB), likely rich podcast with chapter images")?;
    }
    else if size > 10_000_000
    {
        writeln!(out, "  INFO: Large tag size (> 10MB), possibly podcast with embedded chapter content")?;
    }
    Ok(())
}

/// Writes the tag body: unsynchronisation, extended header, frames and padding
fn render_body(tag: &Id3v2Tag, body: &Id3v2TagBody, options: &DissectOptions, out: &mut dyn Write) -> Result<()>
{
    let version = tag.version_major();
    writeln!(out, "\nDissecting ID3v2.{} tag (size: {} bytes, flags: 0x{:02X})...", version, tag.size(), tag.flags())?;
    writeln!(out, "Successfully read {} bytes of tag data", tag.size())?;

    if let Some(len) = body.unsynchronised_len
    {
        writeln!(out, "  Unsynchronization detected - removing sync bytes")?;
        writeln!(out, "  After unsynchronization removal: {} bytes", len)?;
    }
    else if tag.flags() & FLAG_UNSYNCHRONISATION != 0
    {
        writeln!(out, "  Unsynchronization flag set - undone per frame")?;
    }

    writeln!(out, "\nID3v2.{} Frames:", version)?;

    if tag.flags() & FLAG_EXTENDED_HEADER != 0
    {
        writeln!(out, "Extended header flag set, parsing...")?;
        if let Some(extended_header) = &body.extended_header
        {
            writeln!(out, "  Extended header size: {} bytes", extended_header.declared_size)?;
            writeln!(out, "  Frame data starts at offset: {}", extended_header.frames_start)?;
            if extended_header.is_update == true
            {
                writeln!(out, "  Tag is an update of an earlier tag")?;
            }
            if let Some(crc) = extended_header.crc
            {
                writeln!(out, "  CRC-32: 0x{:08X}", crc)?;
            }
            if let Some(restrictions) = extended_header.restrictions
            {
                writeln!(out, "  Restrictions: 0x{:02X}", restrictions)?;
            }
            if let Some(padding_size) = extended_header.padding_size
            {
                writeln!(out, "  Declared padding: {} bytes", padding_size)?;
            }
        }
    }

    for frame in &body.frames
    {
        write!(out, "{}", FrameHeaderLine { frame, indent: "    " })?;
        render_frame(frame, options, out)?;
    }

    if let Some(offset) = body.padding_offset
    {
        writeln!(out, "  Reached padding or end of frames at position {}", offset)?;
    }
    Ok(())
}

/// Writes a frame's decoded content, followed by its raw data and embedded frames when dumps are requested
fn render_frame(frame: &Id3v2Frame, options: &DissectOptions, out: &mut dyn Write) -> Result<()>
{
    if options.show_dump == false
    {
        write!(out, "{}", Indented { content: frame, indent: "    " })?;
        return Ok(());
    }

    // With dumps, every frame shows its raw data after its content, and embedded frames show their own
    writeln!(out, "    {}", FrameTitle(frame))?;
    match &frame.content
    {
        | Some(Id3v2FrameContent::Chapter(chapter)) =>
        {
            writeln!(out, "        Element ID: \"{}\"", Printable(&chapter.element_id))?;
            writeln!(
                out,
                "        Time: {} - {} (duration: {})",
                format_timestamp(chapter.start_time),
                format_timestamp(chapter.end_time),
                format_timestamp(chapter.duration())
            )?;
            if chapter.has_byte_offsets() == true
            {
                writeln!(out, "        Byte offsets: {} - {}", chapter.start_offset, chapter.end_offset)?;
            }
            writeln!(out)?;
            render_raw_data(frame, "        ", out)?;
            render_sub_frames(&chapter.sub_frames, out)
        }
        | Some(Id3v2FrameContent::TableOfContents(toc)) =>
        {
            writeln!(out, "        Element ID: \"{}\"", Printable(&toc.element_id))?;
            if toc.top_level == true
            {
                writeln!(out, "        Flags: Top-level TOC")?;
            }
            if toc.ordered == true
            {
                writeln!(out, "        Flags: Ordered")?;
            }
            if toc.child_element_ids.is_empty() == false
            {
                let children: Vec<String> = toc.child_element_ids.iter().enumerate().map(|(i, id)| format!("[{}] \"{}\"", i + 1, Printable(id))).collect();
                writeln!(out, "        Child elements ({}): {}", toc.child_element_ids.len(), children.join(", "))?;
            }
            writeln!(out)?;
            render_raw_data(frame, "        ", out)?;
            render_sub_frames(&toc.sub_frames, out)
        }
        | Some(content) =>
        {
            write!(out, "{}", Indented { content, indent: "        " })?;
            writeln!(out)?;
            render_raw_data(frame, "        ", out)
        }
        | None => render_raw_data(frame, "        ", out)
    }
}

/// Writes a frame's data as a hexdump at `indent`; attached pictures are limited to their first bytes
///
/// Data stored unchanged in the file are shown as raw data with file offsets. Data whose unsynchronisation was undone
/// are shown as decoded data with offsets from their start.
fn render_raw_data(frame: &Id3v2Frame, indent: &str, out: &mut dyn Write) -> Result<()>
{
    let (label, base_offset) = match frame.data_offset
    {
        | Some(offset) => ("Raw data", offset),
        | None => ("Decoded data", 0)
    };
    let limit = if frame.id == "APIC"
    {
        PICTURE_DUMP_LIMIT
    }
    else
    {
        frame.data.len()
    };
    let shown = &frame.data[..frame.data.len().min(limit)];

    writeln!(out, "{}{}:", indent, label)?;
    write!(out, "{}", HexDump { data: shown, base_offset, indent })?;
    if shown.len() < frame.data.len()
    {
        writeln!(out, "{}... {} of {} bytes shown", indent, shown.len(), frame.data.len())?;
    }
    writeln!(out)?;
    Ok(())
}

/// Writes an embedded frame at `indent`: header line, frame line, decoded content and data
fn render_embedded_frame(frame: &Id3v2Frame, indent: &str, out: &mut dyn Write) -> Result<()>
{
    let content_indent = format!("{}    ", indent);
    write!(out, "{}", EmbeddedFrameHeading { frame, indent })?;
    if let Some(content) = &frame.content
    {
        write!(out, "{}", Indented { content, indent: &content_indent })?;
        writeln!(out)?;
    }
    render_raw_data(frame, &content_indent, out)
}

/// Writes the embedded frames of a CHAP or CTOC frame with their hexdumps
fn render_sub_frames(sub_frames: &[Id3v2Frame], out: &mut dyn Write) -> Result<()>
{
    if sub_frames.is_empty() == false
    {
        writeln!(out, "        Sub-frames: {} embedded frame(s)", sub_frames.len())?;
        writeln!(out)?;
        for sub_frame in sub_frames
        {
            render_embedded_frame(sub_frame, "            ", out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        diagnostic::DissectSession,
        id3v2::{frame::FrameOffset, walker::dissect_tag},
        test_fixtures::{id3_frame, id3_tag, synchsafe, write_with_failures}
    };

    /// Renders the data dump of a frame with the given data position
    fn dump(id: &str, data: Vec<u8>, data_offset: Option<u64>) -> String
    {
        let mut frame = Id3v2Frame::new(id.to_string(), [0; 4], data.len() as u32, 0, FrameOffset::File(10));
        frame.data = data;
        frame.data_offset = data_offset;
        write_with_failures(|out| render_raw_data(&frame, "  ", out))
    }

    /// Dissects `bytes` and renders the tag with `options`, every write refused in turn
    fn render(bytes: &[u8], options: &DissectOptions) -> String
    {
        let tag = dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut DissectSession::default()).unwrap().unwrap();
        write_with_failures(|out| render_tag(&tag, options, out))
    }

    /// Renders only the header of a tag with the given version, flags, size and footer
    fn header(version: u8, flags: u8, size: u32, footer_bytes: Option<[u8; 10]>) -> String
    {
        let mut header_bytes = [b'I', b'D', b'3', version, 0, flags, 0, 0, 0, 0];
        header_bytes[6..].copy_from_slice(&synchsafe(size));
        let tag = Id3v2Tag { header_bytes, footer_bytes, body: None };
        write_with_failures(|out| render_tag(&tag, &DissectOptions { show_data: false, ..DissectOptions::ALL }, out))
    }

    /// Frame data options: decoded content without dumps
    const CONTENT: DissectOptions = DissectOptions { show_header: false, show_dump: false, ..DissectOptions::ALL };
    /// Dump options: decoded content with dumps
    const DUMP: DissectOptions = DissectOptions { show_header: false, ..DissectOptions::ALL };

    #[test]
    fn test_header_flags_footer_and_size()
    {
        let footer = *b"3DI\x04\x00\xF0\x00\x00\x00\x0A";
        let expected = [
            "  Raw header bytes: [0x49, 0x44, 0x33, 0x04, 0x00, 0xF0, 0x00, 0x00, 0x00, 0x0A]\n", "  Size bytes: [0x00, 0x00, 0x00, 0x0A]\n", "\n",
            "ID3v2 Header Found:\n", "  Version: 2.4.0\n", "  Flags: 0xF0\n", "    Active: unsynchronisation, extended_header, experimental, footer_present\n",
            "  Tag Size: 10 bytes\n", "  Footer bytes: [0x33, 0x44, 0x49, 0x04, 0x00, 0xF0, 0x00, 0x00, 0x00, 0x0A]\n"
        ];
        assert_eq!(header(4, 0xF0, 10, Some(footer)), expected.concat());

        // ID3v2.3 has no footer flag, and a 10 MB tag gets no size notice
        let expected = [
            "  Raw header bytes: [0x49, 0x44, 0x33, 0x03, 0x00, 0x10, 0x04, 0x62, 0x2D, 0x00]\n", "  Size bytes: [0x04, 0x62, 0x2D, 0x00]\n", "\n",
            "ID3v2 Header Found:\n", "  Version: 2.3.0\n", "  Flags: 0x10\n", "  Tag Size: 10000000 bytes\n"
        ];
        assert_eq!(header(3, 0x10, 10_000_000, None), expected.concat());
    }

    #[test]
    fn test_header_size_notices()
    {
        let last_line = |size: u32| header(3, 0, size, None).lines().last().unwrap_or_default().to_string();
        let extreme = "  WARNING: Extremely large tag size (> 100MB), verify file integrity";
        let very_large = "  WARNING: Tag size is very large (> 50MB), likely rich podcast with chapter images";
        let large = "  INFO: Large tag size (> 10MB), possibly podcast with embedded chapter content";
        let lines: Vec<String> = [100_000_001, 100_000_000, 50_000_001, 50_000_000, 10_000_001].into_iter().map(last_line).collect();
        assert_eq!(lines, [extreme, very_large, very_large, large, large]);
    }

    #[test]
    fn test_v3_unsynchronisation_and_extended_header()
    {
        // Extended header with CRC 0x12345678 and 2 bytes of declared padding, which contains no 0xFF to unsynchronise
        let extended = [0, 0, 0, 10, 0x80, 0, 0, 0, 0, 2, 0x12, 0x34, 0x56, 0x78];
        let flags = FLAG_UNSYNCHRONISATION | FLAG_EXTENDED_HEADER;
        let expected = [
            "\n", "Dissecting ID3v2.3 tag (size: 16 bytes, flags: 0xC0)...\n", "Successfully read 16 bytes of tag data\n",
            "  Unsynchronization detected - removing sync bytes\n", "  After unsynchronization removal: 16 bytes\n", "\n", "ID3v2.3 Frames:\n",
            "Extended header flag set, parsing...\n", "  Extended header size: 10 bytes\n", "  Frame data starts at offset: 14\n", "  CRC-32: 0x12345678\n",
            "  Declared padding: 2 bytes\n", "  Reached padding or end of frames at position 0x00000018\n"
        ];
        assert_eq!(render(&id3_tag(3, flags, &[&extended[..], &[0, 0]].concat()), &CONTENT), expected.concat());
    }

    #[test]
    fn test_v4_unsynchronisation_flag_and_extended_header_fields()
    {
        // Update, CRC and restrictions
        let extended = [0, 0, 0, 15, 1, 0x70, 0, 5, 0, 0, 0, 1, 0x7F, 1, 0x84];
        let flags = FLAG_UNSYNCHRONISATION | FLAG_EXTENDED_HEADER;
        let expected = [
            "\n", "Dissecting ID3v2.4 tag (size: 27 bytes, flags: 0xC0)...\n", "Successfully read 27 bytes of tag data\n",
            "  Unsynchronization flag set - undone per frame\n", "\n", "ID3v2.4 Frames:\n", "Extended header flag set, parsing...\n",
            "  Extended header size: 15 bytes\n", "  Frame data starts at offset: 15\n", "  Tag is an update of an earlier tag\n", "  CRC-32: 0x000000FF\n",
            "  Restrictions: 0x84\n", "    Frame offset 0x00000019, ID: [0x54, 0x49, 0x54, 0x32] = \"TIT2\", Size: [0x00, 0x00, 0x00, 0x02] = 2, Flags: 0x0000\n",
            "    Frame: TIT2 (Title/songname/content description) - Size: 2 bytes\n", "        Encoding: UTF-8\n", "        Value: \"t\"\n", "\n"
        ];
        assert_eq!(render(&id3_tag(4, flags, &[&extended[..], &id3_frame(4, b"TIT2", b"\x03t")].concat()), &CONTENT), expected.concat());

        // Without set flags only the size and frame start are shown; an invalid extended header shows none
        let heading =
            ["\n", "Dissecting ID3v2.4 tag (size: 8 bytes, flags: 0x40)...\n", "Successfully read 8 bytes of tag data\n", "\n", "ID3v2.4 Frames:\n"].concat();
        let notice = "Extended header flag set, parsing...\n";
        let without_flags = [&heading, notice, "  Extended header size: 6 bytes\n", "  Frame data starts at offset: 6\n"].concat();
        let padding = "  Reached padding or end of frames at position 0x00000010\n";
        assert_eq!(render(&id3_tag(4, FLAG_EXTENDED_HEADER, &[0, 0, 0, 6, 1, 0, 0, 0]), &CONTENT), [&without_flags, padding].concat());
        assert_eq!(render(&id3_tag(4, FLAG_EXTENDED_HEADER, &[0, 0, 0, 6, 2, 0, 0, 0]), &CONTENT), [&heading, notice].concat());
    }

    #[test]
    fn test_dump_of_undecoded_frames_and_chapter_without_byte_offsets()
    {
        // A compressed frame is not decoded, at top level and inside a chapter without byte offsets
        let mut compressed = id3_frame(4, b"TIT2", &[0, 0, 0, 1, 0x78]);
        compressed[9] = 0x09;
        let chapter = [&b"c\0"[..], &[0; 8], &[0xFF; 8], &compressed].concat();
        let body = [compressed.clone(), id3_frame(4, b"CHAP", &chapter)].concat();
        let expected = [
            "\n", "Dissecting ID3v2.4 tag (size: 58 bytes, flags: 0x00)...\n", "Successfully read 58 bytes of tag data\n", "\n", "ID3v2.4 Frames:\n",
            "    Frame offset 0x0000000A, ID: [0x54, 0x49, 0x54, 0x32] = \"TIT2\", Size: [0x00, 0x00, 0x00, 0x05] = 5, Flags: 0x0009\n",
            "    Frame: TIT2 (Title/songname/content description) - Size: 5 bytes - Flags: 0x0009 (compressed, data length 1)\n", "        Raw data:\n",
            "        00000018  78                                                |x               |\n", "\n",
            "    Frame offset 0x00000019, ID: [0x43, 0x48, 0x41, 0x50] = \"CHAP\", Size: [0x00, 0x00, 0x00, 0x21] = 33, Flags: 0x0000\n",
            "    Frame: CHAP (Chapter frame) - Size: 33 bytes\n", "        Element ID: \"c\"\n",
            "        Time: 00:00:00.000 - 00:00:00.000 (duration: 00:00:00.000)\n", "\n", "        Raw data:\n",
            "        00000023  63 00 00 00 00 00 00 00  00 00 FF FF FF FF FF FF  |c...............|\n",
            "        00000033  FF FF 54 49 54 32 00 00  00 05 00 09 00 00 00 01  |..TIT2..........|\n",
            "        00000043  78                                                |x               |\n", "\n", "        Sub-frames: 1 embedded frame(s)\n", "\n",
            "            Frame offset 0x00000035, ID: [0x54, 0x49, 0x54, 0x32] = \"TIT2\", Size: [0x00, 0x00, 0x00, 0x05] = 5, Flags: 0x0009\n",
            "            Frame: TIT2 (Title/songname/content description) - Size: 5 bytes\n", "                Raw data:\n",
            "                00000043  78                                                |x               |\n", "\n"
        ];
        assert_eq!(render(&id3_tag(4, 0, &body), &DUMP), expected.concat());
    }

    #[test]
    fn test_dump_of_table_of_contents_with_children()
    {
        // Neither top-level nor ordered, two children and no embedded frames
        let expected = [
            "\n", "Dissecting ID3v2.4 tag (size: 22 bytes, flags: 0x00)...\n", "Successfully read 22 bytes of tag data\n", "\n", "ID3v2.4 Frames:\n",
            "    Frame offset 0x0000000A, ID: [0x43, 0x54, 0x4F, 0x43] = \"CTOC\", Size: [0x00, 0x00, 0x00, 0x0C] = 12, Flags: 0x0000\n",
            "    Frame: CTOC (Table of contents frame) - Size: 12 bytes\n", "        Element ID: \"toc\"\n", "        Child elements (2): [1] \"c1\", [2] \"c2\"\n",
            "\n", "        Raw data:\n", "        00000014  74 6F 63 00 00 02 63 31  00 63 32 00              |toc...c1.c2.    |\n", "\n"
        ];
        assert_eq!(render(&id3_tag(4, 0, &id3_frame(4, b"CTOC", b"toc\0\x00\x02c1\0c2\0")), &DUMP), expected.concat());
    }

    #[test]
    fn test_dump_labels_and_offsets()
    {
        let raw = dump("TIT2", b"\x03abc".to_vec(), Some(20));
        assert!(raw.starts_with("  Raw data:\n  00000014  03 61 62 63"), "{}", raw);

        let decoded = dump("TIT2", b"\x03abc".to_vec(), None);
        assert!(decoded.starts_with("  Decoded data:\n  00000000  03 61"), "{}", decoded);

        let picture = dump("APIC", vec![0xAB; 300], Some(20));
        assert!(picture.contains("  ... 128 of 300 bytes shown\n"), "{}", picture);
    }
}
