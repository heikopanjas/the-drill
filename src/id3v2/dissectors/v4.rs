use std::{fs::File, io::Read};

use anyhow::{Context, anyhow};
use owo_colors::OwoColorize;

use crate::{
    Result,
    byte_reader::ByteReader,
    cli::DissectOptions,
    id3v2::{frame::Id3v2Frame, tools::*},
    media_dissector::MediaDissector
};

/// ID3v2.4 dissector for MP3 files
pub struct Id3v24Dissector;

/// Parse an ID3v2.4 frame from raw buffer data
pub fn parse_id3v2_4_frame(buffer: &[u8], pos: usize) -> Option<Id3v2Frame>
{
    if pos + 10 > buffer.len()
    {
        return None;
    }

    let frame_id = String::from_utf8_lossy(&buffer[pos..pos + 4]).to_string();

    // Stop if we hit padding (null bytes)
    if frame_id.starts_with('\0') || !frame_id.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }

    // Check if this is a valid ID3v2.4 frame ID
    if crate::id3v2::tools::is_valid_frame_for_version(&frame_id, 4) == false
    {
        return None;
    }

    // ID3v2.4 uses synchsafe integers for frame size
    let frame_size = decode_synchsafe_int(&buffer[pos + 4..pos + 8]);
    let frame_flags = u16::from_be_bytes([buffer[pos + 8], buffer[pos + 9]]);

    if frame_size == 0 || frame_size > (buffer.len() - pos - 10) as u32
    {
        return None;
    }

    let data = buffer[pos + 10..pos + 10 + frame_size as usize].to_vec();

    let mut frame = Id3v2Frame::new_with_offset(frame_id, frame_size, frame_flags, pos, data);

    // Parse the frame content using the new typed system (ID3v2.4)
    let _ = frame.parse_content(4); // Ignore parsing errors, keep raw data

    Some(frame)
}

impl MediaDissector for Id3v24Dissector
{
    fn media_type(&self) -> &'static str
    {
        "ID3v2.4"
    }

    fn dissect_with_options(&self, file: &mut File, options: &DissectOptions) -> Result<(), Box<dyn std::error::Error>>
    {
        dissect_id3v2_4_file_with_options(file, options)
    }

    fn can_handle(&self, header: &[u8]) -> bool
    {
        // Check for ID3v2.4 specifically
        if let Some((major, _minor)) = detect_id3v2_version(header)
        {
            return major == 4;
        }

        false // Don't fall back to MPEG sync for v2.4 since v2.3 should handle that
    }

    fn name(&self) -> &'static str
    {
        "ID3v2.4 Dissector"
    }
}

/// Returns the offset of the first frame after the ID3v2.4 extended header at the start of `buffer`
///
/// The ID3v2.4 size is a synchsafe integer covering the whole extended header including the size field itself, so
/// it is at least 6 bytes: size (4), number of flag bytes (always 1), and the extended flags.
///
/// # Errors
///
/// Returns an error if the header is truncated, smaller than 6 bytes, declares a flag byte count other than 1, or
/// extends beyond the tag
fn extended_header_end(buffer: &[u8]) -> Result<usize>
{
    let mut reader = ByteReader::new(buffer);
    let size = decode_synchsafe_int(reader.bytes(4)?) as usize;
    let flag_byte_count = reader.u8()?;

    if size < 6
    {
        return Err(anyhow!("Extended header size {} is below the 6-byte minimum", size));
    }
    if flag_byte_count != 1
    {
        return Err(anyhow!("Extended header declares {} flag bytes, ID3v2.4 requires 1", flag_byte_count));
    }
    reader.skip(size - 5).with_context(|| format!("Extended header size {} exceeds the tag", size))?;

    Ok(size)
}

