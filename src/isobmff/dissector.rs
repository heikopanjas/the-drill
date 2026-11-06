use std::{fmt, io::SeekFrom};

use anyhow::{Context, anyhow};
use owo_colors::OwoColorize;

use crate::{
    Result,
    cli::DissectOptions,
    isobmff::{r#box::IsobmffBox, content::*, itunes_metadata::ItunesMetadata},
    limits::Budget,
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

    /// Parse boxes from a seekable source between `start_offset` and `end_offset`
    ///
    /// Every header and box must lie completely inside the parent range; sizes are checked against the bytes
    /// available in the parent before any offset arithmetic, so oversized or overflowing sizes cannot wrap. Each box
    /// is charged to `budget`; leaf payloads beyond its retained-byte limit are not read.
    ///
    /// # Errors
    ///
    /// Returns an error on I/O failure, nesting beyond the depth limit, more boxes than the node limit, truncated
    /// headers, or sizes that are smaller than the header or extend beyond the parent
    fn parse_boxes(file: &mut dyn ReadSeek, start_offset: u64, end_offset: u64, depth: usize, budget: &mut Budget) -> Result<Vec<IsobmffBox>>
    {
        let max_depth = budget.limits().max_box_depth;
        require!(depth <= max_depth, Err(anyhow!("Maximum box nesting depth of {} exceeded at offset 0x{:08X}", max_depth, start_offset)));

        let mut boxes = Vec::new();
        let mut current_offset = start_offset;

        while current_offset < end_offset
        {
            let available = end_offset - current_offset;
            let (box_type, box_size, header_size) = Self::read_box_header(file, current_offset, available)?;
            budget.charge_node().with_context(|| format!("Stopped at '{}' box at 0x{:08X}", box_type, current_offset))?;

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

                isobmff_box.children = Self::parse_boxes(file, content_start, content_end, depth + 1, budget)?;

                // Parse iTunes metadata if this is a metadata box with a 'data' child
                if Self::is_itunes_metadata_box(&box_type)
                {
                    // Look for 'data' child box
                    if let Some(data_box) = isobmff_box.children.iter().find(|child| child.box_type == "data") &&
                        !data_box.data.is_empty()
                    {
                        match ItunesMetadata::parse(&box_type, &data_box.data)
                        {
                            | Ok(metadata) => isobmff_box.itunes_content = Some(metadata),
                            | Err(_) =>
                            {} // Ignore parsing errors for now
                        }
                    }
                }
            }
            else
            {
                // Read box data for leaf boxes (but limit very large boxes like mdat)
                let data_size = isobmff_box.data_size();

                // Only read data for smaller boxes (skip large media data) while the retained-byte budget allows it
                if data_size > 0 && data_size <= 1024 * 1024 && budget.charge_bytes(data_size).is_ok()
                {
                    file.seek(SeekFrom::Start(current_offset + header_size))?;

                    let mut data = vec![0u8; data_size as usize];
                    file.read_exact(&mut data).with_context(|| format!("Failed to read '{}' box data at 0x{:08X}", box_type, current_offset))?;

                    isobmff_box.data = data;

                    // Parse content for standard ISOBMFF boxes
                    isobmff_box.content = match box_type.as_str()
                    {
                        | "ftyp" => FileTypeBox::parse(&isobmff_box.data).ok().map(IsobmffContent::FileType),
                        | "mvhd" => MovieHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::MovieHeader),
                        | "tkhd" => TrackHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::TrackHeader),
                        | "mdhd" => MediaHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::MediaHeader),
                        | "hdlr" => HandlerBox::parse(&isobmff_box.data).ok().map(IsobmffContent::Handler),
                        | "vmhd" => VideoMediaHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::VideoMediaHeader),
                        | "smhd" => SoundMediaHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::SoundMediaHeader),
                        | "nmhd" => NullMediaHeaderBox::parse(&isobmff_box.data).ok().map(IsobmffContent::NullMediaHeader),
                        | "dref" => DataReferenceBox::parse(&isobmff_box.data).ok().map(IsobmffContent::DataReference),
                        | "stsd" => SampleDescriptionBox::parse(&isobmff_box.data).ok().map(IsobmffContent::SampleDescription),
                        | "stts" => TimeToSampleBox::parse(&isobmff_box.data).ok().map(IsobmffContent::TimeToSample),
                        | "stsc" => SampleToChunkBox::parse(&isobmff_box.data).ok().map(IsobmffContent::SampleToChunk),
                        | "stsz" => SampleSizeBox::parse(&isobmff_box.data).ok().map(IsobmffContent::SampleSize),
                        | "stco" => ChunkOffsetBox::parse(&isobmff_box.data).ok().map(IsobmffContent::ChunkOffset),
                        | "co64" => ChunkOffset64Box::parse(&isobmff_box.data).ok().map(IsobmffContent::ChunkOffset64),
                        | "elst" => EditListBox::parse(&isobmff_box.data).ok().map(IsobmffContent::EditList),
                        | "url " => UrlEntryBox::parse(&isobmff_box.data).ok().map(IsobmffContent::UrlEntry),
                        | "urn " => UrnEntryBox::parse(&isobmff_box.data).ok().map(IsobmffContent::UrnEntry),
                        | "chap" => ChapterBox::parse(&isobmff_box.data).ok().map(IsobmffContent::Chapter),
                        | "mean" => MetadataMeanBox::parse(&isobmff_box.data).ok().map(IsobmffContent::MetadataMean),
                        | "name" => MetadataNameBox::parse(&isobmff_box.data).ok().map(IsobmffContent::MetadataName),
                        | _ => None
                    };
                }
            }

            boxes.push(isobmff_box);
            current_offset += box_size;
        }

        Ok(boxes)
    }

    /// Reads and validates the box header at `offset`, returning its type, total size and header size
    ///
    /// `available` is the number of bytes left in the parent; it bounds both the header and the declared size.
    fn read_box_header(file: &mut dyn ReadSeek, offset: u64, available: u64) -> Result<(String, u64, u64)>
    {
        require!(available >= 8, Err(anyhow!("Truncated box header at 0x{:08X}: only {} bytes left in parent", offset, available)));

        file.seek(SeekFrom::Start(offset))?;
        let mut header = [0u8; 8];
        file.read_exact(&mut header).with_context(|| format!("Failed to read box header at 0x{:08X}", offset))?;

        let size_32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let box_type = Self::box_type_to_string(&header[4..8]);

        let (box_size, header_size) = match size_32
        {
            | 0 => (available, 8), // Box extends to the end of its parent
            | 1 =>
            {
                if available < 16
                {
                    return Err(anyhow!("Truncated extended size of '{}' box at 0x{:08X}: only {} bytes left in parent", box_type, offset, available));
                }
                let mut extended_size = [0u8; 8];
                file.read_exact(&mut extended_size).with_context(|| format!("Failed to read extended size at 0x{:08X}", offset))?;
                (u64::from_be_bytes(extended_size), 16)
            }
            | size => (u64::from(size), 8)
        };

        if box_size < header_size
        {
            return Err(anyhow!("Invalid size {} of '{}' box at 0x{:08X} (smaller than its {}-byte header)", box_size, box_type, offset, header_size));
        }
        if box_size > available
        {
            return Err(anyhow!("'{}' box at 0x{:08X} extends beyond parent (size: {}, available: {})", box_type, offset, box_size, available));
        }

        Ok((box_type, box_size, header_size))
    }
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

    fn dissect_with_options(&self, file: &mut dyn ReadSeek, options: &DissectOptions) -> Result<()>
    {
        let file_size = source_len(file)?;

        // Parse all boxes
        let mut budget = Budget::default();
        let boxes = Self::parse_boxes(file, 0, file_size, 0, &mut budget).context("Failed to parse ISOBMFF boxes")?;

        // Header information
        if options.show_header == true
        {
            println!("\n{}", "ISO Base Media File Format Header:".bright_cyan().bold());

            // Show ftyp box if present
            if let Some(ftyp) = boxes.first() &&
                ftyp.box_type == "ftyp"
            {
                println!("{}", ftyp);
            }

            println!();
        }

        // Boxes/structure information
        if options.show_data == true
        {
            println!("{}\n", "Box Structure:".bright_cyan().bold());

            for isobmff_box in &boxes
            {
                print!("{}", VerboseBoxDisplay { box_ref: isobmff_box, verbose: options.show_verbose, show_dump: options.show_dump });
            }
        }

        budget.print_notices();

        Ok(())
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
        limits::DissectLimits,
        test_fixtures::{ftyp, isobmff_box, raw_box_header, sample_isobmff_file}
    };

    /// Runs the box walker over a whole in-memory file
    fn walk(bytes: &[u8]) -> Result<Vec<IsobmffBox>>
    {
        walk_with_limits(bytes, DissectLimits::default())
    }

    /// Runs the box walker over a whole in-memory file with custom limits
    fn walk_with_limits(bytes: &[u8], limits: DissectLimits) -> Result<Vec<IsobmffBox>>
    {
        IsobmffDissector::parse_boxes(&mut Cursor::new(bytes), 0, bytes.len() as u64, 0, &mut Budget::new(limits))
    }

    /// Appends `suffix` to the standard `ftyp` box
    fn after_ftyp(suffix: &[u8]) -> Vec<u8>
    {
        let mut bytes = ftyp();
        bytes.extend(suffix);
        bytes
    }

    #[test]
    fn test_walk_valid_siblings_and_children()
    {
        let moov = isobmff_box(b"moov", &isobmff_box(b"free", &[1, 2]));
        let boxes = walk(&after_ftyp(&moov)).unwrap();

        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[1].box_type, "moov");
        assert_eq!(boxes[1].children.len(), 1);
        assert_eq!(boxes[1].children[0].offset, 28);
        assert_eq!(boxes[1].children[0].data, [1, 2]);
    }

    #[test]
    fn test_walk_size_zero_extends_to_parent_end()
    {
        let mut suffix = raw_box_header(0, b"free", None);
        suffix.extend([0; 4]);
        let boxes = walk(&after_ftyp(&suffix)).unwrap();

        assert_eq!(boxes[1].size, 12);
        assert_eq!(boxes[1].header_size, 8);
    }

    #[test]
    fn test_walk_valid_largesize()
    {
        let mut suffix = raw_box_header(1, b"free", Some(20));
        suffix.extend([0; 4]);
        let boxes = walk(&after_ftyp(&suffix)).unwrap();

        assert_eq!(boxes[1].size, 20);
        assert_eq!(boxes[1].header_size, 16);
    }

    #[test]
    fn test_walk_truncated_headers_error()
    {
        for len in 1..8
        {
            assert!(walk(&after_ftyp(&raw_box_header(8, b"free", None)[..len])).is_err(), "header length {} must be rejected", len);
        }
        for len in 8..16
        {
            assert!(walk(&after_ftyp(&raw_box_header(1, b"free", Some(16))[..len])).is_err(), "extended header length {} must be rejected", len);
        }
    }

    #[test]
    fn test_walk_size_smaller_than_header_errors()
    {
        for size in 2..8
        {
            assert!(walk(&after_ftyp(&raw_box_header(size, b"free", None))).is_err(), "size {} must be rejected", size);
        }
        for largesize in [0, 8, 15]
        {
            assert!(walk(&after_ftyp(&raw_box_header(1, b"free", Some(largesize)))).is_err(), "largesize {} must be rejected", largesize);
        }
    }

    #[test]
    fn test_walk_overflowing_largesize_errors()
    {
        assert!(walk(&after_ftyp(&raw_box_header(1, b"free", Some(u64::MAX)))).is_err());
    }

    #[test]
    fn test_walk_child_cannot_consume_sibling_bytes()
    {
        // The child claims 24 bytes but its parent only holds 16; the following sibling must not be consumed
        let mut moov = raw_box_header(24, b"moov", None);
        moov.extend(raw_box_header(24, b"free", None));
        moov.extend(isobmff_box(b"free", &[0; 8]));
        assert!(walk(&after_ftyp(&moov)).is_err());
    }

    #[test]
    fn test_walk_box_beyond_file_end_errors()
    {
        assert!(walk(&after_ftyp(&raw_box_header(100, b"free", None))).is_err());
    }

    #[test]
    fn test_walk_excessive_nesting_errors()
    {
        let mut bytes = isobmff_box(b"free", &[]);
        for _ in 0..=DissectLimits::default().max_box_depth + 1
        {
            bytes = isobmff_box(b"moov", &bytes);
        }
        assert!(walk(&bytes).is_err());
    }

    #[test]
    fn test_walk_truncated_track_header_is_not_decoded()
    {
        // Review probe tkhd-short-v0: previously panicked while reading width and height
        let boxes = walk(&after_ftyp(&isobmff_box(b"tkhd", &[0; 76]))).unwrap();
        assert!(boxes[1].content.is_none());
    }

    #[test]
    fn test_walk_zero_sized_sample_entries_are_not_decoded()
    {
        // Review probe stsd-zero: previously produced three identical entries from one header
        let mut payload = vec![0, 0, 0, 0];
        payload.extend(3u32.to_be_bytes());
        payload.extend(raw_box_header(0, b"avc1", None));
        let boxes = walk(&after_ftyp(&isobmff_box(b"stsd", &payload))).unwrap();
        assert!(boxes[1].content.is_none());
    }

    #[test]
    fn test_walk_node_limit_errors()
    {
        let mut bytes = Vec::new();
        for _ in 0..5
        {
            bytes.extend(isobmff_box(b"free", &[]));
        }
        assert_eq!(walk_with_limits(&bytes, DissectLimits { max_nodes: 5, ..DissectLimits::default() }).unwrap().len(), 5);
        assert!(walk_with_limits(&bytes, DissectLimits { max_nodes: 4, ..DissectLimits::default() }).is_err());
    }

    #[test]
    fn test_walk_byte_limit_skips_later_payloads()
    {
        let mut bytes = isobmff_box(b"free", &[1; 6]);
        bytes.extend(isobmff_box(b"free", &[2; 6]));
        let boxes = walk_with_limits(&bytes, DissectLimits { max_retained_bytes: 10, ..DissectLimits::default() }).unwrap();

        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].data, [1; 6]);
        assert!(boxes[1].data.is_empty());
    }

    /// Returns all boxes in `boxes` and their descendants, depth first
    fn flatten(boxes: &[IsobmffBox]) -> Vec<&IsobmffBox>
    {
        boxes.iter().flat_map(|isobmff_box| std::iter::once(isobmff_box).chain(flatten(&isobmff_box.children))).collect()
    }

    #[test]
    fn test_walk_sample_file_decodes_every_typed_box()
    {
        let boxes = walk(&sample_isobmff_file()).unwrap();
        let all = flatten(&boxes);
        let decoded: Vec<&str> = all.iter().filter(|b| b.content.is_some() || b.itunes_content.is_some()).map(|b| b.box_type.as_str()).collect();

        for expected in ["ftyp", "mvhd", "tkhd", "elst", "mdhd", "hdlr", "vmhd", "url ", "stsd", "stts", "stsc", "stsz", "stco", "\u{a9}nam"]
        {
            assert!(decoded.contains(&expected), "'{}' was not decoded; decoded: {:?}", expected, decoded);
        }
    }
}
