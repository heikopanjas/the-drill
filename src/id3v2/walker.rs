//! Version-aware walk over an ID3v2.3/2.4 tag: header, extended header, frames and footer

use std::io::SeekFrom;

use anyhow::{Context, anyhow};

use crate::{
    Result,
    byte_reader::ByteReader,
    cli::DissectOptions,
    diagnostic::{DiagnosticKind, DissectSession, child_path},
    id3v2::{
        frame::{FrameContext, FrameOffset, Id3v2Frame},
        frame_format::FrameFormat,
        tag::{ExtendedHeader, FLAG_EXTENDED_HEADER, FLAG_UNSYNCHRONISATION, Id3v2Tag, Id3v2TagBody, TAG_HEADER_SIZE},
        tools::{
            FrameIdStatus, check_tag_fits, decode_synchsafe_int, decode_synchsafe_masked, frame_id_status, is_frame_id, read_id3v2_header, remove_unsynchronization
        }
    },
    media_dissector::{ReadSeek, source_len}
};

/// Size of an ID3v2.3/2.4 frame header
const FRAME_HEADER_SIZE: usize = 10;

/// Identifier of the ID3v2.4 footer, the reverse of the header's `ID3`
const FOOTER_IDENTIFIER: &[u8; 3] = b"3DI";

