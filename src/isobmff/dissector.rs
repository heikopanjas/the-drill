use std::{
    fmt,
    io::{SeekFrom, Write}
};

use anyhow::{Context, anyhow};
use owo_colors::OwoColorize;

use crate::{
    Result,
    byte_reader::ByteReader,
    cli::DissectOptions,
    diagnostic::{DiagnosticKind, DissectSession},
    dissection::DissectedFormat,
    isobmff::{
        r#box::{IsobmffBox, child_path},
        container::{ContainerKind, MAX_PREFIX_LEN},
        content::*,
        fourcc::FourCc,
        itunes_metadata::ItunesMetadata,
        track_check::check_tracks
    },
    media_dissector::{MediaDissector, ReadSeek, source_len},
    require
};

/// Wrapper for displaying box with verbose option
pub struct VerboseBoxDisplay<'a>
{
    pub box_ref:   &'a IsobmffBox,
    pub verbose:   bool,
    pub show_dump: bool
}

impl<'a> fmt::Display for VerboseBoxDisplay<'a>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        self.box_ref.fmt_with_indent_and_options(f, 0, self.verbose, self.show_dump)
    }
}

impl fmt::Display for IsobmffBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        self.fmt_with_indent(f, 0)
    }
}

impl IsobmffBox
{
    fn fmt_with_indent(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result
    {
        self.fmt_with_indent_and_options(f, indent, false, false)
    }

    fn fmt_with_indent_and_options(&self, f: &mut fmt::Formatter<'_>, indent: usize, verbose: bool, show_dump: bool) -> fmt::Result
    {
        // Skip certain technical boxes unless verbose mode is enabled
        if verbose == false && matches!(self.box_type.as_bytes(), b"mdat" | b"free" | b"stts" | b"stsc" | b"stsz" | b"stz2" | b"stco" | b"co64" | b"ctts" | b"stss")
        {
            return Ok(());
        }

        let indent_str = "    ".repeat(indent);

        // Format box display string
        let box_info = format!("'{}' ({})", self.box_type, self.get_description());

        // Color code based on box type
        if self.is_container == true
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info.cyan(), self.size)?;
        }
        else if matches!(self.box_type.as_bytes(), b"ftyp" | b"mdat")
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info.yellow(), self.size)?;
        }
        else
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info, self.size)?;
        }

        if let Some(user_type) = &self.user_type
        {
            writeln!(f, "{}    User Type: {}", indent_str, format_uuid(user_type))?;
        }

        // Display parsed content for iTunes metadata boxes
        if let Some(ref itunes_content) = self.itunes_content
        {
            let content_str = format!("{}", itunes_content);
            for line in content_str.lines()
            {
                writeln!(f, "{}    {}", indent_str, line)?;
            }
        }

        // Display parsed content for standard ISOBMFF boxes
        if let Some(ref content) = self.content
        {
            let content_str = format!("{}", content);
            for line in content_str.lines()
            {
                writeln!(f, "{}    {}", indent_str, line)?;
            }
        }

        // Show hexdump if requested and box has data
        if show_dump && !self.data.is_empty()
        {
            writeln!(f, "{}    Raw data:", indent_str)?;
            // Limit hexdump for covr boxes (cover art) and large data boxes (likely images) to 128 bytes
            // Data boxes > 1KB are likely image data inside covr/artwork containers
            let hexdump = if self.box_type == b"covr" || (self.box_type == b"data" && self.data.len() > 1024)
            {
                crate::hexdump::format_hexdump_limited(&self.data, 0, Some(128))
            }
            else
            {
                crate::hexdump::format_hexdump(&self.data, 0)
            };
            for line in hexdump.lines()
            {
                writeln!(f, "{}    {}", indent_str, line)?;
            }
            writeln!(f)?;
        }

        // Display children for container boxes
        if self.is_container == true && self.children.is_empty() == false
        {
            for child in &self.children
            {
                child.fmt_with_indent_and_options(f, indent + 1, verbose, show_dump)?;
            }
        }

        Ok(())
    }
}

/// ISOBMFF (ISO Base Media File Format) dissector - unit struct
pub struct IsobmffDissector;

/// Largest box header: 32-bit size, type, 64-bit largesize and a 16-byte `uuid` user type
const MAX_HEADER_SIZE: u64 = 32;

/// Leaf payloads above this size, typically media data, are not read
const MAX_LEAF_PAYLOAD: u64 = 1024 * 1024;

/// Number of top-level boxes inspected during format detection
const DETECTION_BOX_LIMIT: usize = 4;

