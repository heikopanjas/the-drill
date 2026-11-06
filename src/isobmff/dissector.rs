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
    isobmff::{r#box::IsobmffBox, content::*, itunes_metadata::ItunesMetadata},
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
        if verbose == false && matches!(self.box_type.as_str(), "mdat" | "free" | "stts" | "stsc" | "stsz" | "stco" | "co64" | "ctts")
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
        else if matches!(self.box_type.as_str(), "ftyp" | "mdat")
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info.yellow(), self.size)?;
        }
        else
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info, self.size)?;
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
            let hexdump = if self.box_type == "covr" || (self.box_type == "data" && self.data.len() > 1024)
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

impl IsobmffDissector
{
    /// Convert box type bytes to string, handling MacRoman encoding
    /// In iTunes metadata, 0xA9 (MacRoman ©) is replaced with '@' for display
    fn box_type_to_string(bytes: &[u8]) -> String
    {
        bytes
            .iter()
            .map(|&b| {
                if b == 0xA9
                {
                    '©' // Keep the © symbol
                }
                else if b.is_ascii_graphic() || b == b' '
                {
                    b as char
                }
                else
                {
                    '?' // Replace other non-printable characters
                }
            })
            .collect()
    }

    /// Check if a box is an iTunes metadata box (should have 'data' child)
    fn is_itunes_metadata_box(box_type: &str) -> bool
    {
        // iTunes metadata boxes: text boxes with ©, other known metadata boxes
        box_type.starts_with('©') ||
            matches!(
                box_type,
                "trkn" |
                    "disk" |
                    "tmpo" |
                    "covr" |
                    "aART" |
                    "----" |
                    "gnre" |
                    "hdvd" |
                    "pgap" |
                    "pcst" |
                    "cpil" |
                    "rtng" |
                    "stik" |
                    "tven" |
                    "tves" |
                    "tvnn" |
                    "tvsh" |
                    "tvsn" |
                    "apID" |
                    "akID" |
                    "atID" |
                    "cnID" |
                    "geID" |
                    "plID" |
                    "sfID" |
                    "soaa" |
                    "soal" |
                    "soar" |
                    "soco" |
                    "sonm" |
                    "sosn" |
                    "xid " |
                    "keyw" |
                    "catg" |
                    "purl" |
                    "egid" |
                    "desc" |
                    "ldes" |
                    "sdes"
            )
    }