/// Dissects the ID3v2 tag at the start of `source`
///
/// Returns `None` when the source does not start with an ID3v2 tag. The footer is validated whenever it is present; the
/// tag body is read only when data output is requested. Problems inside the tag are recorded in `session`, and the walk
/// continues wherever the following structure can still be located.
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
    let mut tag = Id3v2Tag { header_bytes, footer_bytes: None, body: None };

    check_size_bytes(&tag, session);
    let size = tag.size();
    let footer_len = if tag.has_footer() == true
    {
        TAG_HEADER_SIZE as u32
    }
    else
    {
        0
    };

    if let Err(error) = check_tag_fits(source_len(source)?, size.saturating_add(footer_len))
    {
        session.report.push(DiagnosticKind::Malformed, "tag header", 0, error);
    }
    else
    {
        if tag.has_footer() == true
        {
            let mut footer = [0u8; TAG_HEADER_SIZE];
            source.seek(SeekFrom::Start(TAG_HEADER_SIZE as u64 + u64::from(size)))?;
            source.read_exact(&mut footer).context("Failed to read the tag footer")?;
            check_footer(&tag, &footer, session);
            tag.footer_bytes = Some(footer);
        }
        if options.show_data == true && size > 0
        {
            let mut buffer = vec![0u8; size as usize];
            source.seek(SeekFrom::Start(TAG_HEADER_SIZE as u64))?;
            source.read_exact(&mut buffer).context("Failed to read the tag body")?;
            tag.body = Some(walk_body(buffer, &tag, session));
        }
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

/// Records a diagnostic if the footer is not `3DI` followed by the version, flags and size of the header
fn check_footer(tag: &Id3v2Tag, footer: &[u8; TAG_HEADER_SIZE], session: &mut DissectSession)
{
    let offset = TAG_HEADER_SIZE as u64 + u64::from(tag.size());
    if footer[..3] != FOOTER_IDENTIFIER[..]
    {
        session.report.push(DiagnosticKind::Malformed, "tag footer", offset, format!("footer identifier is {:02X?} instead of '3DI'", &footer[..3]));
    }
    else if footer[3..] != tag.header_bytes[3..]
    {
        session.report.push(DiagnosticKind::Malformed, "tag footer", offset, "footer version, flags or size differ from the tag header");
    }
}

/// Walks the tag body: undoes ID3v2.3 tag-level unsynchronisation, locates the extended header and walks the frames
///
/// ID3v2.4 frame sizes count the unsynchronised bytes on disk, so its tag-level flag is applied per frame instead.
fn walk_body(mut buffer: Vec<u8>, tag: &Id3v2Tag, session: &mut DissectSession) -> Id3v2TagBody
{
    let version_major = tag.version_major();
    let unsynchronised = tag.flags() & FLAG_UNSYNCHRONISATION != 0;
    let mut removed = Vec::new();
    let unsynchronised_len = if unsynchronised == true && version_major != 4
    {
        (buffer, removed) = remove_unsynchronization(&buffer);
        Some(buffer.len())
    }
    else
    {
        None
    };
    let origin = if unsynchronised_len.is_some() == true
    {
        Origin::Unsynchronised { start: TAG_HEADER_SIZE as u64, removed: &removed }
    }
    else
    {
        Origin::File(TAG_HEADER_SIZE as u64)
    };
    let mut body = Id3v2TagBody { unsynchronised_len, extended_header: None, frames: Vec::new(), padding_offset: None, padding_len: 0 };

    let frames_start = if tag.flags() & FLAG_EXTENDED_HEADER == 0
    {
        Some(0)
    }
    else
    {
        // Without a valid extended header the start of the first frame is unknown, so no frames are walked
        let mut problems = Vec::new();
        let result = extended_header(&buffer, version_major, &mut problems);
        for problem in problems
        {
            session.report.push(DiagnosticKind::Malformed, "extended header", TAG_HEADER_SIZE as u64, problem);
        }
        match result
        {
            | Ok(extended_header) =>
            {
                body.extended_header = Some(extended_header);
                Some(extended_header.frames_start)
            }
            | Err(error) =>
            {
                session.report.push(DiagnosticKind::Malformed, "extended header", TAG_HEADER_SIZE as u64, error);
                None
            }
        }
    };

    if let Some(start) = frames_start
    {
        let scope = FrameListScope { version_major, tag_unsynchronised: unsynchronised == true && version_major == 4, parent_path: "", depth: 0, origin };
        let list = walk_frame_list(&buffer, start, &scope, session);
        body.frames = list.frames;
        body.padding_offset = list.padding_offset.map(|position| origin.locate(position));
        body.padding_len = list.padding_offset.map_or(0, |position| buffer.len() - position);
        check_padding(&body, tag, session);
    }
    body
}

/// Records diagnostics for padding that a footer forbids or that differs from the ID3v2.3 declared padding size
fn check_padding(body: &Id3v2TagBody, tag: &Id3v2Tag, session: &mut DissectSession)
{
    if let Some(offset) = body.padding_offset &&
        tag.has_footer() == true
    {
        session.report.push(DiagnosticKind::Malformed, "padding", offset.value(), "a tag with a footer must not contain padding");
    }
    if let Some(declared) = body.extended_header.and_then(|extended_header| extended_header.padding_size) &&
        declared as usize != body.padding_len
    {
        let message = format!("declared padding size is {}, but the tag has {} padding bytes", declared, body.padding_len);
        session.report.push(DiagnosticKind::Malformed, "extended header", TAG_HEADER_SIZE as u64, message);
    }
}

/// Decodes the extended header at the start of `buffer`
///
/// ID3v2.3 declares a big-endian size that excludes the size field: 6 bytes with extended flags and padding size, 10 with
/// a CRC. ID3v2.4 declares a synchsafe size covering the whole extended header, then one flag byte, then length-prefixed
/// data for the update, CRC and restrictions flags in that order. Undefined flags, data lengths that differ from the
/// specification, and sizes that disagree with the contents are recorded in `problems`.
///
/// # Errors
///
/// Returns an error if the header is truncated, its size is below 6 bytes or not synchsafe, it declares an ID3v2.4 flag
/// byte count other than 1, or it extends beyond the tag
fn extended_header(buffer: &[u8], version_major: u8, problems: &mut Vec<String>) -> Result<ExtendedHeader>
{
    let mut reader = ByteReader::new(buffer);
    let size_field = reader.array::<4>()?;
    let (declared_size, frames_start) = if version_major == 4
    {
        let size = decode_synchsafe_int(&size_field).context("Extended header size")? as usize;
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

    let mut header = ExtendedHeader { declared_size, frames_start, is_update: false, crc: None, restrictions: None, padding_size: None };
    if version_major == 4
    {
        let [flag_byte_count, flags] = fixed_fields::<2>(&mut reader, &header, buffer.len())?;
        read_v4_extended_flags(flag_byte_count, flags, &mut reader, &mut header, problems)?;
        let consumed = buffer.len() - reader.remaining();
        if consumed != declared_size
        {
            problems.push(format!("extended header contents take {} bytes, but its size is {}", consumed, declared_size));
        }
    }
    else
    {
        let [flags_high, flags_low, padding_size @ ..] = fixed_fields::<6>(&mut reader, &header, buffer.len())?;
        let flags = u16::from_be_bytes([flags_high, flags_low]);
        if flags & 0x7FFF != 0
        {
            problems.push(format!("undefined extended header flags 0x{:04X} are set", flags & 0x7FFF));
        }
        header.padding_size = Some(u32::from_be_bytes(padding_size));
        header.crc = if flags & 0x8000 != 0
        {
            Some(reader.u32()?)
        }
        else
        {
            None
        };
        let expected = if header.crc.is_some() == true
        {
            10
        }
        else
        {
            6
        };
        if declared_size != expected
        {
            problems.push(format!("extended header size is {}, but its flags require {}", declared_size, expected));
        }
    }
    Ok(header)
}

/// Reads the `N` bytes after the size field of `header`, which every extended header of its version contains
///
/// Reading them is part of checking that the extended header lies within the tag: a tag that ends within these bytes also
/// ends within the extended header, whose declared size covers them.
///
/// # Errors
///
/// Returns an error if the extended header extends beyond the `tag_len`-byte tag
fn fixed_fields<const N: usize>(reader: &mut ByteReader, header: &ExtendedHeader, tag_len: usize) -> Result<[u8; N]>
{
    match (reader.array::<N>(), header.frames_start <= tag_len)
    {
        | (Ok(fields), true) => Ok(fields),
        | _ => Err(anyhow!("Extended header size {} exceeds the {}-byte tag", header.declared_size, tag_len))
    }
}

/// Checks the ID3v2.4 flag byte count and reads the per-flag data of `flags` into `header`
fn read_v4_extended_flags(flag_byte_count: u8, flags: u8, reader: &mut ByteReader, header: &mut ExtendedHeader, problems: &mut Vec<String>) -> Result<()>
{
    if flag_byte_count != 1
    {
        return Err(anyhow!("Extended header declares {} flag bytes, ID3v2.4 requires 1", flag_byte_count));
    }
    if flags & 0x8F != 0
    {
        problems.push(format!("undefined extended header flags 0x{:02X} are set", flags & 0x8F));
    }

    // Each set flag carries a length byte and its data, in flag order: update (0), CRC (5), restrictions (1)
    for (flag, expected_len) in [(0x40u8, 0usize), (0x20, 5), (0x10, 1)].into_iter().filter(|&(flag, _)| flags & flag != 0)
    {
        let len = usize::from(reader.u8()?);
        let data = reader.bytes(len)?;
        if len != expected_len
        {
            problems.push(format!("extended header flag 0x{:02X} carries {} data bytes instead of {}", flag, len, expected_len));
        }
        else if flag == 0x40
        {
            header.is_update = true;
        }
        else if flag == 0x20
        {
            // A 35-bit synchsafe value whose upper four bits must be zero
            let crc = (u64::from(data[0] & 0x7F) << 28) | u64::from(decode_synchsafe_masked(&data[1..]));
            if data.iter().any(|&byte| byte & 0x80 != 0) || crc > u64::from(u32::MAX)
            {
                problems.push("extended header CRC is not a valid 35-bit synchsafe CRC-32".to_string());
            }
            header.crc = Some(crc as u32);
        }
        else
        {
            header.restrictions = Some(data[0]);
        }
    }
    Ok(())
}

/// Frames found in a frame list and where padding begins
#[derive(Debug, Default)]
pub struct FrameList
{
    pub frames:         Vec<Id3v2Frame>,
    pub padding_offset: Option<usize>
}

/// Where the bytes of a frame list lie in the file
#[derive(Debug, Clone, Copy)]
pub enum Origin<'a>
{
    /// The bytes are stored in the file unchanged, starting at this offset
    File(u64),
    /// ID3v2.3 bytes after tag-level unsynchronisation was undone; `removed` lists, in ascending order, the restored
    /// positions after which a zero byte was removed
    Unsynchronised
    {
        start: u64, removed: &'a [usize]
    },
    /// Transformed data of a containing frame, starting at `base` within that frame's data
    Decoded
    {
        base: u64
    }
}

impl Origin<'_>
{
    /// Returns the position of byte `position` of the list in the file, or within decoded data
    pub fn locate(&self, position: usize) -> FrameOffset
    {
        match *self
        {
            | Origin::File(start) => FrameOffset::File(start + position as u64),
            | Origin::Unsynchronised { start, removed } => FrameOffset::File(start + (position + removed.partition_point(|&index| index < position)) as u64),
            | Origin::Decoded { base } => FrameOffset::Decoded(base + position as u64)
        }
    }
}

/// Settings shared by the frames of one frame list
#[derive(Debug, Clone, Copy)]
pub struct FrameListScope<'a>
{
    /// ID3v2 major version (3 or 4)
    pub version_major:      u8,
    /// ID3v2.4 tag-level unsynchronisation, which applies to every top-level frame
    pub tag_unsynchronised: bool,
    /// Diagnostic path of the frame containing the list, empty at top level
    pub parent_path:        &'a str,
    /// Embedding depth of the frames in the list
    pub depth:              usize,
    /// Where the bytes of the list lie in the file
    pub origin:             Origin<'a>
}

/// Walks the frames of `buffer` from `start` until padding, the end of the buffer or a frame that cannot be located
///
/// Padding must be zero bytes. A malformed frame ID or size ends the list, because the next frame cannot be found; a
/// zero-size frame is skipped. Every frame is charged to the session budget, and the list ends when it is exhausted.
pub fn walk_frame_list(buffer: &[u8], start: usize, scope: &FrameListScope, session: &mut DissectSession) -> FrameList
{
    let mut list = FrameList::default();
    let mut pos = start;

    while pos + FRAME_HEADER_SIZE <= buffer.len()
    {
        let id_bytes = &buffer[pos..pos + 4];
        let path = child_path(scope.parent_path, &String::from_utf8_lossy(id_bytes));
        if id_bytes[0] == 0
        {
            check_zero_padding(&buffer[pos..], scope, pos, session);
            list.padding_offset = Some(pos);
            break;
        }
        if is_frame_id(id_bytes) == false
        {
            let message = format!("invalid frame ID {:02X?}: frame IDs consist of A-Z and 0-9; the frame list ends here", id_bytes);
            session.report.push(DiagnosticKind::Malformed, &path, scope.origin.locate(pos).value(), message);
            break;
        }

        let size_bytes = &buffer[pos + 4..pos + 8];
        let size = match scope.version_major
        {
            | 4 => match decode_synchsafe_int(size_bytes)
            {
                | Ok(size) => size,
                | Err(error) =>
                {
                    session.report.push(DiagnosticKind::Malformed, &path, scope.origin.locate(pos).value(), error.context("frame size; the frame list ends here"));
                    break;
                }
            },
            | _ => u32::from_be_bytes([size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]])
        };
        let flags = u16::from_be_bytes([buffer[pos + 8], buffer[pos + 9]]);
        let remaining = buffer.len() - pos - FRAME_HEADER_SIZE;

        if size == 0
        {
            session.report.push(DiagnosticKind::Malformed, &path, scope.origin.locate(pos).value(), "Frame has zero size and is skipped");
            pos += FRAME_HEADER_SIZE;
        }
        else if size as usize > remaining
        {
            let message = format!("Frame size {} exceeds the {} bytes remaining; the frame list ends here", size, remaining);
            session.report.push(DiagnosticKind::Malformed, &path, scope.origin.locate(pos).value(), message);
            break;
        }
        else if let Err(error) = session.budget.charge_node().and_then(|()| session.budget.charge_bytes(u64::from(size)))
        {
            session.limit_exceeded(&path, scope.origin.locate(pos).value(), error);
            break;
        }
        else
        {
            let header = Id3v2Frame::new(
                String::from_utf8_lossy(id_bytes).into_owned(),
                [size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]],
                size,
                flags,
                scope.origin.locate(pos)
            );
            list.frames.push(read_frame(header, &buffer[pos + FRAME_HEADER_SIZE..pos + FRAME_HEADER_SIZE + size as usize], scope, session));
            pos += FRAME_HEADER_SIZE + size as usize;
        }
    }

    // Fewer bytes than a frame header remain: they can only be padding
    if list.padding_offset.is_none() == true && pos < buffer.len() && pos + FRAME_HEADER_SIZE > buffer.len()
    {
        check_zero_padding(&buffer[pos..], scope, pos, session);
        list.padding_offset = Some(pos);
    }
    list
}