impl IsobmffDissector
{
    /// Walks the boxes between `start_offset` and `end_offset` of `file`
    ///
    /// Every header and box must lie completely inside the parent range; sizes are checked against the bytes
    /// available in the parent before any offset arithmetic, so oversized or overflowing sizes cannot wrap. An invalid
    /// header ends the walk of its parent with a malformed diagnostic, because the next sibling cannot be located;
    /// boxes before it and the siblings of the parent are kept. Container prefixes are decoded, and declared child
    /// counts are compared with the children found. Nesting beyond the depth limit and boxes beyond the node limit are
    /// not walked, and leaf payloads beyond the retained-byte limit are not read; each limit is reported once.
    /// Payloads that fail to decode are kept raw and reported as malformed.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn parse_boxes(file: &mut dyn ReadSeek, start_offset: u64, end_offset: u64, scope: Scope, session: &mut DissectSession) -> Result<Vec<IsobmffBox>>
    {
        let max_depth = session.budget.limits().max_box_depth;
        if scope.depth > max_depth
        {
            session.limit_exceeded(scope.path, start_offset, format!("Box nesting depth limit of {} reached; deeper boxes are not dissected", max_depth));
            return Ok(Vec::new());
        }

        let mut boxes = Vec::new();
        let mut current_offset = start_offset;

        while current_offset < end_offset
        {
            let available = end_offset - current_offset;
            let header_bytes = Self::read_bytes(file, current_offset, available.min(MAX_HEADER_SIZE))?;
            let type_label = header_bytes.get(4..8).map_or_else(|| "?".to_string(), |bytes| FourCc([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string());
            let box_path = child_path(scope.path, &type_label);

            let header = match Self::parse_box_header(&header_bytes, available)
            {
                | Ok(header) => header,
                | Err(error) =>
                {
                    session.report.push(DiagnosticKind::Malformed, &box_path, current_offset, error);
                    break;
                }
            };
            if let Err(error) = session.budget.charge_node()
            {
                session.limit_exceeded(&box_path, current_offset, error);
                break;
            }

            let mut isobmff_box = IsobmffBox::new(current_offset, header.box_type, header.user_type, header.size, header.header_size);
            let child_scope = Scope { path: &box_path, parent_type: Some(header.box_type), depth: scope.depth + 1 };

            match ContainerKind::of(&header.box_type, scope.parent_type.as_ref())
            {
                | Some(kind) =>
                {
                    isobmff_box.is_container = true;
                    Self::parse_container(file, &mut isobmff_box, kind, child_scope, session)?;
                }
                | None => Self::read_leaf(file, &mut isobmff_box, scope.parent_type.as_ref(), &box_path, session)?
            }

            boxes.push(isobmff_box);
            current_offset += header.size;
        }

        Ok(boxes)
    }

    /// Decodes a container's prefix, walks its children, checks the declared child count and decodes iTunes items
    ///
    /// A prefix that cannot be decoded is reported as malformed and the children are not walked, because their start is
    /// unknown.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn parse_container(file: &mut dyn ReadSeek, isobmff_box: &mut IsobmffBox, kind: ContainerKind, scope: Scope, session: &mut DissectSession) -> Result<()>
    {
        let payload_start = isobmff_box.offset + isobmff_box.header_size;
        let payload_end = isobmff_box.offset + isobmff_box.size;
        let prefix_bytes = Self::read_bytes(file, payload_start, isobmff_box.data_size().min(MAX_PREFIX_LEN as u64))?;

        let prefix = match kind.decode_prefix(&prefix_bytes)
        {
            | Ok(prefix) => prefix,
            | Err(error) =>
            {
                session.report.push_error(scope.path, isobmff_box.offset, error);
                isobmff_box.data = prefix_bytes;
                return Ok(());
            }
        };
        isobmff_box.data = prefix_bytes[..prefix.len].to_vec();
        isobmff_box.content = prefix.content;
        isobmff_box.children = Self::parse_boxes(file, payload_start + prefix.len as u64, payload_end, scope, session)?;

        if let Some(declared) = prefix.declared_children &&
            declared != isobmff_box.children.len() as u64
        {
            let message = format!("'{}' declares {} entries but contains {}", isobmff_box.box_type, declared, isobmff_box.children.len());
            session.report.push(DiagnosticKind::Malformed, scope.path, isobmff_box.offset, message);
        }

        // Decode the value of an iTunes metadata item from its 'data' child
        if kind == ContainerKind::MetadataItem &&
            let Some(data_box) = isobmff_box.children.iter().find(|child| child.box_type == b"data") &&
            data_box.data.is_empty() == false
        {
            match ItunesMetadata::parse(&isobmff_box.box_type, &data_box.data)
            {
                | Ok(metadata) => isobmff_box.itunes_content = Some(metadata),
                | Err(error) => session.report.push(DiagnosticKind::Malformed, &format!("{}/data", scope.path), data_box.offset, error)
            }
        }
        Ok(())
    }

    /// Reads and decodes a leaf box payload; media payloads above 1 MiB and payloads beyond the byte limit are not read
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn read_leaf(file: &mut dyn ReadSeek, isobmff_box: &mut IsobmffBox, parent_type: Option<&FourCc>, path: &str, session: &mut DissectSession) -> Result<()>
    {
        let data_size = isobmff_box.data_size();
        require!(data_size > 0 && data_size <= MAX_LEAF_PAYLOAD, Ok(()));

        if let Err(error) = session.budget.charge_bytes(data_size)
        {
            session.limit_exceeded(path, isobmff_box.offset, error);
            return Ok(());
        }

        isobmff_box.data = Self::read_bytes(file, isobmff_box.offset + isobmff_box.header_size, data_size)?;
        let mut problems = Vec::new();
        match Self::decode_leaf(&isobmff_box.box_type, parent_type, &isobmff_box.data, &mut problems)
        {
            | Some(Ok(content)) => isobmff_box.content = Some(content),
            | Some(Err(error)) => session.report.push_error(path, isobmff_box.offset, error.context(format!("{}-byte payload", data_size))),
            | None =>
            {}
        }
        for problem in problems
        {
            session.report.push(DiagnosticKind::Malformed, path, isobmff_box.offset, problem);
        }
        Ok(())
    }

    /// Reads `len` bytes at `offset`
    ///
    /// # Errors
    ///
    /// Returns an error if seeking or reading fails
    fn read_bytes(file: &mut dyn ReadSeek, offset: u64, len: u64) -> Result<Vec<u8>>
    {
        let mut bytes = vec![0u8; len as usize];
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut bytes).with_context(|| format!("Failed to read {} bytes at 0x{:08X}", len, offset))?;
        Ok(bytes)
    }

    /// Validates a box header
    ///
    /// `header` holds the bytes at the start of the box, and `available` is the number of bytes left in the parent; it
    /// bounds both the header and the declared size. Size 0 extends the box to the end of its parent, size 1 announces a
    /// 64-bit largesize, and `uuid` boxes carry a 16-byte user type as part of the header.
    ///
    /// # Errors
    ///
    /// Returns an error if the header is truncated, or the size is smaller than the header or extends beyond the parent
    fn parse_box_header(header: &[u8], available: u64) -> Result<BoxHeader>
    {
        require!(header.len() >= 8, Err(anyhow!("Truncated box header: only {} bytes left in parent", available)));

        let mut reader = ByteReader::new(header);
        let size_32 = reader.u32()?;
        let box_type = FourCc(reader.array()?);

        let (size, mut header_size) = match size_32
        {
            | 0 => (available, 8),
            | 1 => (reader.u64().with_context(|| format!("Truncated extended size of '{}' box: only {} bytes left in parent", box_type, available))?, 16),
            | size => (u64::from(size), 8)
        };
        let user_type = if box_type == b"uuid"
        {
            header_size += 16;
            Some(reader.array().with_context(|| format!("Truncated user type of 'uuid' box: only {} bytes left in parent", available))?)
        }
        else
        {
            None
        };

        if size < header_size
        {
            return Err(anyhow!("Invalid size {} of '{}' box (smaller than its {}-byte header)", size, box_type, header_size));
        }
        if size > available
        {
            return Err(anyhow!("'{}' box extends beyond its parent (size: {}, available: {})", box_type, size, available));
        }

        Ok(BoxHeader { box_type, user_type, size, header_size })
    }

    /// Decodes a leaf payload with the decoder for `box_type` in a parent of `parent_type`
    ///
    /// Returns `None` if the type has no decoder in this context. Defects that do not prevent decoding are added to
    /// `problems`. `mean` and `name` use the iTunes layout only inside a freeform `----` item; elsewhere, such as
    /// QuickTime user data, their layout differs and they stay opaque.
    fn decode_leaf(box_type: &FourCc, parent_type: Option<&FourCc>, data: &[u8], problems: &mut Vec<String>) -> Option<Result<IsobmffContent>>
    {
        let in_freeform_item = parent_type.is_some_and(|parent| *parent == b"----");
        let content = match box_type.as_bytes()
        {
            | b"ftyp" | b"styp" => FileTypeBox::parse(data, problems).map(IsobmffContent::FileType),
            | b"mvhd" => MovieHeaderBox::parse(data, problems).map(IsobmffContent::MovieHeader),
            | b"tkhd" => TrackHeaderBox::parse(data, problems).map(IsobmffContent::TrackHeader),
            | b"mdhd" => MediaHeaderBox::parse(data, problems).map(IsobmffContent::MediaHeader),
            | b"hdlr" => HandlerBox::parse(data, problems).map(IsobmffContent::Handler),
            | b"vmhd" => VideoMediaHeaderBox::parse(data, problems).map(IsobmffContent::VideoMediaHeader),
            | b"smhd" => SoundMediaHeaderBox::parse(data, problems).map(IsobmffContent::SoundMediaHeader),
            | b"nmhd" => NullMediaHeaderBox::parse(data, problems).map(IsobmffContent::NullMediaHeader),
            | b"stsd" => SampleDescriptionBox::parse(data).map(IsobmffContent::SampleDescription),
            | b"stts" => TimeToSampleBox::parse(data, problems).map(IsobmffContent::TimeToSample),
            | b"ctts" => CompositionOffsetBox::parse(data, problems).map(IsobmffContent::CompositionOffset),
            | b"stsc" => SampleToChunkBox::parse(data, problems).map(IsobmffContent::SampleToChunk),
            | b"stsz" => SampleSizeBox::parse(data, problems).map(IsobmffContent::SampleSize),
            | b"stz2" => SampleSizeBox::parse_compact(data, problems).map(IsobmffContent::SampleSize),
            | b"stco" => ChunkOffsetBox::parse(data, problems).map(IsobmffContent::ChunkOffset),
            | b"co64" => ChunkOffsetBox::parse_64(data, problems).map(IsobmffContent::ChunkOffset),
            | b"stss" => SyncSampleBox::parse(data, problems).map(IsobmffContent::SyncSample),
            | b"elst" => EditListBox::parse(data, problems).map(IsobmffContent::EditList),
            | b"url " => UrlEntryBox::parse(data, problems).map(IsobmffContent::UrlEntry),
            | b"urn " => UrnEntryBox::parse(data, problems).map(IsobmffContent::UrnEntry),
            | b"chap" => ChapterBox::parse(data, problems).map(IsobmffContent::Chapter),
            | b"mean" if in_freeform_item == true => MetadataMeanBox::parse(data, problems).map(IsobmffContent::MetadataMean),
            | b"name" if in_freeform_item == true => MetadataNameBox::parse(data, problems).map(IsobmffContent::MetadataName),
            | _ => return None
        };
        Some(content)
    }
}

/// Validated box header
#[derive(Debug)]
struct BoxHeader
{
    box_type:    FourCc,
    user_type:   Option<[u8; 16]>,
    size:        u64,
    header_size: u64
}

/// Position of a list of sibling boxes in the box tree
#[derive(Debug, Clone, Copy)]
struct Scope<'a>
{
    /// Diagnostic path of the parent box, empty at top level
    path:        &'a str,
    /// Type of the parent box, `None` at top level
    parent_type: Option<FourCc>,
    /// Nesting depth of the sibling boxes
    depth:       usize
}

impl Scope<'_>
{
    /// Scope of the top-level boxes of a file
    const TOP_LEVEL: Scope<'static> = Scope { path: "", parent_type: None, depth: 0 };
}

/// Formats a 16-byte UUID in the canonical 8-4-4-4-12 hexadecimal form
fn format_uuid(bytes: &[u8; 16]) -> String
{
    let hex: String = bytes.iter().map(|byte| format!("{:02x}", byte)).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// Writes the header and box structure sections of a dissected ISOBMFF file selected by `options`
///
/// # Errors
///
/// Returns an error if writing fails
pub fn render_boxes(boxes: &[IsobmffBox], options: &DissectOptions, out: &mut dyn Write) -> Result<()>
{
    if options.show_header == true
    {
        writeln!(out, "\n{}", "ISO Base Media File Format Header:".bright_cyan().bold())?;
        if let Some(ftyp) = boxes.first() &&
            ftyp.box_type == b"ftyp"
        {
            writeln!(out, "{}", ftyp)?;
        }
        writeln!(out)?;
    }

    if options.show_data == true
    {
        writeln!(out, "{}\n", "Box Structure:".bright_cyan().bold())?;
        for isobmff_box in boxes
        {
            write!(out, "{}", VerboseBoxDisplay { box_ref: isobmff_box, verbose: options.show_verbose, show_dump: options.show_dump })?;
        }
    }
    Ok(())
}

impl MediaDissector for IsobmffDissector
{
    fn media_type(&self) -> &'static str
    {
        "ISOBMFF"
    }

    fn name(&self) -> &'static str
    {
        "ISO Base Media File Format Dissector"
    }

    fn dissect(&self, source: &mut dyn ReadSeek, _options: &DissectOptions, session: &mut DissectSession) -> Result<DissectedFormat>
    {
        let file_size = source_len(source)?;
        let boxes = Self::parse_boxes(source, 0, file_size, Scope::TOP_LEVEL, session).context("Failed to read ISOBMFF boxes")?;
        check_tracks(&boxes, file_size, &mut session.report);
        Ok(DissectedFormat::Isobmff(boxes))
    }

    fn can_handle(&self, source: &mut dyn ReadSeek) -> Result<bool>
    {
        let file_len = source_len(source)?;
        let mut offset = 0;

        // A valid structure-defining box must appear within the first few boxes; only boxes that legitimately
        // precede one may be skipped, so arbitrary data with plausible sizes is not mistaken for ISOBMFF
        for _ in 0..DETECTION_BOX_LIMIT
        {
            let available = file_len.saturating_sub(offset);
            let header_bytes = Self::read_bytes(source, offset, available.min(MAX_HEADER_SIZE))?;
            let Ok(header) = Self::parse_box_header(&header_bytes, available)
            else
            {
                return Ok(false);
            };

            if matches!(header.box_type.as_bytes(), b"ftyp" | b"styp" | b"moov" | b"moof" | b"sidx")
            {
                return Ok(true);
            }
            else if matches!(header.box_type.as_bytes(), b"free" | b"skip" | b"wide" | b"mdat" | b"uuid") == false
            {
                return Ok(false);
            }
            offset += header.size;
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        limits::{Budget, DissectLimits},
        test_fixtures::{ftyp, full_box_payload, isobmff_box, raw_box_header, sample_isobmff_file}
    };

    /// Runs the box walker over a whole in-memory file with custom limits
    fn walk_with_limits(bytes: &[u8], limits: DissectLimits) -> (Vec<IsobmffBox>, DissectSession)
    {
        let mut session = DissectSession { budget: Budget::new(limits), ..DissectSession::default() };
        let boxes = IsobmffDissector::parse_boxes(&mut Cursor::new(bytes), 0, bytes.len() as u64, Scope::TOP_LEVEL, &mut session).unwrap();
        (boxes, session)
    }

    /// Runs the box walker over a whole in-memory file with default limits
    fn walk(bytes: &[u8]) -> (Vec<IsobmffBox>, DissectSession)
    {
        walk_with_limits(bytes, DissectLimits::default())
    }

    /// Returns the kinds and paths of all diagnostics
    fn diagnostics(session: &DissectSession) -> Vec<(DiagnosticKind, &str)>
    {
        session.report.diagnostics().iter().map(|d| (d.kind, d.path.as_str())).collect()
    }

    /// Asserts that `bytes` after the standard `ftyp` produce one malformed diagnostic at `path`, keeping `ftyp`
    fn assert_malformed_after_ftyp(suffix: &[u8], path: &str)
    {
        let (boxes, session) = walk(&after_ftyp(suffix));
        assert_eq!(boxes[0].box_type, b"ftyp");
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, path)], "suffix {:02X?}", suffix);
    }