/// Dissect an ID3v2.4 file from the beginning with specific options
pub fn dissect_id3v2_4_file_with_options(file: &mut File, options: &DissectOptions) -> Result<(), Box<dyn std::error::Error>>
{
    // Read and parse ID3v2 header
    if let Some((major, minor, flags, size)) = read_id3v2_header(file)?
    {
        if major == 4
        {
            if options.show_header == true
            {
                println!("\nID3v2 Header Found:");
                println!("  Version: 2.{}.{}", major, minor);
                println!("  Flags: 0x{:02X}", flags);

                // Interpret header flags
                if flags != 0
                {
                    print!("    ");
                    let mut flag_parts = Vec::new();
                    if flags & 0x80 != 0
                    {
                        flag_parts.push("unsynchronisation");
                    }
                    if flags & 0x40 != 0
                    {
                        flag_parts.push("extended_header");
                    }
                    if flags & 0x20 != 0
                    {
                        flag_parts.push("experimental");
                    }
                    if flags & 0x10 != 0
                    {
                        flag_parts.push("footer_present");
                    }
                    if flag_parts.is_empty() == false
                    {
                        println!("Active: {}", flag_parts.join(", "));
                    }
                }

                println!("  Tag Size: {} bytes", size);

                if size > 100_000_000
                {
                    println!("  WARNING: Extremely large tag size (> 100MB), verify file integrity");
                }
                else if size > 50_000_000
                {
                    println!("  WARNING: Tag size is very large (> 50MB), likely rich podcast with chapter images");
                }
                else if size > 10_000_000
                {
                    println!("  INFO: Large tag size (> 10MB), possibly podcast with embedded chapter content");
                }
            }

            if size > 0
            {
                // Allow very large tags for podcast content with chapter images
                dissect_id3v2_4_with_options(file, size, flags, options)?;
            }
        }
        else if options.show_header == true
        {
            println!("  Expected ID3v2.4, found version 2.{}", major);
        }
    }
    else if options.show_header
    {
        println!("No ID3v2 header found");
    }

    Ok(())
}