    /// Walks the boxes between `start_offset` and `end_offset` of `file`
    ///
    /// Every header and box must lie completely inside the parent range; sizes are checked against the bytes
    /// available in the parent before any offset arithmetic, so oversized or overflowing sizes cannot wrap. An invalid
    /// header ends the walk of its parent with a malformed diagnostic, because the next sibling cannot be located;
    /// boxes before it and the siblings of the parent are kept. Nesting beyond the depth limit and boxes beyond the
    /// node limit are not walked, and leaf payloads beyond the retained-byte limit are not read; each limit is
    /// reported once. Payloads that fail to decode are kept raw and reported as malformed.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn parse_boxes(
        file: &mut dyn ReadSeek, start_offset: u64, end_offset: u64, depth: usize, parent_path: &str, session: &mut DissectSession
    ) -> Result<Vec<IsobmffBox>>
    {
        let max_depth = session.budget.limits().max_box_depth;
        if depth > max_depth
        {
            session.limit_exceeded(parent_path, start_offset, format!("Box nesting depth limit of {} reached; deeper boxes are not dissected", max_depth));
            return Ok(Vec::new());
        }

        let mut boxes = Vec::new();
        let mut current_offset = start_offset;

        while current_offset < end_offset
        {
            let available = end_offset - current_offset;
            let header = Self::read_header_bytes(file, current_offset, available)?;
            let box_path = Self::child_path(parent_path, &header.get(4..8).map_or_else(|| "?".to_string(), Self::box_type_to_string));

            let (box_type, box_size, header_size) = match Self::parse_box_header(&header, available)
            {
                | Ok(parsed) => parsed,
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

            let mut isobmff_box = IsobmffBox::new(current_offset, box_type.clone(), box_size, header_size);

            // Parse container contents or read data
            if isobmff_box.is_container == true
            {
                let mut content_start = current_offset + header_size;
                let content_end = current_offset + box_size;

                // Special handling for FullBox containers - they have version/flags (4 bytes) before children
                // meta: just version/flags
                // dref: version/flags + entry_count (8 bytes total)
                if isobmff_box.box_type == "meta" && content_end - content_start >= 4
                {
                    content_start += 4; // Skip version (1 byte) + flags (3 bytes)
                }
                else if isobmff_box.box_type == "dref" && content_end - content_start >= 8
                {
                    content_start += 8; // Skip version/flags (4 bytes) + entry_count (4 bytes)
                }

                isobmff_box.children = Self::parse_boxes(file, content_start, content_end, depth + 1, &box_path, session)?;

                // Parse iTunes metadata if this is a metadata box with a 'data' child
                if Self::is_itunes_metadata_box(&box_type) &&
                    let Some(data_box) = isobmff_box.children.iter().find(|child| child.box_type == "data") &&
                    data_box.data.is_empty() == false
                {
                    match ItunesMetadata::parse(&box_type, &data_box.data)
                    {
                        | Ok(metadata) => isobmff_box.itunes_content = Some(metadata),
                        | Err(error) => session.report.push(DiagnosticKind::Malformed, &format!("{}/data", box_path), data_box.offset, error)
                    }
                }
            }
            else
            {
                // Read box data for leaf boxes (but limit very large boxes like mdat)
                let data_size = isobmff_box.data_size();

                // Only read data for smaller boxes (skip large media data) while the retained-byte budget allows it
                if data_size > 0 && data_size <= 1024 * 1024
                {
                    match session.budget.charge_bytes(data_size)
                    {
                        | Err(error) => session.limit_exceeded(&box_path, current_offset, error),
                        | Ok(()) =>
                        {
                            file.seek(SeekFrom::Start(current_offset + header_size))?;
                            let mut data = vec![0u8; data_size as usize];
                            file.read_exact(&mut data).with_context(|| format!("Failed to read '{}' box data at 0x{:08X}", box_type, current_offset))?;
                            isobmff_box.data = data;

                            match Self::decode_leaf(&box_type, &isobmff_box.data)
                            {
                                | Some(Ok(content)) => isobmff_box.content = Some(content),
                                | Some(Err(error)) => session.report.push(DiagnosticKind::Malformed, &box_path, current_offset, error),
                                | None =>
                                {}
                            }
                        }
                    }
                }
            }

            boxes.push(isobmff_box);
            current_offset += box_size;
        }

        Ok(boxes)
    }

    /// Returns the diagnostic path of a child box
    fn child_path(parent_path: &str, box_type: &str) -> String
    {
        if parent_path.is_empty() == true
        {
            box_type.to_string()
        }
        else
        {
            format!("{}/{}", parent_path, box_type)
        }
    }

    /// Reads the header bytes at `offset`: 16 bytes, or fewer when the parent has fewer `available` bytes left
    ///
    /// # Errors
    ///
    /// Returns an error if seeking or reading fails
    fn read_header_bytes(file: &mut dyn ReadSeek, offset: u64, available: u64) -> Result<Vec<u8>>
    {
        let mut header = vec![0u8; available.min(16) as usize];
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut header).with_context(|| format!("Failed to read box header at 0x{:08X}", offset))?;
        Ok(header)
    }

    /// Validates a box header, returning its type, total size and header size
    ///
    /// `header` holds the bytes at the start of the box, and `available` is the number of bytes left in the parent; it
    /// bounds both the header and the declared size. Size 0 extends the box to the end of its parent, and size 1
    /// announces a 64-bit largesize.
    ///
    /// # Errors
    ///
    /// Returns an error if the header is truncated, or the size is smaller than the header or extends beyond the parent
    fn parse_box_header(header: &[u8], available: u64) -> Result<(String, u64, u64)>
    {
        require!(header.len() >= 8, Err(anyhow!("Truncated box header: only {} bytes left in parent", available)));

        let mut reader = ByteReader::new(header);
        let size_32 = reader.u32()?;
        let box_type = Self::box_type_to_string(&reader.array::<4>()?);

        let (box_size, header_size) = match size_32
        {
            | 0 => (available, 8),
            | 1 => (reader.u64().with_context(|| format!("Truncated extended size of '{}' box: only {} bytes left in parent", box_type, available))?, 16),
            | size => (u64::from(size), 8)
        };

        if box_size < header_size
        {
            return Err(anyhow!("Invalid size {} of '{}' box (smaller than its {}-byte header)", box_size, box_type, header_size));
        }
        if box_size > available
        {
            return Err(anyhow!("'{}' box extends beyond its parent (size: {}, available: {})", box_type, box_size, available));
        }

        Ok((box_type, box_size, header_size))
    }

    /// Decodes a leaf payload with the decoder for `box_type`, or returns `None` if the type has no decoder
    fn decode_leaf(box_type: &str, data: &[u8]) -> Option<Result<IsobmffContent>>
    {
        let content = match box_type
        {
            | "ftyp" => FileTypeBox::parse(data).map(IsobmffContent::FileType),
            | "mvhd" => MovieHeaderBox::parse(data).map(IsobmffContent::MovieHeader),
            | "tkhd" => TrackHeaderBox::parse(data).map(IsobmffContent::TrackHeader),
            | "mdhd" => MediaHeaderBox::parse(data).map(IsobmffContent::MediaHeader),
            | "hdlr" => HandlerBox::parse(data).map(IsobmffContent::Handler),
            | "vmhd" => VideoMediaHeaderBox::parse(data).map(IsobmffContent::VideoMediaHeader),
            | "smhd" => SoundMediaHeaderBox::parse(data).map(IsobmffContent::SoundMediaHeader),
            | "nmhd" => NullMediaHeaderBox::parse(data).map(IsobmffContent::NullMediaHeader),
            | "dref" => DataReferenceBox::parse(data).map(IsobmffContent::DataReference),
            | "stsd" => SampleDescriptionBox::parse(data).map(IsobmffContent::SampleDescription),
            | "stts" => TimeToSampleBox::parse(data).map(IsobmffContent::TimeToSample),
            | "stsc" => SampleToChunkBox::parse(data).map(IsobmffContent::SampleToChunk),
            | "stsz" => SampleSizeBox::parse(data).map(IsobmffContent::SampleSize),
            | "stco" => ChunkOffsetBox::parse(data).map(IsobmffContent::ChunkOffset),
            | "co64" => ChunkOffset64Box::parse(data).map(IsobmffContent::ChunkOffset64),
            | "elst" => EditListBox::parse(data).map(IsobmffContent::EditList),
            | "url " => UrlEntryBox::parse(data).map(IsobmffContent::UrlEntry),
            | "urn " => UrnEntryBox::parse(data).map(IsobmffContent::UrnEntry),
            | "chap" => ChapterBox::parse(data).map(IsobmffContent::Chapter),
            | "mean" => MetadataMeanBox::parse(data).map(IsobmffContent::MetadataMean),
            | "name" => MetadataNameBox::parse(data).map(IsobmffContent::MetadataName),
            | _ => return None
        };
        Some(content)
    }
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
            ftyp.box_type == "ftyp"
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
        let boxes = Self::parse_boxes(source, 0, file_size, 0, "", session).context("Failed to read ISOBMFF boxes")?;
        Ok(DissectedFormat::Isobmff(boxes))
    }

    fn can_handle(&self, header: &[u8]) -> bool
    {
        // Need at least 12 bytes to check for ftyp box
        if header.len() < 12
        {
            return false;
        }

        // Check for 'ftyp' box at start of file
        let box_type = String::from_utf8_lossy(&header[4..8]);

        if box_type == "ftyp"
        {
            // Additional validation: check major brand
            let major_brand = String::from_utf8_lossy(&header[8..12]);

            // Common ISOBMFF brands
            let valid_brands = [
                "isom", "iso2", "iso3", "iso4", "iso5", "iso6", "mp41", "mp42", "mp71", "M4A ", "M4V ", "M4P ", "M4B ", "qt  ", "mqt ", "3gp4", "3gp5", "3gp6",
                "3gp7", "3gp8", "3gp9", "3g2a", "3g2b", "3g2c", "mmp4", "avc1", "iso5", "MSNV", "dash", "msdh", "msix"
            ];

            return valid_brands.iter().any(|&b| major_brand == b);
        }

        false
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
        let boxes = IsobmffDissector::parse_boxes(&mut Cursor::new(bytes), 0, bytes.len() as u64, 0, "", &mut session).unwrap();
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
        assert_eq!(boxes[0].box_type, "ftyp");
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
        assert_eq!(boxes[1].box_type, "moov");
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

        let types: Vec<&str> = boxes.iter().map(|b| b.box_type.as_str()).collect();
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
        let decoded: Vec<&str> = all.iter().filter(|b| b.content.is_some() || b.itunes_content.is_some()).map(|b| b.box_type.as_str()).collect();

        for expected in ["ftyp", "mvhd", "tkhd", "elst", "mdhd", "hdlr", "vmhd", "url ", "stsd", "stts", "stsc", "stsz", "stco", "\u{a9}nam"]
        {
            assert!(decoded.contains(&expected), "'{}' was not decoded; decoded: {:?}", expected, decoded);
        }
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());
    }
}