    /// Appends `suffix` to the standard `ftyp` box
    fn after_ftyp(suffix: &[u8]) -> Vec<u8>
    {
        let mut bytes = ftyp();
        bytes.extend(suffix);
        bytes
    }

    /// Returns all boxes in `boxes` and their descendants, depth first
    fn flatten(boxes: &[IsobmffBox]) -> Vec<&IsobmffBox>
    {
        boxes.iter().flat_map(|isobmff_box| std::iter::once(isobmff_box).chain(flatten(&isobmff_box.children))).collect()
    }

    #[test]
    fn test_walk_valid_siblings_and_children()
    {
        let moov = isobmff_box(b"moov", &isobmff_box(b"free", &[1, 2]));
        let (boxes, session) = walk(&after_ftyp(&moov));

        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[1].box_type, b"moov");
        assert_eq!(boxes[1].children.len(), 1);
        assert_eq!(boxes[1].children[0].offset, 28);
        assert_eq!(boxes[1].children[0].data, [1, 2]);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_walk_size_zero_extends_to_parent_end()
    {
        let mut suffix = raw_box_header(0, b"free", None);
        suffix.extend([0; 4]);
        let (boxes, _) = walk(&after_ftyp(&suffix));

        assert_eq!(boxes[1].size, 12);
        assert_eq!(boxes[1].header_size, 8);
    }

