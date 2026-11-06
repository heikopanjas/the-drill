//! Version-aware walk over an ID3v2.3/2.4 tag: header, extended header and frames

use anyhow::{Context, anyhow};

use crate::{
    Result,
    byte_reader::ByteReader,
    cli::DissectOptions,
    diagnostic::{DiagnosticKind, DissectSession},
    id3v2::{
        frame::{FrameContext, Id3v2Frame},
        tag::{ExtendedHeader, FLAG_EXTENDED_HEADER, FLAG_UNSYNCHRONISATION, FrameEntry, Id3v2Tag, Id3v2TagBody},
        tools::{check_tag_fits, decode_synchsafe_int, is_valid_frame_for_version, read_id3v2_header, remove_unsynchronization}
    },
    media_dissector::{ReadSeek, source_len}
};

/// Size of an ID3v2.3/2.4 frame header
const FRAME_HEADER_SIZE: usize = 10;

/// Dissects the ID3v2 tag at the start of `source`
///
/// Returns `None` when the source does not start with an ID3v2 tag. The tag body is read only when data output is
/// requested. Problems inside the tag are recorded in `session`, and the walk continues wherever the following
/// structure can still be located.
///
/// # Errors
///
/// Returns an error if reading the source fails
pub fn dissect_tag(source: &mut dyn ReadSeek, options: &DissectOptions, session: &mut DissectSession) -> Result<Option<Id3v2Tag>>
{
    let Some(header_bytes) = read_id3v2_header(source)?
    else
    {
        return Ok(None);
    };
    let mut tag = Id3v2Tag { header_bytes, body: None };

    check_size_bytes(&tag, session);
    let size = tag.size();
    if let Err(error) = check_tag_fits(source_len(source)?, size)
    {
        session.report.push(DiagnosticKind::Malformed, "tag header", 0, error);
    }
    else if options.show_data == true && size > 0
    {
        let mut buffer = vec![0u8; size as usize];
        source.read_exact(&mut buffer).context("Failed to read the tag body")?;
        tag.body = Some(walk_body(buffer, tag.version_major(), tag.flags(), session));
    }

    Ok(Some(tag))
}

/// Records a diagnostic if any tag size byte has its most significant bit set, which synchsafe integers forbid
fn check_size_bytes(tag: &Id3v2Tag, session: &mut DissectSession)
{
    let invalid: Vec<String> =
        tag.size_bytes().iter().enumerate().filter(|&(_, byte)| byte & 0x80 != 0).map(|(index, byte)| format!("{} (0x{:02X})", index, byte)).collect();
    if invalid.is_empty() == false
    {
        let message = format!("Size byte(s) {} violate the synchsafe format (MSB set); the size is decoded from the low 7 bits", invalid.join(", "));
        session.report.push(DiagnosticKind::Malformed, "tag header", 0, message);
    }
}

/// Walks the tag body: undoes tag-level unsynchronisation, locates the extended header and walks the frames
fn walk_body(mut buffer: Vec<u8>, version_major: u8, flags: u8, session: &mut DissectSession) -> Id3v2TagBody
{
    let unsynchronised_len = if flags & FLAG_UNSYNCHRONISATION != 0
    {
        buffer = remove_unsynchronization(&buffer);
        Some(buffer.len())
    }
    else
    {
        None
    };
    let mut body = Id3v2TagBody { unsynchronised_len, extended_header: None, frames: Vec::new(), padding_offset: None };

    if flags & FLAG_EXTENDED_HEADER == 0
    {
        walk_frames(&buffer, 0, version_major, session, &mut body);
    }
    else
    {
        // Without a valid extended header the start of the first frame is unknown, so no frames are walked
        match extended_header(&buffer, version_major)
        {
            | Ok(extended_header) =>
            {
                body.extended_header = Some(extended_header);
                walk_frames(&buffer, extended_header.frames_start, version_major, session, &mut body);
            }
            | Err(error) => session.report.push(DiagnosticKind::Malformed, "extended header", 0, error)
        }
    }

    body
}