/// Records a diagnostic if `padding` contains non-zero bytes
fn check_zero_padding(padding: &[u8], scope: &FrameListScope, offset: usize, session: &mut DissectSession)
{
    if let Some(index) = padding.iter().position(|&byte| byte != 0)
    {
        let message = format!("padding of {} bytes contains a non-zero byte at offset 0x{:08X}", padding.len(), offset + index);
        session.report.push(DiagnosticKind::Malformed, &child_path(scope.parent_path, "padding"), scope.origin.locate(offset).value(), message);
    }
}

/// Completes the frame whose header is `frame` from its on-disk data: undoes its format transformations and decodes its
/// content
///
/// Frames that are compressed or encrypted, defined only for the other version, or not defined at all keep their data
/// undecoded and are reported as unsupported; experimental frames are kept silently.
fn read_frame(mut frame: Id3v2Frame, encoded: &[u8], scope: &FrameListScope, session: &mut DissectSession) -> Id3v2Frame
{
    let path = child_path(scope.parent_path, &frame.id);
    let offset = frame.offset.value();
    let version_major = scope.version_major;

    match frame_id_status(&frame.id, version_major)
    {
        | FrameIdStatus::OtherVersion =>
        {
            let other_version = if version_major == 4
            {
                3
            }
            else
            {
                4
            };
            let message = format!("'{}' is defined only for ID3v2.{}; its data is shown as binary", frame.id, other_version);
            session.report.push(DiagnosticKind::Unsupported, &path, offset, message);
        }
        | FrameIdStatus::Undefined =>
        {
            let message = format!("'{}' is not a defined ID3v2.{} frame; its data is shown as binary", frame.id, version_major);
            session.report.push(DiagnosticKind::Unsupported, &path, offset, message);
        }
        | FrameIdStatus::Defined | FrameIdStatus::Experimental =>
        {}
    }

    let mut problems = Vec::new();
    match FrameFormat::decode(encoded, frame.flags, version_major, scope.tag_unsynchronised, &mut problems)
    {
        | Ok((format, data)) =>
        {
            // Without unsynchronisation the data are the stored bytes after the additions, so their position is known
            frame.data_offset = match (scope.origin, frame.offset)
            {
                | (Origin::File(_), FrameOffset::File(header)) if format.unsynchronised == false =>
                    Some(header + (FRAME_HEADER_SIZE + encoded.len() - data.len()) as u64),
                | _ => None
            };
            frame.format = format;
            frame.data = data;
            if let Some(reason) = frame.format.opaque_reason()
            {
                session.report.push(DiagnosticKind::Unsupported, &path, offset, reason);
            }
            else
            {
                let mut context = FrameContext {
                    version_major,
                    depth: scope.depth,
                    path: path.clone(),
                    offset: frame.offset,
                    data_offset: frame.data_offset,
                    session: &mut *session
                };
                if let Err(error) = frame.parse_content(&mut context)
                {
                    session.report.push(DiagnosticKind::Malformed, &path, offset, error);
                }
            }
        }
        | Err(error) =>
        {
            frame.data = encoded.to_vec();
            session.report.push(DiagnosticKind::Malformed, &path, offset, error);
        }
    }
    for problem in problems
    {
        session.report.push(DiagnosticKind::Malformed, &path, offset, problem);
    }
    frame
}