    #[test]
    fn test_walk_valid_largesize()
    {
        let mut suffix = raw_box_header(1, b"free", Some(20));
        suffix.extend([0; 4]);
        let (boxes, _) = walk(&after_ftyp(&suffix));

        assert_eq!(boxes[1].size, 20);
        assert_eq!(boxes[1].header_size, 16);
    }

    #[test]
    fn test_walk_truncated_headers_are_malformed()
    {
        for len in 1..8
        {
            assert_malformed_after_ftyp(&raw_box_header(8, b"free", None)[..len], "?");
        }
        for len in 8..16
        {
            assert_malformed_after_ftyp(&raw_box_header(1, b"free", Some(16))[..len], "free");
        }
    }

    #[test]
    fn test_walk_size_smaller_than_header_is_malformed()
    {
        for size in 2..8
        {
            assert_malformed_after_ftyp(&raw_box_header(size, b"free", None), "free");
        }
        for largesize in [0, 8, 15]
        {
            assert_malformed_after_ftyp(&raw_box_header(1, b"free", Some(largesize)), "free");
        }
    }

    #[test]
    fn test_walk_overflowing_largesize_is_malformed()
    {
        // Review probe overflow-size: previously panicked in debug and wrapped in release
        assert_malformed_after_ftyp(&raw_box_header(1, b"free", Some(u64::MAX)), "free");
    }