/// Locates the extended header at the start of `buffer`
///
/// ID3v2.3 declares a big-endian size that excludes the 4-byte size field and is at least 6 bytes: extended flags
/// (2) and the padding size (4), plus 4 with a CRC. ID3v2.4 declares a synchsafe size covering the whole extended
/// header, at least 6 bytes: size (4), number of flag bytes (always 1), and the extended flags.
///
/// # Errors
///
/// Returns an error if the header is truncated, smaller than 6 bytes, declares an ID3v2.4 flag byte count other than
/// 1, or extends beyond the tag
fn extended_header(buffer: &[u8], version_major: u8) -> Result<ExtendedHeader>
{
    let mut reader = ByteReader::new(buffer);
    let size_field = reader.array::<4>()?;
    let (declared_size, frames_start) = if version_major == 4
    {
        let size = decode_synchsafe_int(&size_field) as usize;
        (size, size)
    }
    else
    {
        let size = u32::from_be_bytes(size_field) as usize;
        (size, size.saturating_add(4))
    };

    if declared_size < 6
    {
        return Err(anyhow!("Extended header size {} is below the 6-byte minimum", declared_size));
    }
    if version_major == 4
    {
        let flag_byte_count = reader.u8()?;
        if flag_byte_count != 1
        {
            return Err(anyhow!("Extended header declares {} flag bytes, ID3v2.4 requires 1", flag_byte_count));
        }
    }
    if frames_start > buffer.len()
    {
        return Err(anyhow!("Extended header size {} exceeds the {}-byte tag", declared_size, buffer.len()));
    }

    Ok(ExtendedHeader { declared_size, frames_start })
}

/// Walks the frame list of `buffer` from `start`, recording frames, padding and frame-level diagnostics in `body`
fn walk_frames(buffer: &[u8], start: usize, version_major: u8, session: &mut DissectSession, body: &mut Id3v2TagBody)
{
    let mut pos = start;

    while pos + FRAME_HEADER_SIZE <= buffer.len()
    {
        let id_bytes = &buffer[pos..pos + 4];
        let size_bytes = &buffer[pos + 4..pos + 8];
        let size = if version_major == 4
        {
            decode_synchsafe_int(size_bytes)
        }
        else
        {
            u32::from_be_bytes([size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]])
        };
        let flags = u16::from_be_bytes([buffer[pos + 8], buffer[pos + 9]]);
        let remaining = buffer.len() - pos - FRAME_HEADER_SIZE;
        let id = String::from_utf8_lossy(id_bytes).into_owned();
        let fits = size > 0 && size as usize <= remaining;

        // Padding is zero-filled; any other non-alphanumeric ID also cannot start a frame
        if id_bytes.iter().all(u8::is_ascii_alphanumeric) == false
        {
            body.padding_offset = Some(pos);
            break;
        }
        else if is_valid_frame_for_version(&id, version_major) == false
        {
            let other_version = if version_major == 4
            {
                3
            }
            else
            {
                4
            };
            let message = format!("'{}' is not a valid ID3v2.{} frame ID (may be from ID3v2.{} or other version)", id, version_major, other_version);
            session.report.push(DiagnosticKind::Unsupported, &id, pos as u64, message);
            if fits == false
            {
                session.report.push(DiagnosticKind::Malformed, &id, pos as u64, format!("Invalid frame size {}, resuming the scan one byte later", size));
            }
            body.frames.push(FrameEntry::Undefined(Id3v2Frame::new_with_offset(id, size, flags, pos, Vec::new())));
            pos += if fits == true
            {
                FRAME_HEADER_SIZE + size as usize
            }
            else
            {
                1
            };
        }
        else if size == 0
        {
            session.report.push(DiagnosticKind::Malformed, &id, pos as u64, "Frame has zero size and is skipped");
            pos += FRAME_HEADER_SIZE;
        }
        else if fits == false
        {
            let message = format!("Frame size {} exceeds the {} bytes remaining in the tag; the frame list ends here", size, remaining);
            session.report.push(DiagnosticKind::Malformed, &id, pos as u64, message);
            break;
        }
        else
        {
            body.frames.push(FrameEntry::Frame(read_frame(buffer, pos, id, size, flags, version_major, session)));
            pos += FRAME_HEADER_SIZE + size as usize;
        }
    }
}

