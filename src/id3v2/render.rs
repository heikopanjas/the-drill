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
mod tests
{
    use super::*;
    use crate::id3v2::frame::FrameOffset;

    /// Renders the data dump of a frame with the given data position
    fn dump(id: &str, data: Vec<u8>, data_offset: Option<u64>) -> String
    {
        let mut frame = Id3v2Frame::new(id.to_string(), [0; 4], data.len() as u32, 0, FrameOffset::File(10));
        frame.data = data;
        frame.data_offset = data_offset;
        let mut out = Vec::new();
        render_raw_data(&frame, "  ", &mut out).unwrap();
        String::from_utf8(out).unwrap()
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