    #[test]
    fn test_walk_box_beyond_file_end_is_malformed()
    {
        assert_malformed_after_ftyp(&raw_box_header(100, b"free", None), "free");
    }

    #[test]
    fn test_walk_invalid_child_stops_only_its_parent()
    {
        // The child claims 24 bytes but its parent holds 16; it must not consume the parent's next sibling
        let mut bytes = raw_box_header(24, b"moov", None);
        bytes.extend(raw_box_header(24, b"free", None));
        bytes.extend([0; 8]);
        bytes.extend(isobmff_box(b"skip", &[0; 8]));
        let (boxes, session) = walk(&after_ftyp(&bytes));

        let types: Vec<String> = boxes.iter().map(|b| b.box_type.to_string()).collect();
        assert_eq!(types, ["ftyp", "moov", "skip"]);
        assert!(boxes[1].children.is_empty());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "moov/free")]);
        assert_eq!(session.report.diagnostics()[0].offset, 28);
    }

    #[test]
    fn test_walk_undecodable_leaf_is_kept_between_good_siblings()
    {
        // Review probe mvhd-bad: a two-byte mvhd used to be shown as successfully dissected
        let moov = [isobmff_box(b"free", &[]), isobmff_box(b"mvhd", &[0, 0]), isobmff_box(b"free", &[])].concat();
        let (boxes, session) = walk(&after_ftyp(&isobmff_box(b"moov", &moov)));

        assert_eq!(boxes[1].children.len(), 3);
        assert!(boxes[1].children[1].content.is_none());
        assert_eq!(boxes[1].children[1].data, [0, 0]);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "moov/mvhd")]);
    }

    #[test]
    fn test_walk_undecodable_itunes_value_is_malformed()
    {
        // Type 21 is a signed integer, which cannot be 3 bytes wide
        let tempo = isobmff_box(b"tmpo", &isobmff_box(b"data", &[0, 0, 0, 21, 0, 0, 0, 0, 1, 2, 3]));
        let (_, session) = walk(&after_ftyp(&isobmff_box(b"ilst", &tempo)));
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "ilst/tmpo/data")]);
    }

    #[test]
    fn test_walk_excessive_nesting_is_limited()
    {
        let mut bytes = isobmff_box(b"free", &[]);
        for _ in 0..=DissectLimits::default().max_box_depth + 1
        {
            bytes = isobmff_box(b"moov", &bytes);
        }
        let (_, session) = walk(&bytes);
        assert_eq!(session.report.diagnostics().len(), 1);
        assert_eq!(session.report.diagnostics()[0].kind, DiagnosticKind::LimitExceeded);
    }

    #[test]
    fn test_walk_truncated_track_header_is_malformed()
    {
        // Review probe tkhd-short-v0: previously panicked while reading width and height
        let (boxes, session) = walk(&after_ftyp(&isobmff_box(b"tkhd", &[0; 76])));
        assert!(boxes[1].content.is_none());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "tkhd")]);
    }

    #[test]
    fn test_walk_zero_sized_sample_entries_are_malformed()
    {
        // Review probe stsd-zero: previously produced three identical entries from one header
        let payload = full_box_payload(0, 0, &[&3u32.to_be_bytes()[..], &raw_box_header(0, b"avc1", None)].concat());
        let (boxes, session) = walk(&after_ftyp(&isobmff_box(b"stsd", &payload)));
        assert!(boxes[1].content.is_none());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "stsd")]);
    }

    #[test]
    fn test_walk_node_limit_is_reported_once()
    {
        let bytes: Vec<u8> = (0..5).flat_map(|_| isobmff_box(b"free", &[])).collect();
        let (boxes, session) = walk_with_limits(&bytes, DissectLimits { max_nodes: 5, ..DissectLimits::default() });
        assert_eq!(boxes.len(), 5);
        assert!(session.report.diagnostics().is_empty());

        let (boxes, session) = walk_with_limits(&bytes, DissectLimits { max_nodes: 4, ..DissectLimits::default() });
        assert_eq!(boxes.len(), 4);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::LimitExceeded, "free")]);
    }

    #[test]
    fn test_walk_byte_limit_skips_later_payloads()
    {
        let mut bytes = isobmff_box(b"free", &[1; 6]);
        bytes.extend(isobmff_box(b"free", &[2; 6]));
        bytes.extend(isobmff_box(b"free", &[3; 6]));
        let (boxes, session) = walk_with_limits(&bytes, DissectLimits { max_retained_bytes: 10, ..DissectLimits::default() });

        assert_eq!(boxes.len(), 3);
        assert_eq!(boxes[0].data, [1; 6]);
        assert!(boxes[1].data.is_empty());
        assert!(boxes[2].data.is_empty());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::LimitExceeded, "free")]);
    }

    #[test]
    fn test_walk_sample_file_decodes_every_typed_box()
    {
        let (boxes, session) = walk(&sample_isobmff_file());
        let all = flatten(&boxes);
        let decoded: Vec<String> = all.iter().filter(|b| b.content.is_some() || b.itunes_content.is_some()).map(|b| b.box_type.to_string()).collect();

        for expected in ["ftyp", "mvhd", "tkhd", "elst", "mdhd", "hdlr", "vmhd", "dref", "url ", "stsd", "stts", "stsc", "stsz", "stco", "meta", "\u{a9}nam"]
        {
            assert!(decoded.iter().any(|box_type| box_type == expected), "'{}' was not decoded; decoded: {:?}", expected, decoded);
        }
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());
    }

    /// Builds a `dref` payload: FullBox header, declared entry count, then `entries`
    fn dref_payload(declared: u32, entries: &[u8]) -> Vec<u8>
    {
        full_box_payload(0, 0, &[&declared.to_be_bytes()[..], entries].concat())
    }

    /// Builds a self-contained `url ` data entry
    fn url_entry() -> Vec<u8>
    {
        isobmff_box(b"url ", &full_box_payload(0, 1, &[]))
    }

    #[test]
    fn test_dref_prefix_is_decoded_and_entries_counted()
    {
        let entries = [url_entry(), isobmff_box(b"urn ", &full_box_payload(0, 0, b"name\0"))].concat();
        let (boxes, session) = walk(&isobmff_box(b"dref", &dref_payload(2, &entries)));

        assert!(matches!(&boxes[0].content, Some(IsobmffContent::DataReference(dref)) if dref.entry_count == 2));
        assert_eq!(boxes[0].children.len(), 2);
        assert_eq!(boxes[0].data.len(), 8);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_dref_count_mismatch_is_malformed()
    {
        // Review probe dref-count: 99 declared entries, one present
        let (boxes, session) = walk(&isobmff_box(b"dref", &dref_payload(99, &url_entry())));

        assert_eq!(boxes[0].children.len(), 1);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "dref")]);
        assert!(session.report.diagnostics()[0].message.contains("declares 99 entries but contains 1"));
    }

    #[test]
    fn test_empty_dref_is_valid()
    {
        let (boxes, session) = walk(&isobmff_box(b"dref", &dref_payload(0, &[])));
        assert!(boxes[0].children.is_empty());
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_short_container_prefixes_are_malformed_without_children()
    {
        for len in 0..8
        {
            let (boxes, session) = walk(&isobmff_box(b"dref", &[0; 8][..len]));
            assert!(boxes[0].children.is_empty());
            assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "dref")], "dref payload length {}", len);
        }
        for len in 0..6
        {
            let (_, session) = walk(&isobmff_box(b"ipro", &[0; 6][..len]));
            assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "ipro")], "ipro payload length {}", len);
        }
    }

    #[test]
    fn test_ipro_children_start_after_prefix()
    {
        // Review probe ipro-empty: FullBox header and a zero count, previously misread as a truncated child header
        let (boxes, session) = walk(&isobmff_box(b"ipro", &[0; 6]));
        assert!(matches!(&boxes[0].content, Some(IsobmffContent::ItemProtection(ipro)) if ipro.protection_count == 0));
        assert!(session.report.diagnostics().is_empty());

        let payload = [&[0, 0, 0, 0, 0, 1][..], &isobmff_box(b"sinf", &isobmff_box(b"frma", b"avc1"))].concat();
        let (boxes, session) = walk(&isobmff_box(b"ipro", &payload));
        assert_eq!(boxes[0].children[0].box_type, b"sinf");
        assert_eq!(boxes[0].children[0].children[0].box_type, b"frma");
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_quicktime_meta_children_start_at_payload()
    {
        // Review probe meta-quicktime: hdlr directly inside meta, previously misaligned by four bytes
        let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"mdta", &[0; 12], b"\0"].concat()));
        let (boxes, session) = walk(&isobmff_box(b"meta", &hdlr));

        assert!(matches!(boxes[0].content, Some(IsobmffContent::Meta(MetaBox::QuickTime))));
        assert_eq!(boxes[0].children[0].box_type, b"hdlr");
        assert!(boxes[0].children[0].content.is_some());
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_empty_meta_is_malformed()
    {
        // Review probe empty-meta: previously accepted without its FullBox header
        let (_, session) = walk(&isobmff_box(b"meta", &[]));
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "meta")]);
    }

    #[test]
    fn test_uuid_user_type_is_part_of_header()
    {
        // Review probe uuid: the user type used to be dumped as payload
        let user_type: Vec<u8> = (0..16).collect();
        let (boxes, session) = walk(&isobmff_box(b"uuid", &[&user_type[..], b"abcd"].concat()));

        assert_eq!(boxes[0].header_size, 24);
        assert_eq!(boxes[0].user_type.map(|bytes| bytes.to_vec()), Some(user_type));
        assert_eq!(boxes[0].data, b"abcd");
        assert!(session.report.diagnostics().is_empty());
        assert_eq!(format_uuid(&boxes[0].user_type.unwrap()), "00010203-0405-0607-0809-0a0b0c0d0e0f");
    }

    #[test]
    fn test_extended_size_uuid_header_is_32_bytes()
    {
        let bytes = [raw_box_header(1, b"uuid", Some(36)), vec![7; 16], b"abcd".to_vec()].concat();
        let (boxes, session) = walk(&bytes);

        assert_eq!(boxes[0].header_size, 32);
        assert_eq!(boxes[0].data, b"abcd");
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_truncated_uuid_user_type_is_malformed()
    {
        for user_type_len in 0..16
        {
            let (boxes, session) = walk(&isobmff_box(b"uuid", &vec![0; user_type_len]));
            assert!(boxes.is_empty());
            assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "uuid")], "user type length {}", user_type_len);
        }
    }

    #[test]
    fn test_binary_item_keys_stay_distinct()
    {
        let value = |text: &[u8]| isobmff_box(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0][..], text].concat());
        let items = [isobmff_box(&[0, 0, 0, 1], &value(b"one")), isobmff_box(&[0, 0, 0, 2], &value(b"two"))].concat();
        let (boxes, session) = walk(&isobmff_box(b"ilst", &items));

        let types: Vec<String> = boxes[0].children.iter().map(|item| item.box_type.to_string()).collect();
        assert_eq!(types, ["\\x00\\x00\\x00\\x01", "\\x00\\x00\\x00\\x02"]);
        assert!(boxes[0].children.iter().all(|item| item.itunes_content.is_some()));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_item_codes_outside_ilst_are_leaves()
    {
        // QuickTime user data text: 16-bit length, 16-bit language, text; not an iTunes item with children
        let text = isobmff_box(b"\xA9nam", &[0, 5, 0x55, 0xC4, b'T', b'i', b't', b'l', b'e']);
        let (boxes, session) = walk(&isobmff_box(b"udta", &text));

        let item = &boxes[0].children[0];
        assert!(item.is_container == false);
        assert!(item.children.is_empty());
        assert_eq!(item.data.len(), 9);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_name_and_mean_use_itunes_layout_only_in_freeform_items()
    {
        let name = isobmff_box(b"name", &full_box_payload(0, 0, b"KEY"));
        let freeform = isobmff_box(b"----", &[isobmff_box(b"mean", &full_box_payload(0, 0, b"com.apple.iTunes")), name.clone()].concat());

        let (boxes, _) = walk(&isobmff_box(b"ilst", &freeform));
        assert!(boxes[0].children[0].children.iter().all(|child| child.content.is_some()));

        let (boxes, session) = walk(&isobmff_box(b"udta", &name));
        assert!(boxes[0].children[0].content.is_none());
        assert!(session.report.diagnostics().is_empty());
    }

    /// Returns whether the deepest first box of `boxes` was decoded, and the kinds of all diagnostics
    fn outcome(bytes: &[u8]) -> (bool, Vec<DiagnosticKind>)
    {
        let (boxes, session) = walk(bytes);
        let mut target = &boxes[0];
        while let Some(child) = target.children.first()
        {
            target = child;
        }
        (target.content.is_some(), session.report.diagnostics().iter().map(|d| d.kind).collect())
    }

    #[test]
    fn test_decoder_outcomes_through_dispatcher()
    {
        use DiagnosticKind::{Malformed, Unsupported};

        let hdlr = |name: &[u8]| full_box_payload(0, 0, &[&[0; 4][..], b"vide", &[0; 12], name].concat());
        let freeform = |child: Vec<u8>| isobmff_box(b"ilst", &isobmff_box(b"----", &child));
        let cases: Vec<(&str, Vec<u8>, bool, Vec<DiagnosticKind>)> = vec![
            ("ftyp valid", isobmff_box(b"ftyp", b"isom\0\0\0\0isom"), true, vec![]),
            ("ftyp truncated", isobmff_box(b"ftyp", b"isom"), false, vec![Malformed]),
            ("ftyp partial brand", isobmff_box(b"ftyp", b"isom\0\0\0\0is"), true, vec![Malformed]),
            ("mvhd short", isobmff_box(b"mvhd", &[0; 28]), false, vec![Malformed]),
            ("mvhd version 2", isobmff_box(b"mvhd", &full_box_payload(2, 0, &[0; 108])), false, vec![Unsupported]),
            ("tkhd version 2", isobmff_box(b"tkhd", &full_box_payload(2, 0, &[0; 92])), false, vec![Unsupported]),
            ("mdhd bad language", isobmff_box(b"mdhd", &full_box_payload(0, 0, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0xE8, 0, 0, 0, 0, 0x7C, 0, 0, 0])), true, vec![
                Malformed,
            ]),
            ("hdlr valid", isobmff_box(b"hdlr", &hdlr(b"Video\0")), true, vec![]),
            ("hdlr unterminated", isobmff_box(b"hdlr", &hdlr(b"Video")), true, vec![Malformed]),
            ("vmhd wrong flags", isobmff_box(b"vmhd", &full_box_payload(0, 0, &[0; 8])), true, vec![Malformed]),
            ("smhd version 1", isobmff_box(b"smhd", &full_box_payload(1, 0, &[0; 4])), false, vec![Unsupported]),
            ("nmhd truncated", isobmff_box(b"nmhd", &[0; 3]), false, vec![Malformed]),
            ("url located", isobmff_box(b"url ", &full_box_payload(0, 0, b"file.mp4\0")), true, vec![]),
            ("url unterminated", isobmff_box(b"url ", &full_box_payload(0, 0, b"file.mp4")), true, vec![Malformed]),
            ("urn version 1", isobmff_box(b"urn ", &full_box_payload(1, 0, b"n\0")), false, vec![Unsupported]),
            ("chap partial id", isobmff_box(b"chap", &[0, 0, 0, 2, 0]), true, vec![Malformed]),
            ("mean invalid utf-8", freeform(isobmff_box(b"mean", &full_box_payload(0, 0, b"\xFF"))), true, vec![Malformed]),
            ("name version 1", freeform(isobmff_box(b"name", &full_box_payload(1, 0, b"KEY"))), false, vec![Unsupported]),
            ("dref version 1", isobmff_box(b"dref", &full_box_payload(1, 0, &[0; 4])), false, vec![Unsupported]),
            ("ipro version 1", isobmff_box(b"ipro", &full_box_payload(1, 0, &[0; 2])), false, vec![Unsupported]),
            ("meta version 1", isobmff_box(b"meta", &full_box_payload(1, 0, &[])), false, vec![Unsupported]),
            ("styp valid", isobmff_box(b"styp", b"msdh\0\0\0\0msdh"), true, vec![]),
        ];

        for (name, bytes, decoded, kinds) in cases
        {
            assert_eq!(outcome(&bytes), (decoded, kinds), "{}", name);
        }
    }
}