/// Reads the frame at `pos` and decodes its content, recording a malformed diagnostic if decoding fails
fn read_frame(buffer: &[u8], pos: usize, id: String, size: u32, flags: u16, version_major: u8, session: &mut DissectSession) -> Id3v2Frame
{
    let data = buffer[pos + FRAME_HEADER_SIZE..pos + FRAME_HEADER_SIZE + size as usize].to_vec();
    let mut frame = Id3v2Frame::new_with_offset(id, size, flags, pos, data);

    let mut context = FrameContext::new(version_major, &frame, session);
    if let Err(error) = frame.parse_content(&mut context)
    {
        context.session.report.push(DiagnosticKind::Malformed, &context.path, pos as u64, error);
    }
    frame
}

#[cfg(test)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        id3v2::frame::Id3v2FrameContent,
        test_fixtures::{id3_frame, id3_tag}
    };

    /// Dissects `bytes` with every output section enabled and returns the tag and session
    fn dissect(bytes: &[u8]) -> (Id3v2Tag, DissectSession)
    {
        let mut session = DissectSession::default();
        let tag = dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut session).unwrap().unwrap();
        (tag, session)
    }

    /// Returns the decoded frames of a dissected tag
    fn frames(tag: &Id3v2Tag) -> Vec<&Id3v2Frame>
    {
        tag.body
            .iter()
            .flat_map(|body| &body.frames)
            .filter_map(|entry| match entry
            {
                | FrameEntry::Frame(frame) => Some(frame),
                | FrameEntry::Undefined(_) => None
            })
            .collect()
    }

    /// Returns the kinds and paths of all diagnostics
    fn diagnostics(session: &DissectSession) -> Vec<(DiagnosticKind, &str)>
    {
        session.report.diagnostics().iter().map(|d| (d.kind, d.path.as_str())).collect()
    }

    #[test]
    fn test_v4_extended_header_size_includes_itself()
    {
        // Review probe id3-ext: a 6-byte extended header is followed directly by TIT2
        let body = [&[0x00, 0x00, 0x00, 0x06, 0x01, 0x00][..], &id3_frame(4, b"TIT2", b"\x03hello")].concat();
        let (tag, session) = dissect(&id3_tag(4, FLAG_EXTENDED_HEADER, &body));

        assert_eq!(tag.body.as_ref().unwrap().extended_header, Some(ExtendedHeader { declared_size: 6, frames_start: 6 }));
        assert_eq!(frames(&tag)[0].get_text(), Some("hello"));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_v4_extended_header_size_is_synchsafe()
    {
        let mut buffer = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        buffer.resize(128, 0);
        assert_eq!(extended_header(&buffer, 4).unwrap().frames_start, 128);
    }

    #[test]
    fn test_v3_extended_header_size_excludes_itself()
    {
        let without_crc = [0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert_eq!(extended_header(&without_crc, 3).unwrap(), ExtendedHeader { declared_size: 6, frames_start: 10 });

        let mut with_crc = vec![0x00, 0x00, 0x00, 0x0A, 0x80, 0x00];
        with_crc.resize(14, 0);
        assert_eq!(extended_header(&with_crc, 3).unwrap().frames_start, 14);
    }

    #[test]
    fn test_extended_header_invalid_layouts_error()
    {
        let valid_v4 = [0x00, 0x00, 0x00, 0x06, 0x01, 0x00];
        for len in 0..6
        {
            assert!(extended_header(&valid_v4[..len], 4).is_err(), "v4 length {} must be rejected", len);
        }
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x05, 0x01, 0x00], 4).is_err());
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x06, 0x02, 0x00], 4).is_err());
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x07, 0x01, 0x00], 4).is_err());

        for len in 0..4
        {
            assert!(extended_header(&[0x00, 0x00, 0x00, 0x06][..len], 3).is_err(), "v3 length {} must be rejected", len);
        }
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x05, 0, 0, 0, 0, 0], 3).is_err());
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x06, 0, 0, 0, 0, 0], 3).is_err());
        assert!(extended_header(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0], 3).is_err());
    }

    #[test]
    fn test_invalid_extended_header_is_malformed_and_stops_frames()
    {
        let body = [&[0x00, 0x00, 0x00, 0x05, 0x01, 0x00][..], &id3_frame(4, b"TIT2", b"\x03hello")].concat();
        let (tag, session) = dissect(&id3_tag(4, FLAG_EXTENDED_HEADER, &body));

        assert!(frames(&tag).is_empty());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "extended header")]);
    }

    #[test]
    fn test_undecodable_frame_is_kept_and_reported_between_good_siblings()
    {
        // Encoding byte 9 does not exist, so the middle TIT2 cannot be decoded
        let body = [id3_frame(4, b"TIT2", b"\x03one"), id3_frame(4, b"TALB", b"\x09bad"), id3_frame(4, b"TPE1", b"\x03three")].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));

        let decoded: Vec<Option<&str>> = frames(&tag).iter().map(|frame| frame.get_text()).collect();
        assert_eq!(decoded, [Some("one"), None, Some("three")]);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "TALB")]);
        assert_eq!(session.report.diagnostics()[0].offset, 14);
    }

    #[test]
    fn test_frame_defined_only_in_other_version_is_unsupported()
    {
        let body = [id3_frame(4, b"TYER", b"\x032026"), id3_frame(4, b"TIT2", b"\x03title")].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));

        assert!(matches!(tag.body.as_ref().unwrap().frames[0], FrameEntry::Undefined(_)));
        assert_eq!(frames(&tag)[0].get_text(), Some("title"));
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Unsupported, "TYER")]);
        assert!(session.report.has_malformed() == false);
    }

    #[test]
    fn test_zero_size_and_oversized_frames_are_malformed()
    {
        let mut body = id3_frame(4, b"TIT2", b"");
        body.extend(id3_frame(4, b"TALB", b"\x03album"));
        let mut oversized = id3_frame(4, b"TPE1", b"\x03x");
        oversized[7] = 0x7F;
        body.extend(oversized);
        let (tag, session) = dissect(&id3_tag(4, 0, &body));

        assert_eq!(frames(&tag).len(), 1);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "TIT2"), (DiagnosticKind::Malformed, "TPE1")]);
    }

    #[test]
    fn test_padding_ends_frame_list()
    {
        let body = [id3_frame(3, b"TIT2", b"\x00title"), vec![0; 20]].concat();
        let (tag, session) = dissect(&id3_tag(3, 0, &body));

        assert_eq!(tag.body.as_ref().unwrap().padding_offset, Some(16));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_invalid_synchsafe_size_byte_is_malformed()
    {
        let mut bytes = id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03title"));
        bytes[9] |= 0x80;
        let mut session = DissectSession::default();
        dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut session).unwrap();

        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "tag header")]);
    }

    #[test]
    fn test_tag_larger_than_file_is_malformed_without_body()
    {
        let mut bytes = id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03title"));
        bytes.truncate(15);
        let mut session = DissectSession::default();
        let tag = dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut session).unwrap().unwrap();

        assert!(tag.body.is_none());
        assert!(session.report.has_malformed());
    }

    #[test]
    fn test_header_only_does_not_read_body()
    {
        let mut session = DissectSession::default();
        let options = DissectOptions { show_data: false, ..DissectOptions::ALL };
        let tag = dissect_tag(&mut Cursor::new(id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03t"))), &options, &mut session).unwrap().unwrap();
        assert!(tag.body.is_none());
    }

    #[test]
    fn test_source_without_tag_returns_none()
    {
        let mut session = DissectSession::default();
        assert!(dissect_tag(&mut Cursor::new(vec![0xFF, 0xFB, 0x90, 0x00]), &DissectOptions::ALL, &mut session).unwrap().is_none());
    }

    #[test]
    fn test_embedded_frame_failure_is_reported_with_path()
    {
        let chapter = id3_frame(4, b"CHAP", &crate::test_fixtures::chap_payload(&id3_frame(4, b"TIT2", b"\x09bad")));
        let (tag, session) = dissect(&id3_tag(4, 0, &chapter));

        assert!(matches!(frames(&tag)[0].content, Some(Id3v2FrameContent::Chapter(_))));
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "CHAP/TIT2")]);
    }
}