/// Walks the frames embedded in a CHAP or CTOC frame, one level below `parent`
///
/// Embedded frames follow the same rules as top-level frames. `frame_data` starts at `data_position` within the data of
/// `parent`; offsets are file offsets when the parent's data are stored unchanged, otherwise positions within the
/// parent's decoded data. Below the embedding depth limit no frames are decoded, and the limit is reported once.
pub fn parse_embedded_frames(frame_data: &[u8], data_position: usize, parent: &mut FrameContext) -> Vec<Id3v2Frame>
{
    let max_depth = parent.session.budget.limits().max_embedded_frame_depth;
    if parent.depth >= max_depth
    {
        let message = format!("Embedded frame depth limit of {} reached; deeper sub-frames are not decoded", max_depth);
        parent.session.limit_exceeded(&parent.path, parent.offset.value(), message);
        return Vec::new();
    }

    let origin = parent.data_offset.map_or(Origin::Decoded { base: data_position as u64 }, |data_offset| Origin::File(data_offset + data_position as u64));
    let scope = FrameListScope { version_major: parent.version_major, tag_unsynchronised: false, parent_path: &parent.path, depth: parent.depth + 1, origin };
    walk_frame_list(frame_data, 0, &scope, parent.session).frames
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        diagnostic::DiagnosticKind::{LimitExceeded, Malformed, Unsupported},
        id3v2::{frame::Id3v2FrameContent, tag::FLAG_FOOTER},
        limits::{Budget, DissectLimits},
        test_fixtures::{chap_payload, ctoc_payload, id3_frame, id3_tag, read_with_failures}
    };

    /// Dissects `bytes` with every output section enabled and returns the tag and session
    fn dissect(bytes: &[u8]) -> (Id3v2Tag, DissectSession)
    {
        let mut session = DissectSession::default();
        let tag = dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut session).unwrap().unwrap();
        (tag, session)
    }

    /// Returns the frames of a dissected tag
    fn frames(tag: &Id3v2Tag) -> &[Id3v2Frame]
    {
        tag.body.as_ref().map_or(&[], |body| &body.frames)
    }

    /// Returns the kinds and paths of all diagnostics
    fn diagnostics(session: &DissectSession) -> Vec<(DiagnosticKind, &str)>
    {
        session.report.diagnostics().iter().map(|d| (d.kind, d.path.as_str())).collect()
    }

    /// Builds an ID3v2.4 frame with explicit flags
    fn flagged_frame(id: &[u8; 4], flags: u16, payload: &[u8]) -> Vec<u8>
    {
        let mut frame = id3_frame(4, id, payload);
        frame[8..10].copy_from_slice(&flags.to_be_bytes());
        frame
    }

    #[test]
    fn test_v4_extended_header_size_includes_itself()
    {
        // Review probe id3-ext: a 6-byte extended header is followed directly by TIT2
        let body = [&[0x00, 0x00, 0x00, 0x06, 0x01, 0x00][..], &id3_frame(4, b"TIT2", b"\x03hello")].concat();
        let (tag, session) = dissect(&id3_tag(4, FLAG_EXTENDED_HEADER, &body));

        assert_eq!(tag.body.as_ref().unwrap().extended_header.unwrap().frames_start, 6);
        assert_eq!(frames(&tag)[0].get_text(), Some("hello"));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_v4_extended_header_flag_data()
    {
        // Update (no data), CRC (5 bytes) and restrictions (1 byte) in flag order
        let header = [&[0, 0, 0, 15, 1, 0x70, 0, 5][..], &[0x0F, 0x7F, 0x7F, 0x7F, 0x7F], &[1, 0xAB]].concat();
        let mut problems = Vec::new();
        let decoded = extended_header(&[header, vec![0; 10]].concat(), 4, &mut problems).unwrap();
        assert_eq!((decoded.is_update, decoded.crc, decoded.restrictions), (true, Some(0xFFFF_FFFF), Some(0xAB)));
        assert!(problems.is_empty(), "{:?}", problems);

        let wrong_length = [0, 0, 0, 9, 1, 0x10, 2, 0xAB, 0xCD];
        let mut problems = Vec::new();
        extended_header(&[&wrong_length[..], &[0; 10]].concat(), 4, &mut problems).unwrap();
        assert_eq!(problems, ["extended header flag 0x10 carries 2 data bytes instead of 1"]);
    }

    #[test]
    fn test_v3_extended_header_size_and_crc()
    {
        let without_crc = [0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x14];
        let mut problems = Vec::new();
        let header = extended_header(&without_crc, 3, &mut problems).unwrap();
        assert_eq!((header.frames_start, header.padding_size, header.crc), (10, Some(20), None));

        let with_crc = [0x00, 0x00, 0x00, 0x0A, 0x80, 0x00, 0, 0, 0, 0, 0xDE, 0xAD, 0xBE, 0xEF];
        assert_eq!(extended_header(&with_crc, 3, &mut problems).unwrap().crc, Some(0xDEAD_BEEF));
        assert!(problems.is_empty());

        let mismatched = [0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0];
        extended_header(&mismatched, 3, &mut problems).unwrap();
        assert_eq!(problems, ["extended header size is 10, but its flags require 6"]);
    }

    #[test]
    fn test_v3_declared_padding_is_checked()
    {
        let extended = [0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08];
        let body = [&extended[..], &id3_frame(3, b"TIT2", b"\x00t"), &[0; 4]].concat();
        let (_, session) = dissect(&id3_tag(3, FLAG_EXTENDED_HEADER, &body));
        assert_eq!(diagnostics(&session), [(Malformed, "extended header")]);
    }

    #[test]
    fn test_extended_header_invalid_layouts_error()
    {
        let mut problems = Vec::new();
        for len in 0..5
        {
            assert!(extended_header(&[0x00, 0x00, 0x00, 0x06, 0x01, 0x00][..len], 4, &mut problems).is_err(), "v4 length {}", len);
        }
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x05, 0x01, 0x00], 4, &mut problems).is_err());
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x06, 0x02, 0x00], 4, &mut problems).is_err());
        assert!(extended_header(&[0x00, 0x00, 0x00, 0x86, 0x01, 0x00], 4, &mut problems).is_err());
        assert!(extended_header(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0], 3, &mut problems).is_err());
    }

    #[test]
    fn test_undecodable_frame_is_kept_and_reported_between_good_siblings()
    {
        let body = [id3_frame(4, b"TIT2", b"\x03one"), id3_frame(4, b"TALB", b"\x09bad"), id3_frame(4, b"TPE1", b"\x03three")].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));

        let decoded: Vec<Option<&str>> = frames(&tag).iter().map(|frame| frame.get_text()).collect();
        assert_eq!(decoded, [Some("one"), None, Some("three")]);
        assert_eq!(diagnostics(&session), [(Malformed, "TALB")]);
        assert_eq!(session.report.diagnostics()[0].offset, 24);
    }

    #[test]
    fn test_frames_of_other_versions_and_unknown_frames_are_kept()
    {
        let body = [id3_frame(4, b"TYER", b"\x032026"), id3_frame(4, b"XTST", b"x"), id3_frame(4, b"ABCD", b"y"), id3_frame(4, b"TIT2", b"\x03title")].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));

        let ids: Vec<&str> = frames(&tag).iter().map(|frame| frame.id.as_str()).collect();
        assert_eq!(ids, ["TYER", "XTST", "ABCD", "TIT2"]);
        assert!(matches!(frames(&tag)[0].content, Some(Id3v2FrameContent::Binary)));
        assert_eq!(diagnostics(&session), [(Unsupported, "TYER"), (Unsupported, "ABCD")]);
    }

    #[test]
    fn test_invalid_frame_ids_end_the_list()
    {
        let body = [id3_frame(4, b"TIT2", b"\x03one"), id3_frame(4, b"tit2", b"\x03two"), id3_frame(4, b"TALB", b"\x03three")].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));
        assert_eq!(frames(&tag).len(), 1);
        assert_eq!(diagnostics(&session), [(Malformed, "tit2")]);
    }

    #[test]
    fn test_non_synchsafe_frame_size_ends_the_list()
    {
        let mut bad = id3_frame(4, b"TALB", b"\x03x");
        bad[7] = 0x82;
        let body = [id3_frame(4, b"TIT2", b"\x03one"), bad].concat();
        let (tag, session) = dissect(&id3_tag(4, 0, &body));
        assert_eq!(frames(&tag).len(), 1);
        assert_eq!(diagnostics(&session), [(Malformed, "TALB")]);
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
        assert_eq!(diagnostics(&session), [(Malformed, "TIT2"), (Malformed, "TPE1")]);
    }

    #[test]
    fn test_padding_must_be_zero()
    {
        let body = [id3_frame(3, b"TIT2", b"\x00title"), vec![0; 20]].concat();
        let (tag, session) = dissect(&id3_tag(3, 0, &body));
        assert_eq!(tag.body.as_ref().unwrap().padding_offset, Some(FrameOffset::File(26)));
        assert!(session.report.diagnostics().is_empty());

        let body = [id3_frame(3, b"TIT2", b"\x00title"), vec![0, 0, 7, 0]].concat();
        let (_, session) = dissect(&id3_tag(3, 0, &body));
        assert_eq!(diagnostics(&session), [(Malformed, "padding")]);
    }

    #[test]
    fn test_v4_frame_unsynchronisation_and_tag_flag()
    {
        // Review probe id3-unsync: the frame flag must be honoured before decoding the text
        let frame = flagged_frame(b"TIT2", 0x0002, &[0x00, 0x41, 0xFF, 0x00, 0xE0, 0x42]);
        let (tag, session) = dissect(&id3_tag(4, 0, &[frame, id3_frame(4, b"TALB", b"\x03next")].concat()));
        assert_eq!(frames(&tag)[0].data, [0x00, 0x41, 0xFF, 0xE0, 0x42]);
        assert!(matches!(&frames(&tag)[0].content, Some(Id3v2FrameContent::Text(text)) if text.strings.len() == 1));
        assert_eq!(frames(&tag)[1].get_text(), Some("next"));
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());

        // With the tag-level flag the sizes stay on-disk sizes and every frame is restored
        let unflagged = id3_frame(4, b"TIT2", &[0x03, b'a', 0xFF, 0x00, b'b']);
        let (tag, _) = dissect(&id3_tag(4, FLAG_UNSYNCHRONISATION, &[unflagged, id3_frame(4, b"TALB", b"\x03next")].concat()));
        assert_eq!(frames(&tag)[0].data, [0x03, b'a', 0xFF, b'b']);
        assert_eq!(frames(&tag)[1].get_text(), Some("next"));
        assert!(tag.body.as_ref().unwrap().unsynchronised_len.is_none());
    }

    #[test]
    fn test_v3_tag_unsynchronisation_applies_to_whole_body()
    {
        let frame = id3_frame(3, b"TIT2", &[0x00, b'a', 0xFF, b'b']);
        let unsynchronised: Vec<u8> = frame
            .iter()
            .flat_map(|&byte| {
                if byte == 0xFF
                {
                    vec![0xFF, 0x00]
                }
                else
                {
                    vec![byte]
                }
            })
            .collect();
        let (tag, session) = dissect(&id3_tag(3, FLAG_UNSYNCHRONISATION, &unsynchronised));
        assert_eq!(frames(&tag)[0].data, [0x00, b'a', 0xFF, b'b']);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_frame_additions_are_not_content()
    {
        // Grouping and data length indicator precede the text
        let frame = flagged_frame(b"TIT2", 0x0041, &[9, 0, 0, 0, 6, 0x03, b'h', b'e', b'l', b'l', b'o']);
        let (tag, session) = dissect(&id3_tag(4, 0, &frame));
        assert_eq!(frames(&tag)[0].get_text(), Some("hello"));
        assert_eq!(frames(&tag)[0].format.group_id, Some(9));
        assert!(session.report.diagnostics().is_empty());
        assert!(frames(&tag)[0].to_string().contains("(group 9, data length 6)"));
    }

    #[test]
    fn test_compressed_and_encrypted_frames_stay_opaque()
    {
        let compressed = flagged_frame(b"TIT2", 0x0009, &[0, 0, 0, 10, 0x78, 0x9C, 1, 2]);
        let (tag, session) = dissect(&id3_tag(4, 0, &compressed));
        assert!(frames(&tag)[0].content.is_none());
        assert_eq!(diagnostics(&session), [(Unsupported, "TIT2")]);

        let mut encrypted = id3_frame(3, b"TALB", &[3, 0xAA]);
        encrypted[9] = 0x40;
        let (tag, session) = dissect(&id3_tag(3, 0, &encrypted));
        assert_eq!(frames(&tag)[0].format.encryption_method, Some(3));
        assert_eq!(diagnostics(&session), [(Unsupported, "TALB")]);
    }

    #[test]
    fn test_missing_additions_are_malformed()
    {
        // Grouping and a data length indicator are announced, but only three bytes follow
        let (tag, session) = dissect(&id3_tag(4, 0, &flagged_frame(b"TIT2", 0x0041, &[9, 0, 0])));
        assert!(frames(&tag)[0].content.is_none());
        assert_eq!(diagnostics(&session), [(Malformed, "TIT2")]);
    }

    #[test]
    fn test_footer_is_validated()
    {
        let body = id3_frame(4, b"TIT2", b"\x03t");
        let header = id3_tag(4, FLAG_FOOTER, &body);
        let footer = [&b"3DI"[..], &header[3..10]].concat();

        let (tag, session) = dissect(&[header.clone(), footer.clone()].concat());
        assert_eq!(tag.footer_bytes.map(|bytes| bytes.to_vec()), Some(footer.clone()));
        assert!(session.report.diagnostics().is_empty());

        let mut wrong_size = footer;
        wrong_size[9] ^= 1;
        let (_, session) = dissect(&[header.clone(), wrong_size].concat());
        assert_eq!(diagnostics(&session), [(Malformed, "tag footer")]);

        let (_, session) = dissect(&header);
        assert_eq!(diagnostics(&session), [(Malformed, "tag header")]);

        let padded = id3_tag(4, FLAG_FOOTER, &[body, vec![0; 4]].concat());
        let footer = [&b"3DI"[..], &padded[3..10]].concat();
        let (_, session) = dissect(&[padded, footer].concat());
        assert_eq!(diagnostics(&session), [(Malformed, "padding")]);
    }

    #[test]
    fn test_invalid_synchsafe_size_byte_is_malformed()
    {
        let mut bytes = id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03title"));
        bytes[9] |= 0x80;
        let mut session = DissectSession::default();
        dissect_tag(&mut Cursor::new(bytes), &DissectOptions::ALL, &mut session).unwrap();
        assert!(diagnostics(&session).contains(&(Malformed, "tag header")));
    }

    #[test]
    fn test_tag_larger_than_file_is_malformed_without_body()
    {
        let mut bytes = id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03title"));
        bytes.truncate(15);
        let (tag, session) = dissect(&bytes);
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
    fn test_empty_tag_has_no_body()
    {
        let (tag, session) = dissect(&id3_tag(3, 0, &[]));
        assert_eq!(tag.size(), 0);
        assert!(tag.body.is_none());
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_source_without_tag_returns_none()
    {
        let mut session = DissectSession::default();
        assert!(dissect_tag(&mut Cursor::new(vec![0xFF, 0xFB, 0x90, 0x00]), &DissectOptions::ALL, &mut session).unwrap().is_none());
    }

    #[test]
    fn test_embedded_frames_follow_top_level_rules()
    {
        let chapter_frames = [id3_frame(4, b"TIT2", b"\x09bad"), id3_frame(4, b"ABCD", b"x"), id3_frame(4, b"TIT3", b"\x03sub")].concat();
        let chapter = id3_frame(4, b"CHAP", &chap_payload(&chapter_frames));
        let (tag, session) = dissect(&id3_tag(4, 0, &chapter));

        let Some(Id3v2FrameContent::Chapter(chapter)) = &frames(&tag)[0].content
        else
        {
            panic!("CHAP was not decoded");
        };
        // An unknown embedded frame no longer hides the frames after it
        assert_eq!(chapter.sub_frames.len(), 3);
        assert_eq!(chapter.sub_frames[2].get_text(), Some("sub"));
        assert_eq!(diagnostics(&session), [(Malformed, "CHAP/TIT2"), (Unsupported, "CHAP/ABCD")]);
    }

    /// Builds `levels` alternately nested CHAP and CTOC frames around one TIT2 frame
    fn nested_frames(levels: usize) -> Vec<u8>
    {
        let mut frame = id3_frame(4, b"TIT2", b"\x03deep");
        for level in 0..levels
        {
            frame = if level % 2 == 0
            {
                id3_frame(4, b"CHAP", &chap_payload(&frame))
            }
            else
            {
                id3_frame(4, b"CTOC", &ctoc_payload(&frame))
            };
        }
        frame
    }

    /// Returns the sub-frames of a decoded CHAP or CTOC frame
    fn sub_frames(frame: &Id3v2Frame) -> &[Id3v2Frame]
    {
        match &frame.content
        {
            | Some(Id3v2FrameContent::Chapter(chapter)) => &chapter.sub_frames,
            | Some(Id3v2FrameContent::TableOfContents(toc)) => &toc.sub_frames,
            | _ => &[]
        }
    }

    /// Returns the number of nested frame levels below and including `frames`
    fn depth(frames: &[Id3v2Frame]) -> usize
    {
        frames.iter().map(|frame| 1 + depth(sub_frames(frame))).max().unwrap_or(0)
    }

    /// Dissects a tag of `body` with custom limits
    fn dissect_with_limits(body: &[u8], limits: DissectLimits) -> (Id3v2Tag, DissectSession)
    {
        let mut session = DissectSession { budget: Budget::new(limits), ..DissectSession::default() };
        let tag = dissect_tag(&mut Cursor::new(id3_tag(4, 0, body)), &DissectOptions::ALL, &mut session).unwrap().unwrap();
        (tag, session)
    }

    #[test]
    fn test_nesting_within_limit_is_fully_decoded()
    {
        // A top-level frame plus three container levels put TIT2 at embedding depth 4, the default limit
        let (tag, session) = dissect(&id3_tag(4, 0, &nested_frames(4)));
        assert_eq!(depth(frames(&tag)), 5);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_nesting_beyond_limit_stops_with_notice()
    {
        let (tag, session) = dissect(&id3_tag(4, 0, &nested_frames(50)));
        assert_eq!(depth(frames(&tag)), DissectLimits::default().max_embedded_frame_depth + 1);
        assert_eq!(session.report.diagnostics().iter().map(|d| d.kind).collect::<Vec<_>>(), [LimitExceeded]);
    }

    #[test]
    fn test_wide_siblings_stop_at_node_limit()
    {
        let siblings: Vec<u8> = (0..10).flat_map(|_| id3_frame(4, b"TIT2", b"\x03x")).collect();
        let (tag, session) = dissect_with_limits(&siblings, DissectLimits { max_nodes: 3, ..DissectLimits::default() });
        assert_eq!(frames(&tag).len(), 3);
        assert_eq!(diagnostics(&session), [(LimitExceeded, "TIT2")]);
    }

    #[test]
    fn test_retained_bytes_stop_at_limit()
    {
        let siblings = [id3_frame(4, b"TIT2", b"\x03abcde"), id3_frame(4, b"TALB", b"\x03fghij")].concat();
        let (tag, session) = dissect_with_limits(&siblings, DissectLimits { max_retained_bytes: 10, ..DissectLimits::default() });
        assert_eq!(frames(&tag).len(), 1);
        assert_eq!(diagnostics(&session), [(LimitExceeded, "TALB")]);
    }

    #[test]
    fn test_offsets_are_file_offsets()
    {
        // The second frame starts after the 10-byte tag header and the 11-byte first frame
        let body = [id3_frame(4, b"TIT2", b"\x03a"), id3_frame(4, b"TALB", &[3; 128])].concat();
        let (tag, _) = dissect(&id3_tag(4, 0, &body));
        assert_eq!(frames(&tag)[0].offset, FrameOffset::File(10));
        assert_eq!(frames(&tag)[1].offset, FrameOffset::File(22));
        assert_eq!(frames(&tag)[1].data_offset, Some(32));

        // ID3v2.4 sizes from 128 on are shown with their synchsafe bytes as stored
        let line = crate::id3v2::tools::FrameHeaderLine { frame: &frames(&tag)[1], indent: "" }.to_string();
        assert_eq!(line, "Frame offset 0x00000016, ID: [0x54, 0x41, 0x4C, 0x42] = \"TALB\", Size: [0x00, 0x00, 0x01, 0x00] = 128, Flags: 0x0000\n");
    }

    #[test]
    fn test_v3_unsynchronised_offsets_map_back_to_file()
    {
        let frames_bytes = [id3_frame(3, b"TIT2", &[0x00, 0xFF, b'a']), id3_frame(3, b"TALB", b"\x00b")].concat();
        let unsynchronised: Vec<u8> = frames_bytes
            .iter()
            .flat_map(|&byte| {
                if byte == 0xFF
                {
                    vec![0xFF, 0x00]
                }
                else
                {
                    vec![byte]
                }
            })
            .collect();
        let (tag, _) = dissect(&id3_tag(3, FLAG_UNSYNCHRONISATION, &unsynchronised));

        // TALB follows 13 restored bytes, one byte later in the file because of the removed zero
        assert_eq!(frames(&tag)[1].offset, FrameOffset::File(10 + 13 + 1));
        assert!(frames(&tag)[0].data_offset.is_none());
    }

    #[test]
    fn test_embedded_frame_offsets()
    {
        // CHAP: header (10), element ID "c\0" (2) and four 32-bit times (16) precede the embedded TIT2
        let chapter = id3_frame(4, b"CHAP", &chap_payload(&id3_frame(4, b"TIT2", b"\x03x")));
        let (tag, _) = dissect(&id3_tag(4, 0, &chapter));
        assert_eq!(sub_frames(&frames(&tag)[0])[0].offset, FrameOffset::File(10 + 10 + 18));

        // Inside an unsynchronised CHAP the bytes have no direct file position
        let unsynchronised = flagged_frame(b"CHAP", 0x0002, &chap_payload(&id3_frame(4, b"TIT2", b"\x03x")));
        let (tag, _) = dissect(&id3_tag(4, 0, &unsynchronised));
        assert_eq!(sub_frames(&frames(&tag)[0])[0].offset, FrameOffset::Decoded(18));
    }

    /// Returns every diagnostic as displayed
    fn messages(session: &DissectSession) -> Vec<String>
    {
        session.report.diagnostics().iter().map(ToString::to_string).collect()
    }

    /// Returns the error of decoding each proper prefix of an extended header
    fn prefix_errors(header: &[u8], version_major: u8) -> Vec<String>
    {
        (0..header.len()).map(|len| extended_header(&header[..len], version_major, &mut Vec::new()).unwrap_err().to_string()).collect()
    }

    #[test]
    fn test_truncated_v3_extended_header_errors()
    {
        // The CRC flag is set, so four CRC bytes follow the padding size although the declared size is 6
        let header = [0, 0, 0, 6, 0x80, 0x00, 0, 0, 0, 0, 0xDE, 0xAD, 0xBE, 0xEF];
        let expected: Vec<String> = (0..header.len())
            .map(|len| match len
            {
                | 0..4 => format!("Need 4 bytes at offset 0, only {} remain", len),
                | 4..10 => format!("Extended header size 6 exceeds the {}-byte tag", len),
                | _ => format!("Need 4 bytes at offset 10, only {} remain", len - 10)
            })
            .collect();
        assert_eq!(prefix_errors(&header, 3), expected);

        let mut problems = Vec::new();
        assert_eq!(extended_header(&header, 3, &mut problems).unwrap().crc, Some(0xDEAD_BEEF));
        assert_eq!(problems, ["extended header size is 6, but its flags require 10"]);
    }

    #[test]
    fn test_truncated_v4_extended_header_errors()
    {
        // The update flag carries a length byte after the 6 declared bytes
        let header = [0, 0, 0, 6, 1, 0x40, 0];
        let expected: Vec<String> = (0..header.len())
            .map(|len| match len
            {
                | 0..4 => format!("Need 4 bytes at offset 0, only {} remain", len),
                | 4..6 => format!("Extended header size 6 exceeds the {}-byte tag", len),
                | _ => "Need 1 bytes at offset 6, only 0 remain".to_string()
            })
            .collect();
        assert_eq!(prefix_errors(&header, 4), expected);

        let mut problems = Vec::new();
        assert!(extended_header(&header, 4, &mut problems).unwrap().is_update);
        assert_eq!(problems, ["extended header contents take 7 bytes, but its size is 6"]);

        // Restrictions announce one data byte that is missing
        let error = extended_header(&[0, 0, 0, 7, 1, 0x10, 1], 4, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "Need 1 bytes at offset 7, only 0 remain");
        let error = extended_header(&[0, 0, 0, 10, 1, 0, 0, 0], 4, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "Extended header size 10 exceeds the 8-byte tag");
    }

    #[test]
    fn test_extended_header_flag_problems()
    {
        let mut problems = Vec::new();
        extended_header(&[0, 0, 0, 6, 0x40, 0x01, 0, 0, 0, 0], 3, &mut problems).unwrap();
        assert_eq!(problems, ["undefined extended header flags 0x4001 are set"]);

        let mut problems = Vec::new();
        extended_header(&[0, 0, 0, 6, 1, 0x81], 4, &mut problems).unwrap();
        assert_eq!(problems, ["undefined extended header flags 0x81 are set"]);

        // A CRC byte with its most significant bit set, and a CRC above 32 bits
        for crc in [[0x00, 0x80, 0x00, 0x00, 0x00], [0x10, 0x00, 0x00, 0x00, 0x00]]
        {
            let mut problems = Vec::new();
            extended_header(&[&[0, 0, 0, 12, 1, 0x20, 5][..], &crc].concat(), 4, &mut problems).unwrap();
            assert_eq!(problems, ["extended header CRC is not a valid 35-bit synchsafe CRC-32"]);
        }
    }

    #[test]
    fn test_extended_header_diagnostics_in_tag()
    {
        // Undefined flags are reported and the frames are walked; an invalid header leaves the frame start unknown
        let extended = [0x00, 0x00, 0x00, 0x06, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00];
        let (tag, session) = dissect(&id3_tag(3, FLAG_EXTENDED_HEADER, &[&extended[..], &id3_frame(3, b"TIT2", b"\x00t")].concat()));
        assert_eq!(frames(&tag).len(), 1);
        assert_eq!(messages(&session), ["malformed 'extended header' at offset 0x0000000A: undefined extended header flags 0x4000 are set"]);

        let (tag, session) = dissect(&id3_tag(4, FLAG_EXTENDED_HEADER, &[0, 0, 0, 6, 2, 0, 0, 0]));
        let body = tag.body.as_ref().unwrap();
        assert!(body.extended_header.is_none());
        assert!(body.frames.is_empty());
        assert_eq!(body.padding_offset, None);
        assert_eq!(messages(&session), ["malformed 'extended header' at offset 0x0000000A: Extended header declares 2 flag bytes, ID3v2.4 requires 1"]);
    }

    #[test]
    fn test_matching_declared_padding_is_accepted()
    {
        let extended = [0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04];
        let body = [&extended[..], &id3_frame(3, b"TIT2", b"\x00t"), &[0; 4]].concat();
        let (tag, session) = dissect(&id3_tag(3, FLAG_EXTENDED_HEADER, &body));
        assert_eq!(tag.body.as_ref().unwrap().padding_len, 4);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_footer_identifier_is_checked()
    {
        let header = id3_tag(4, FLAG_FOOTER, &id3_frame(4, b"TIT2", b"\x03t"));
        let footer = [&b"ID3"[..], &header[3..10]].concat();
        let (_, session) = dissect(&[header, footer].concat());
        assert_eq!(messages(&session), ["malformed 'tag footer' at offset 0x00000016: footer identifier is [49, 44, 33] instead of '3DI'"]);
    }

    #[test]
    fn test_frames_of_the_newer_version_in_v3_and_frame_problems()
    {
        let (_, session) = dissect(&id3_tag(3, 0, &id3_frame(3, b"TDRC", b"\x002026")));
        assert_eq!(messages(&session), ["unsupported 'TDRC' at offset 0x0000000A: 'TDRC' is defined only for ID3v2.4; its data is shown as binary"]);

        let (tag, session) = dissect(&id3_tag(4, 0, &flagged_frame(b"TIT2", 0x0010, b"\x03t")));
        assert_eq!(frames(&tag)[0].get_text(), Some("t"));
        assert_eq!(messages(&session), ["malformed 'TIT2' at offset 0x0000000A: undefined frame flags 0x0010 are set"]);
    }

    #[test]
    fn test_read_failures_are_errors()
    {
        let header = id3_tag(4, FLAG_FOOTER, &id3_frame(4, b"TIT2", b"\x03t"));
        let footer = [&b"3DI"[..], &header[3..10]].concat();
        let bytes = [header, footer].concat();
        let tag = read_with_failures(&bytes, |source| dissect_tag(source, &DissectOptions::ALL, &mut DissectSession::default()));
        assert_eq!(frames(&tag.unwrap())[0].get_text(), Some("t"));
    }
}