pub fn dissect_id3v2_4_with_options(file: &mut File, tag_size: u32, flags: u8, options: &DissectOptions) -> Result<(), Box<dyn std::error::Error>>
{
    if options.show_data == false
    {
        // If not showing data, skip the tag data entirely
        let mut buffer = vec![0u8; tag_size as usize];
        match file.read_exact(&mut buffer)
        {
            | Ok(_) =>
            {
                // Successfully skipped tag data
            }
            | Err(e) =>
            {
                println!("{}", format!("ERROR: Failed to skip tag data: {}", e).bright_red());
                return Err(Box::new(e));
            }
        }
        return Ok(());
    }

    // Diagnostic output
    println!("\nDissecting ID3v2.4 tag (size: {} bytes, flags: 0x{:02X})...", tag_size, flags);

    let mut buffer = vec![0u8; tag_size as usize];
    match file.read_exact(&mut buffer)
    {
        | Ok(_) =>
        {
            println!("Successfully read {} bytes of tag data", tag_size);
        }
        | Err(e) =>
        {
            println!("{}", format!("ERROR: Failed to read tag data: {}", e).bright_red());
            return Err(Box::new(e));
        }
    }

    // Handle unsynchronization if flag is set
    let unsync_flag = flags & 0x80 != 0; // Bit 7
    if unsync_flag
    {
        println!("  Unsynchronization detected - removing sync bytes");
        buffer = remove_unsynchronization(&buffer);
        println!("  After unsynchronization removal: {} bytes", buffer.len());
    }

    println!("\nID3v2.4 Frames:");

    // Check for extended header
    let mut frame_start = 0;
    if flags & 0x40 != 0
    {
        // Extended header flag
        println!("Extended header flag set, parsing...");

        match extended_header_end(&buffer)
        {
            | Ok(end) =>
            {
                frame_start = end;
                println!("  Extended header size: {} bytes", end);
                println!("  Frame data starts at offset: {}", frame_start);
            }
            | Err(e) =>
            {
                println!("  {}", format!("ERROR: Invalid extended header: {:#}", e).bright_red());
                return Err(e.into());
            }
        }
    }

    let mut pos = frame_start;

    while pos + 10 <= buffer.len()
    {
        // ID3v2.4 frame header: 4 bytes ID + 4 bytes size + 2 bytes flags
        let frame_id_bytes = &buffer[pos..pos + 4];
        let frame_id = std::str::from_utf8(frame_id_bytes).unwrap_or("????");

        // Stop if we hit padding (null bytes)
        if frame_id.starts_with('\0') || !frame_id.chars().all(|c| c.is_ascii_alphanumeric())
        {
            println!("  Reached padding or end of frames at position 0x{:08X}", pos);
            break;
        }

        // ID3v2.4 uses synchsafe integers for frame size
        let frame_size = decode_synchsafe_int(&buffer[pos + 4..pos + 8]);
        let frame_flags = u16::from_be_bytes([buffer[pos + 8], buffer[pos + 9]]);

        // Check if this is a valid ID3v2.4 frame ID
        if is_valid_frame_for_version(frame_id, 4) == false
        {
            // Create a temporary frame for header display even though it's invalid
            let temp_frame = crate::id3v2::frame::Id3v2Frame::new_with_offset(frame_id.to_string(), frame_size, frame_flags, pos, Vec::new());

            // Use the unified frame header display function
            crate::id3v2::tools::display_frame_header(&mut std::io::stdout(), &temp_frame, "    ")?;

            println!("    {}", format!("ERROR: '{}' is not a valid ID3v2.4 frame ID (may be from ID3v2.3 or other version)", frame_id).bright_red());
            println!();

            // Skip the entire frame (header + data) instead of just 1 byte
            if frame_size > 0 && frame_size <= (buffer.len() - pos - 10) as u32
            {
                pos += 10 + frame_size as usize;
            }
            else
            {
                println!("    {}", format!("ERROR: Invalid frame size {}, falling back to 1-byte skip", frame_size).bright_red());
                pos += 1;
            }
            continue;
        }

        // Sanity check frame size

        // Sanity check frame size
        if frame_size == 0
        {
            println!("  Frame '{}' has zero size, skipping", frame_id);
            pos += 10;
            continue;
        }

        if frame_size > (buffer.len() - pos - 10) as u32
        {
            println!("  Frame '{}' size ({} bytes) exceeds remaining buffer, stopping", frame_id, frame_size);
            break;
        }

        // Create a temporary frame for header display (before full parsing)
        let temp_frame = crate::id3v2::frame::Id3v2Frame::new_with_offset(
            frame_id.to_string(),
            frame_size,
            frame_flags,
            pos,
            Vec::new() // Empty data for header display only
        );

        // Use the unified frame header display function
        crate::id3v2::tools::display_frame_header(&mut std::io::stdout(), &temp_frame, "    ")?;

        // Parse the frame using the new typed system
        match parse_id3v2_4_frame(&buffer, pos)
        {
            | Some(frame) =>
            {
                // Display frame content differently based on dump flag
                if options.show_dump == true
                {
                    // For frames with embedded content, handle display manually
                    if let Some(content) = &frame.content
                    {
                        match content
                        {
                            | crate::id3v2::frame::Id3v2FrameContent::Chapter(chapter_frame) =>
                            {
                                // Display chapter info
                                println!("    Element ID: \"{}\"", chapter_frame.element_id);
                                let start_formatted = crate::id3v2::frames::chapter::format_timestamp(chapter_frame.start_time);
                                let end_formatted = crate::id3v2::frames::chapter::format_timestamp(chapter_frame.end_time);
                                let duration_formatted = crate::id3v2::frames::chapter::format_timestamp(chapter_frame.duration());
                                println!("    Time: {} - {} (duration: {})", start_formatted, end_formatted, duration_formatted);
                                if chapter_frame.has_byte_offsets() == true
                                {
                                    println!("    Byte offsets: {} - {}", chapter_frame.start_offset, chapter_frame.end_offset);
                                }

                                // Show main frame raw data first
                                println!("    Raw data:");
                                let hexdump = crate::hexdump::format_hexdump(&frame.data, 0);
                                for line in hexdump.lines()
                                {
                                    println!("    {}", line);
                                }
                                println!();

                                if chapter_frame.sub_frames.is_empty() == false
                                {
                                    println!("    Sub-frames: {} embedded frame(s)", chapter_frame.sub_frames.len());
                                    println!();

                                    for sub_frame in &chapter_frame.sub_frames
                                    {
                                        // Display embedded frame with hexdump (includes trailing newline)
                                        print!("{}", crate::id3v2::frames::chapter::display_embedded_frame_with_dump(sub_frame, "        "));
                                    }
                                }
                            }
                            | crate::id3v2::frame::Id3v2FrameContent::TableOfContents(toc_frame) =>
                            {
                                // Display TOC info
                                println!("    Element ID: \"{}\"", toc_frame.element_id);
                                if toc_frame.top_level == true
                                {
                                    println!("    Flags: Top-level TOC");
                                }
                                if toc_frame.ordered == true
                                {
                                    println!("    Flags: Ordered");
                                }

                                if toc_frame.child_element_ids.is_empty() == false
                                {
                                    print!("    Child elements ({}): ", toc_frame.child_element_ids.len());
                                    for (i, child_id) in toc_frame.child_element_ids.iter().enumerate()
                                    {
                                        print!("[{}] \"{}\"", i + 1, child_id);
                                        if i < toc_frame.child_element_ids.len() - 1
                                        {
                                            print!(", ");
                                        }
                                    }
                                    println!();
                                }

                                // Show main frame raw data first
                                println!("    Raw data:");
                                let hexdump = crate::hexdump::format_hexdump(&frame.data, 0);
                                for line in hexdump.lines()
                                {
                                    println!("    {}", line);
                                }
                                println!();

                                if toc_frame.sub_frames.is_empty() == false
                                {
                                    println!("    Sub-frames: {} embedded frame(s)", toc_frame.sub_frames.len());
                                    println!();

                                    for sub_frame in &toc_frame.sub_frames
                                    {
                                        // Display embedded frame with hexdump (includes trailing newline)
                                        print!("{}", crate::id3v2::frames::chapter::display_embedded_frame_with_dump(sub_frame, "        "));
                                    }
                                }
                            }
                            | _ =>
                            {
                                // Standard frame display
                                print!("    {}", frame);

                                println!("    Raw data:");
                                // Limit hexdump for APIC frames (cover art) to 128 bytes
                                let hexdump = if frame.id == "APIC"
                                {
                                    crate::hexdump::format_hexdump_limited(&frame.data, 0, Some(128))
                                }
                                else
                                {
                                    crate::hexdump::format_hexdump(&frame.data, 0)
                                };
                                for line in hexdump.lines()
                                {
                                    println!("    {}", line);
                                }
                                println!();
                            }
                        }
                    }
                    else
                    {
                        // No parsed content, show standard display
                        print!("    {}", frame);

                        println!("    Raw data:");
                        // Limit hexdump for APIC frames (cover art) to 128 bytes
                        let hexdump = if frame.id == "APIC"
                        {
                            crate::hexdump::format_hexdump_limited(&frame.data, 0, Some(128))
                        }
                        else
                        {
                            crate::hexdump::format_hexdump(&frame.data, 0)
                        };
                        for line in hexdump.lines()
                        {
                            println!("    {}", line);
                        }
                        println!();
                    }
                }
                else
                {
                    // No dump flag, use standard Display
                    print!("    {}", frame);
                }
            }
            | None =>
            {
                println!("        WARNING: Failed to parse frame, showing raw info");

                let preview_len = std::cmp::min(20, frame_size as usize);
                let preview_data = &buffer[pos + 10..pos + 10 + preview_len];
                print!("          Raw data preview: ");
                for byte in preview_data
                {
                    print!("{:02X} ", byte);
                }
                println!();
            }
        }

        // Move to next frame
        pos += 10 + frame_size as usize;
    }

    Ok(())
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_extended_header_size_includes_itself()
    {
        // Review probe id3-ext: a 6-byte extended header is followed directly by TIT2
        let buffer = [0x00, 0x00, 0x00, 0x06, 0x01, 0x00, b'T', b'I', b'T', b'2'];
        assert_eq!(extended_header_end(&buffer).unwrap(), 6);
    }

    #[test]
    fn test_extended_header_size_is_synchsafe()
    {
        let mut buffer = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        buffer.resize(128, 0);
        assert_eq!(extended_header_end(&buffer).unwrap(), 128);
    }

    #[test]
    fn test_extended_header_invalid_layouts_error()
    {
        let valid = [0x00, 0x00, 0x00, 0x06, 0x01, 0x00];
        for len in 0..5
        {
            assert!(extended_header_end(&valid[..len]).is_err(), "length {} must be rejected", len);
        }
        assert!(extended_header_end(&valid[..5]).is_err());
        assert!(extended_header_end(&[0x00, 0x00, 0x00, 0x05, 0x01, 0x00]).is_err());
        assert!(extended_header_end(&[0x00, 0x00, 0x00, 0x06, 0x02, 0x00]).is_err());
        assert!(extended_header_end(&[0x00, 0x00, 0x00, 0x07, 0x01, 0x00]).is_err());
    }

    #[test]
    fn test_parse_frame_after_extended_header()
    {
        let mut buffer = vec![0x00, 0x00, 0x00, 0x06, 0x01, 0x00];
        buffer.extend(b"TIT2");
        buffer.extend([0x00, 0x00, 0x00, 0x06, 0x00, 0x00]);
        buffer.extend(b"\x03hello");

        let frame = parse_id3v2_4_frame(&buffer, extended_header_end(&buffer).unwrap()).unwrap();
        assert_eq!(frame.id, "TIT2");
        assert_eq!(frame.get_text(), Some("hello"));
    }
}
