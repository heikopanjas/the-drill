use std::{
    fmt,
    io::{SeekFrom, Write}
};

use anyhow::{Context, anyhow};
use owo_colors::{OwoColorize, Stream, Style};

use crate::{
    Result,
    byte_reader::ByteReader,
    cli::DissectOptions,
    diagnostic::{DiagnosticKind, DissectReport, DissectSession, child_path},
    dissection::DissectedFormat,
    hexdump::HexDump,
    indented::Indented,
    isobmff::{
        r#box::IsobmffBox,
        container::{ContainerKind, MAX_PREFIX_LEN},
        content::{
            Ac3SpecificBox, AlacSpecificBox, ApertureDimensionsBox, AuxiliaryTypeBox, Av1ConfigurationBox, AvcConfigurationBox, BaseMediaInfoBox, BitRateBox,
            ChannelLayoutBox, ChunkOffsetBox, CleanApertureBox, ColourInformationBox, CompositionOffsetBox, ContentLightLevelBox, CopyrightBox,
            DegradationPriorityBox, Eac3SpecificBox, EditListBox, ElementaryStreamDescriptorBox, EndiannessBox, EventMessageBox, FileTypeBox, FlacSpecificBox,
            HandlerBox, HevcConfigurationBox, ImageSpatialExtentsBox, ImageTransformBox, IsobmffContent, ItemInfoEntryBox, ItemLocationBox,
            ItemPropertyAssociationBox, ItemReferenceBox, ItunesValue, KeysBox, MasteringDisplayBox, MediaHeaderBox, MetadataItemKey, MetadataMeanBox,
            MetadataNameBox, MovieExtendsHeaderBox, MovieFragmentHeaderBox, MovieFragmentRandomAccessOffsetBox, MovieHeaderBox, NullMediaHeaderBox, OpusSpecificBox,
            OriginalFormatBox, PaddingBitsBox, PixelAspectRatioBox, PixelInformationBox, PrimaryItemBox, ProducerReferenceTimeBox, ProtectionSystemHeaderBox,
            QuickTimeTextBox, SampleAuxInfoOffsetsBox, SampleAuxInfoSizesBox, SampleDependencyBox, SampleEncryptionBox, SampleEntry, SampleGroupDescriptionBox,
            SampleSizeBox, SampleToChunkBox, SampleToGroupBox, SchemeTypeBox, SegmentIndexBox, ShadowSyncSampleBox, SoundMediaHeaderBox, SubsampleInfoBox,
            SubsegmentIndexBox, SyncSampleBox, TimeToSampleBox, TimecodeMediaInfoBox, TrackEncryptionBox, TrackExtendsBox, TrackFragmentDecodeTimeBox,
            TrackFragmentHeaderBox, TrackFragmentRandomAccessBox, TrackHeaderBox, TrackReferenceTypeBox, TrackRunBox, UrlEntryBox, UrnEntryBox, VideoMediaHeaderBox,
            VpConfigurationBox, XmlBox
        },
        fields::format_uuid,
        fourcc::FourCc,
        fragment_check::check_fragments,
        item_check::check_items,
        protection_check::check_protection,
        sample_entry::sample_entry_kind,
        track_check::{check_track_references, check_tracks}
    },
    media_dissector::{DetectableDissector, MediaDissector, ReadSeek, source_len}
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
        if verbose == false && VERBOSE_ONLY.contains(self.box_type.as_bytes()) == true
        {
            return Ok(());
        }

        let indent_str = "    ".repeat(indent);

        // Format box display string
        let box_info = format!("'{}' ({})", self.box_type, self.get_description());

        // Color code based on box type
        if self.is_container == true
        {
            writeln!(
                f,
                "{}Box at offset 0x{:08X}: {} - Size: {} bytes",
                indent_str,
                self.offset,
                box_info.if_supports_color(Stream::Stdout, |text| text.cyan()),
                self.size
            )?;
        }
        else if matches!(self.box_type.as_bytes(), b"ftyp" | b"styp" | b"mdat")
        {
            writeln!(
                f,
                "{}Box at offset 0x{:08X}: {} - Size: {} bytes",
                indent_str,
                self.offset,
                box_info.if_supports_color(Stream::Stdout, |text| text.yellow()),
                self.size
            )?;
        }
        else
        {
            writeln!(f, "{}Box at offset 0x{:08X}: {} - Size: {} bytes", indent_str, self.offset, box_info, self.size)?;
        }

        if let Some(user_type) = &self.user_type
        {
            writeln!(f, "{}    User Type: {}", indent_str, format_uuid(user_type))?;
        }

        // Display parsed content for standard ISOBMFF boxes
        if let Some(ref content) = self.content
        {
            write!(f, "{}", Indented { content, indent: &format!("{}    ", indent_str) })?;
        }

        // Show the retained bytes as a hexdump, noting when a leaf payload was only partly kept
        if show_dump == true && self.data.is_empty() == false
        {
            let label = if self.is_container == true
            {
                "Raw data (before the first child)"
            }
            else
            {
                "Raw data"
            };
            writeln!(f, "{}    {}:", indent_str, label)?;
            let dump_indent = format!("{}    ", indent_str);
            write!(f, "{}", HexDump { data: &self.data, base_offset: self.offset + self.header_size, indent: &dump_indent })?;
            if self.is_container == false && (self.data.len() as u64) < self.data_size()
            {
                writeln!(f, "{}    ... {} of {} bytes shown", indent_str, self.data.len(), self.data_size())?;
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

/// Boxes shown only with `--verbose`: media data, padding and per-sample tables
const VERBOSE_ONLY: &[[u8; 4]] = &[
    *b"mdat", *b"free", *b"stts", *b"stsc", *b"stsz", *b"stz2", *b"stco", *b"co64", *b"ctts", *b"stss", *b"trun", *b"tfra", *b"ssix", *b"senc", *b"saiz", *b"saio",
    *b"sdtp", *b"stdp", *b"padb", *b"stsh", *b"subs", *b"sbgp"
];

/// ISOBMFF (ISO Base Media File Format) dissector - unit struct
pub struct IsobmffDissector;

/// Largest box header: 32-bit size, type, 64-bit largesize and a 16-byte `uuid` user type
const MAX_HEADER_SIZE: u64 = 32;

/// Payload bytes kept per leaf box for hexdumps
const DUMP_LIMIT: u64 = 4096;

/// Payload bytes kept for hexdumps of image values, which are binary picture data
const IMAGE_DUMP_LIMIT: u64 = 128;

/// Number of top-level boxes inspected during format detection
const DETECTION_BOX_LIMIT: usize = 4;

/// Decoder of a leaf payload; it receives the box type and the parent box type for layouts that depend on them
type LeafDecoder = fn(&[u8], &FourCc, Option<&FourCc>, &mut Vec<String>) -> Result<IsobmffContent>;

/// Walks the box tree of one source
struct Walker<'a>
{
    file:      &'a mut dyn ReadSeek,
    session:   &'a mut DissectSession,
    /// Whether a bounded payload prefix of every leaf is kept for hexdumps
    keep_dump: bool
}

impl Walker<'_>
{
    /// Walks the boxes between `start_offset` and `end_offset`
    ///
    /// Every header and box must lie completely inside the parent range; sizes are checked against the bytes
    /// available in the parent before any offset arithmetic, so oversized or overflowing sizes cannot wrap. An invalid
    /// header ends the walk of its parent with a malformed diagnostic, because the next sibling cannot be located;
    /// boxes before it and the siblings of the parent are kept. Nesting beyond the depth limit and boxes beyond the node
    /// limit are not walked; each limit is reported once.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn parse_boxes(&mut self, start_offset: u64, end_offset: u64, scope: Scope) -> Result<Vec<IsobmffBox>>
    {
        let max_depth = self.session.budget.limits().max_box_depth;
        if scope.depth > max_depth
        {
            self.session.limit_exceeded(scope.path, start_offset, format!("Box nesting depth limit of {} reached; deeper boxes are not dissected", max_depth));
            return Ok(Vec::new());
        }

        let mut boxes = Vec::new();
        let mut current_offset = start_offset;
        let mut track = scope.track;

        while current_offset < end_offset
        {
            let available = end_offset - current_offset;
            let header_bytes = self.read_bytes(current_offset, available.min(MAX_HEADER_SIZE))?;
            let type_label = header_bytes.get(4..8).map_or_else(|| "?".to_string(), |bytes| FourCc([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string());
            let box_path = child_path(scope.path, &type_label);

            let header = match IsobmffDissector::parse_box_header(&header_bytes, available)
            {
                | Ok(header) => header,
                | Err(error) =>
                {
                    self.session.report.push(DiagnosticKind::Malformed, &box_path, current_offset, error);
                    break;
                }
            };
            if let Err(error) = self.session.budget.charge_node()
            {
                self.session.limit_exceeded(&box_path, current_offset, error);
                break;
            }

            let mut isobmff_box = IsobmffBox::new(current_offset, header.box_type, header.user_type, header.size, header.header_size);
            let kind = if scope.parent_kind == Some(ContainerKind::SampleDescription)
            {
                sample_entry_kind(&header.box_type, track.handler.as_ref(), track.stsd_version)
            }
            else
            {
                ContainerKind::of(&header.box_type, scope.parent_type.as_ref())
            };
            match kind
            {
                | Some(kind) =>
                {
                    isobmff_box.is_container = true;
                    let child_scope = Scope { path: &box_path, parent_type: Some(header.box_type), parent_kind: Some(kind), depth: scope.depth + 1, track };
                    self.parse_container(&mut isobmff_box, kind, child_scope)?;
                }
                | None => self.read_leaf(&mut isobmff_box, &scope, &box_path)?
            }

            // The media handler decides the layout of the sample entries in the sibling `minf`
            if scope.parent_type.is_some_and(|parent| parent == b"mdia") == true &&
                let Some(IsobmffContent::Handler(handler)) = &isobmff_box.content
            {
                track.handler = Some(handler.handler_type);
            }

            boxes.push(isobmff_box);
            current_offset += header.size;
        }

        Ok(boxes)
    }

    /// Decodes a container's prefix, walks its children and checks the declared child count
    ///
    /// A prefix that cannot be decoded is reported and the children are not walked, because their start is unknown.
    /// Items of an `ilst` in a `meta` box with a `keys` box are resolved to their keys afterwards.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn parse_container(&mut self, isobmff_box: &mut IsobmffBox, kind: ContainerKind, mut scope: Scope) -> Result<()>
    {
        let payload_start = isobmff_box.offset + isobmff_box.header_size;
        let payload_end = isobmff_box.offset + isobmff_box.size;
        let prefix_bytes = self.read_bytes(payload_start, isobmff_box.data_size().min(MAX_PREFIX_LEN as u64))?;

        let mut problems = Vec::new();
        let decoded = kind.decode_prefix(&prefix_bytes, &mut problems);
        for problem in problems
        {
            self.session.report.push(DiagnosticKind::Malformed, scope.path, isobmff_box.offset, problem);
        }
        let prefix = match decoded
        {
            | Ok(prefix) => prefix,
            | Err(error) =>
            {
                self.session.report.push_error(scope.path, isobmff_box.offset, error);
                isobmff_box.data = prefix_bytes;
                return Ok(());
            }
        };
        if let Some(IsobmffContent::SampleDescription(stsd)) = &prefix.content
        {
            scope.track.stsd_version = stsd.version;
        }
        isobmff_box.data = prefix_bytes[..prefix.len].to_vec();
        isobmff_box.content = prefix.content;
        isobmff_box.children = self.parse_boxes(payload_start + prefix.len as u64, payload_end, scope)?;

        if let Some(declared) = prefix.declared_children &&
            declared != isobmff_box.children.len() as u64
        {
            let message = format!("'{}' declares {} entries but contains {}", isobmff_box.box_type, declared, isobmff_box.children.len());
            self.session.report.push(DiagnosticKind::Malformed, scope.path, isobmff_box.offset, message);
        }
        if kind == ContainerKind::Meta
        {
            resolve_item_keys(isobmff_box, scope.path, &mut self.session.report);
        }
        Ok(())
    }

    /// Reads, decodes and, for hexdumps, keeps a bounded prefix of a leaf payload
    ///
    /// The payload is read only if the box has a decoder in this context and is no larger than the decode limit, or if
    /// a hexdump prefix is wanted. Image values keep a shorter prefix. Kept bytes are charged to the retained-byte
    /// budget.
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn read_leaf(&mut self, isobmff_box: &mut IsobmffBox, scope: &Scope, path: &str) -> Result<()>
    {
        let payload_offset = isobmff_box.offset + isobmff_box.header_size;
        let size = isobmff_box.data_size();
        let max_decoded = self.session.budget.limits().max_decoded_payload;

        let payload = match IsobmffDissector::leaf_decoder(&isobmff_box.box_type, scope)
        {
            | Some(_) if size > max_decoded =>
            {
                self.session.limit_exceeded(path, isobmff_box.offset, format!("Payloads larger than {} bytes are not decoded", max_decoded));
                None
            }
            | Some(decode) =>
            {
                let payload = self.read_bytes(payload_offset, size)?;
                let mut problems = Vec::new();
                match decode(&payload, &isobmff_box.box_type, scope.parent_type.as_ref(), &mut problems)
                {
                    | Ok(content) => isobmff_box.content = Some(content),
                    | Err(error) => self.session.report.push_error(path, isobmff_box.offset, error.context(format!("{}-byte payload", size)))
                }
                for problem in problems
                {
                    self.session.report.push(DiagnosticKind::Malformed, path, isobmff_box.offset, problem);
                }
                Some(payload)
            }
            | None => None
        };

        let is_image = matches!(&isobmff_box.content, Some(IsobmffContent::ItunesValue(value)) if value.is_image() == true);
        let keep = size.min(
            if is_image == true
            {
                IMAGE_DUMP_LIMIT
            }
            else
            {
                DUMP_LIMIT
            }
        );
        if self.keep_dump == true && keep > 0
        {
            match self.session.budget.charge_bytes(keep)
            {
                | Err(error) => self.session.limit_exceeded(path, isobmff_box.offset, error),
                | Ok(()) =>
                {
                    isobmff_box.data = match payload
                    {
                        | Some(mut payload) =>
                        {
                            payload.truncate(keep as usize);
                            payload
                        }
                        | None => self.read_bytes(payload_offset, keep)?
                    };
                }
            }
        }
        Ok(())
    }

    /// Reads `len` bytes at `offset`
    ///
    /// # Errors
    ///
    /// Returns an error if seeking or reading fails
    fn read_bytes(&mut self, offset: u64, len: u64) -> Result<Vec<u8>>
    {
        IsobmffDissector::read_bytes(self.file, offset, len)
    }
}

impl IsobmffDissector
{
    /// Reads `len` bytes at `offset` of `file`
    ///
    /// # Errors
    ///
    /// Returns an error if seeking or reading fails
    pub(crate) fn read_bytes(file: &mut dyn ReadSeek, offset: u64, len: u64) -> Result<Vec<u8>>
    {
        let mut bytes = vec![0u8; len as usize];
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut bytes).with_context(|| format!("Failed to read {} bytes at 0x{:08X}", len, offset))?;
        Ok(bytes)
    }

    /// Walks the whole box tree of `file`, keeping hexdump prefixes when `keep_dump` is set
    ///
    /// # Errors
    ///
    /// Returns an error only if reading the source fails
    fn walk(file: &mut dyn ReadSeek, file_len: u64, keep_dump: bool, session: &mut DissectSession) -> Result<Vec<IsobmffBox>>
    {
        Walker { file, session, keep_dump }.parse_boxes(0, file_len, Scope::TOP_LEVEL)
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
        let Some((&[s0, s1, s2, s3, t0, t1, t2, t3], rest)) = header.split_first_chunk::<8>()
        else
        {
            return Err(anyhow!("Truncated box header: only {} bytes left in parent", available));
        };
        let size_32 = u32::from_be_bytes([s0, s1, s2, s3]);
        let box_type = FourCc([t0, t1, t2, t3]);
        let mut reader = ByteReader::new(rest);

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

    /// Returns the decoder for a leaf of `box_type` in `scope`, or `None` if the type has no decoder there
    ///
    /// `data` boxes are decoded as iTunes values only inside metadata items, and `mean` and `name` use the iTunes layout
    /// only inside a freeform `----` item; elsewhere, such as QuickTime user data, their layouts differ and they stay
    /// opaque.
    fn leaf_decoder(box_type: &FourCc, scope: &Scope) -> Option<LeafDecoder>
    {
        // A child of stsd without a known layout is a sample entry of which only the common fields are decoded
        if scope.parent_kind == Some(ContainerKind::SampleDescription)
        {
            return Some(|data, _, _, problems| SampleEntry::parse_other(data, problems).map(IsobmffContent::SampleEntry));
        }
        // Every child of tref is a track reference whose type names the kind of reference
        if scope.parent_type.is_some_and(|parent| parent == b"tref") == true
        {
            return Some(|data, box_type, _, problems| TrackReferenceTypeBox::parse(*box_type, data, problems).map(IsobmffContent::TrackReference));
        }
        let in_user_data = scope.parent_type.is_some_and(|parent| parent == b"udta");
        let in_item = scope.parent_kind == Some(ContainerKind::MetadataItem);
        let in_freeform_item = in_item == true && scope.parent_type.is_some_and(|parent| parent == b"----") == true;
        // The ALAC configuration shares the type code of its sample entry, and QuickTime nests it in a 'wave' box
        let in_audio_entry = matches!(scope.parent_kind, Some(ContainerKind::AudioSampleEntry { .. })) || scope.parent_type.is_some_and(|parent| parent == b"wave");
        let decoder: LeafDecoder = match box_type.as_bytes()
        {
            | b"avcC" => |data, _, _, problems| AvcConfigurationBox::parse(data, problems).map(IsobmffContent::AvcConfiguration),
            | b"hvcC" => |data, _, _, problems| HevcConfigurationBox::parse(data, problems).map(IsobmffContent::HevcConfiguration),
            | b"av1C" => |data, _, _, problems| Av1ConfigurationBox::parse(data, problems).map(IsobmffContent::Av1Configuration),
            | b"vpcC" => |data, _, _, problems| VpConfigurationBox::parse(data, problems).map(IsobmffContent::VpConfiguration),
            | b"esds" => |data, _, _, problems| ElementaryStreamDescriptorBox::parse(data, problems).map(IsobmffContent::ElementaryStreamDescriptor),
            | b"dac3" => |data, _, _, problems| Ac3SpecificBox::parse(data, problems).map(IsobmffContent::Ac3Specific),
            | b"dec3" => |data, _, _, problems| Eac3SpecificBox::parse(data, problems).map(IsobmffContent::Eac3Specific),
            | b"dOps" => |data, _, _, problems| OpusSpecificBox::parse(data, problems).map(IsobmffContent::OpusSpecific),
            | b"dfLa" => |data, _, _, problems| FlacSpecificBox::parse(data, problems).map(IsobmffContent::FlacSpecific),
            | b"pasp" => |data, _, _, problems| PixelAspectRatioBox::parse(data, problems).map(IsobmffContent::PixelAspectRatio),
            | b"clap" => |data, _, _, problems| CleanApertureBox::parse(data, problems).map(IsobmffContent::CleanAperture),
            | b"colr" => |data, _, _, problems| ColourInformationBox::parse(data, problems).map(IsobmffContent::ColourInformation),
            | b"btrt" => |data, _, _, problems| BitRateBox::parse(data, problems).map(IsobmffContent::BitRate),
            | b"mdcv" => |data, _, _, problems| MasteringDisplayBox::parse(data, problems).map(IsobmffContent::MasteringDisplay),
            | b"clli" => |data, _, _, problems| ContentLightLevelBox::parse(data, problems).map(IsobmffContent::ContentLightLevel),
            | b"alac" if in_audio_entry == true => |data, _, _, problems| AlacSpecificBox::parse(data, problems).map(IsobmffContent::AlacSpecific),
            | b"ftyp" | b"styp" => |data, _, _, problems| FileTypeBox::parse(data, problems).map(IsobmffContent::FileType),
            | b"mvhd" => |data, _, _, problems| MovieHeaderBox::parse(data, problems).map(IsobmffContent::MovieHeader),
            | b"tkhd" => |data, _, _, problems| TrackHeaderBox::parse(data, problems).map(IsobmffContent::TrackHeader),
            | b"mdhd" => |data, _, _, problems| MediaHeaderBox::parse(data, problems).map(IsobmffContent::MediaHeader),
            | b"hdlr" => |data, _, _, problems| HandlerBox::parse(data, problems).map(IsobmffContent::Handler),
            | b"vmhd" => |data, _, _, problems| VideoMediaHeaderBox::parse(data, problems).map(IsobmffContent::VideoMediaHeader),
            | b"smhd" => |data, _, _, problems| SoundMediaHeaderBox::parse(data, problems).map(IsobmffContent::SoundMediaHeader),
            | b"nmhd" => |data, _, _, problems| NullMediaHeaderBox::parse(data, problems).map(IsobmffContent::NullMediaHeader),
            | b"stts" => |data, _, _, problems| TimeToSampleBox::parse(data, problems).map(IsobmffContent::TimeToSample),
            | b"ctts" => |data, _, _, problems| CompositionOffsetBox::parse(data, problems).map(IsobmffContent::CompositionOffset),
            | b"stsc" => |data, _, _, problems| SampleToChunkBox::parse(data, problems).map(IsobmffContent::SampleToChunk),
            | b"stsz" => |data, _, _, problems| SampleSizeBox::parse(data, problems).map(IsobmffContent::SampleSize),
            | b"stz2" => |data, _, _, problems| SampleSizeBox::parse_compact(data, problems).map(IsobmffContent::SampleSize),
            | b"stco" => |data, _, _, problems| ChunkOffsetBox::parse(data, problems).map(IsobmffContent::ChunkOffset),
            | b"co64" => |data, _, _, problems| ChunkOffsetBox::parse_64(data, problems).map(IsobmffContent::ChunkOffset),
            | b"stss" => |data, _, _, problems| SyncSampleBox::parse(data, problems).map(IsobmffContent::SyncSample),
            | b"elst" => |data, _, _, problems| EditListBox::parse(data, problems).map(IsobmffContent::EditList),
            | b"url " => |data, _, _, problems| UrlEntryBox::parse(data, problems).map(IsobmffContent::UrlEntry),
            | b"urn " => |data, _, _, problems| UrnEntryBox::parse(data, problems).map(IsobmffContent::UrnEntry),
            | b"keys" => |data, _, _, problems| KeysBox::parse(data, problems).map(IsobmffContent::Keys),
            | [0xA9, _, _, _] if in_user_data == true => |data, _, _, problems| QuickTimeTextBox::parse(data, problems).map(IsobmffContent::QuickTimeText),
            | b"cprt" => |data, _, _, problems| CopyrightBox::parse(data, problems).map(IsobmffContent::Copyright),
            | b"gmin" => |data, _, _, problems| BaseMediaInfoBox::parse(data, problems).map(IsobmffContent::BaseMediaInfo),
            | b"tcmi" => |data, _, _, problems| TimecodeMediaInfoBox::parse(data, problems).map(IsobmffContent::TimecodeMediaInfo),
            | b"clef" | b"prof" | b"enof" => |data, _, _, problems| ApertureDimensionsBox::parse(data, problems).map(IsobmffContent::ApertureDimensions),
            | b"chan" => |data, _, _, problems| ChannelLayoutBox::parse(data, problems).map(IsobmffContent::ChannelLayout),
            | b"enda" => |data, _, _, problems| EndiannessBox::parse(data, problems).map(IsobmffContent::Endianness),
            | b"sdtp" => |data, _, _, problems| SampleDependencyBox::parse(data, problems).map(IsobmffContent::SampleDependency),
            | b"stdp" => |data, _, _, problems| DegradationPriorityBox::parse(data, problems).map(IsobmffContent::DegradationPriority),
            | b"padb" => |data, _, _, problems| PaddingBitsBox::parse(data, problems).map(IsobmffContent::PaddingBits),
            | b"stsh" => |data, _, _, problems| ShadowSyncSampleBox::parse(data, problems).map(IsobmffContent::ShadowSyncSample),
            | b"subs" => |data, _, _, problems| SubsampleInfoBox::parse(data, problems).map(IsobmffContent::SubsampleInfo),
            | b"sbgp" => |data, _, _, problems| SampleToGroupBox::parse(data, problems).map(IsobmffContent::SampleToGroup),
            | b"sgpd" => |data, _, _, problems| SampleGroupDescriptionBox::parse(data, problems).map(IsobmffContent::SampleGroupDescription),
            | b"pitm" => |data, _, _, problems| PrimaryItemBox::parse(data, problems).map(IsobmffContent::PrimaryItem),
            | b"infe" => |data, _, _, problems| ItemInfoEntryBox::parse(data, problems).map(IsobmffContent::ItemInfoEntry),
            | b"iloc" => |data, _, _, problems| ItemLocationBox::parse(data, problems).map(IsobmffContent::ItemLocation),
            | b"iref" => |data, _, _, problems| ItemReferenceBox::parse(data, problems).map(IsobmffContent::ItemReference),
            | b"ipma" => |data, _, _, problems| ItemPropertyAssociationBox::parse(data, problems).map(IsobmffContent::ItemPropertyAssociation),
            | b"ispe" => |data, _, _, problems| ImageSpatialExtentsBox::parse(data, problems).map(IsobmffContent::ImageSpatialExtents),
            | b"pixi" => |data, _, _, problems| PixelInformationBox::parse(data, problems).map(IsobmffContent::PixelInformation),
            | b"irot" => |data, _, _, problems| ImageTransformBox::parse_rotation(data, problems).map(IsobmffContent::ImageTransform),
            | b"imir" => |data, _, _, problems| ImageTransformBox::parse_mirror(data, problems).map(IsobmffContent::ImageTransform),
            | b"auxC" => |data, _, _, problems| AuxiliaryTypeBox::parse(data, problems).map(IsobmffContent::AuxiliaryType),
            | b"xml " => |data, _, _, problems| XmlBox::parse_text(data, problems).map(IsobmffContent::Xml),
            | b"bxml" => |data, _, _, problems| XmlBox::parse_binary(data, problems).map(IsobmffContent::Xml),
            | b"frma" => |data, _, _, problems| OriginalFormatBox::parse(data, problems).map(IsobmffContent::OriginalFormat),
            | b"schm" => |data, _, _, problems| SchemeTypeBox::parse(data, problems).map(IsobmffContent::SchemeType),
            | b"tenc" => |data, _, _, problems| TrackEncryptionBox::parse(data, problems).map(IsobmffContent::TrackEncryption),
            | b"pssh" => |data, _, _, problems| ProtectionSystemHeaderBox::parse(data, problems).map(IsobmffContent::ProtectionSystemHeader),
            | b"senc" => |data, _, _, problems| SampleEncryptionBox::parse(data, problems).map(IsobmffContent::SampleEncryption),
            | b"saiz" => |data, _, _, problems| SampleAuxInfoSizesBox::parse(data, problems).map(IsobmffContent::SampleAuxInfoSizes),
            | b"saio" => |data, _, _, problems| SampleAuxInfoOffsetsBox::parse(data, problems).map(IsobmffContent::SampleAuxInfoOffsets),
            | b"mehd" => |data, _, _, problems| MovieExtendsHeaderBox::parse(data, problems).map(IsobmffContent::MovieExtendsHeader),
            | b"trex" => |data, _, _, problems| TrackExtendsBox::parse(data, problems).map(IsobmffContent::TrackExtends),
            | b"mfhd" => |data, _, _, problems| MovieFragmentHeaderBox::parse(data, problems).map(IsobmffContent::MovieFragmentHeader),
            | b"tfhd" => |data, _, _, problems| TrackFragmentHeaderBox::parse(data, problems).map(IsobmffContent::TrackFragmentHeader),
            | b"tfdt" => |data, _, _, problems| TrackFragmentDecodeTimeBox::parse(data, problems).map(IsobmffContent::TrackFragmentDecodeTime),
            | b"trun" => |data, _, _, problems| TrackRunBox::parse(data, problems).map(IsobmffContent::TrackRun),
            | b"sidx" => |data, _, _, problems| SegmentIndexBox::parse(data, problems).map(IsobmffContent::SegmentIndex),
            | b"ssix" => |data, _, _, problems| SubsegmentIndexBox::parse(data, problems).map(IsobmffContent::SubsegmentIndex),
            | b"tfra" => |data, _, _, problems| TrackFragmentRandomAccessBox::parse(data, problems).map(IsobmffContent::TrackFragmentRandomAccess),
            | b"mfro" => |data, _, _, problems| MovieFragmentRandomAccessOffsetBox::parse(data, problems).map(IsobmffContent::MovieFragmentRandomAccessOffset),
            | b"prft" => |data, _, _, problems| ProducerReferenceTimeBox::parse(data, problems).map(IsobmffContent::ProducerReferenceTime),
            | b"emsg" => |data, _, _, problems| EventMessageBox::parse(data, problems).map(IsobmffContent::EventMessage),
            | b"data" if in_item == true => |data, _, item_type, problems| ItunesValue::parse(item_type, data, problems).map(IsobmffContent::ItunesValue),
            | b"mean" if in_freeform_item == true => |data, _, _, problems| MetadataMeanBox::parse(data, problems).map(IsobmffContent::MetadataMean),
            | b"name" if in_freeform_item == true => |data, _, _, problems| MetadataNameBox::parse(data, problems).map(IsobmffContent::MetadataName),
            | _ => return None
        };
        Some(decoder)
    }
}

/// Resolves the index type codes of the `ilst` items in `meta` through its `keys` box
///
/// Items of an `mdta` metadata box are named by the 1-based index of their key in `keys`; an index without a key is
/// reported as malformed.
fn resolve_item_keys(meta: &mut IsobmffBox, meta_path: &str, report: &mut DissectReport)
{
    let Some(keys) = meta.children.iter().find_map(|child| match &child.content
    {
        | Some(IsobmffContent::Keys(keys)) => Some(keys.keys.clone()),
        | _ => None
    })
    else
    {
        return;
    };

    let ilst_path = child_path(meta_path, "ilst");
    for ilst in meta.children.iter_mut().filter(|child| child.box_type == b"ilst")
    {
        for item in &mut ilst.children
        {
            let index = u32::from_be_bytes(item.box_type.0);
            match index.checked_sub(1).and_then(|position| keys.get(position as usize))
            {
                | Some(key) => item.content = Some(IsobmffContent::MetadataItemKey(MetadataItemKey { index, key: key.clone() })),
                | None =>
                {
                    let message = format!("item index {} has no entry in the 'keys' box ({} keys)", index, keys.len());
                    report.push(DiagnosticKind::Malformed, &child_path(&ilst_path, &item.box_type.to_string()), item.offset, message);
                }
            }
        }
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
    /// Container kind of the parent box, `None` at top level
    parent_kind: Option<ContainerKind>,
    /// Nesting depth of the sibling boxes
    depth:       usize,
    /// What is known about the enclosing track
    track:       TrackContext
}

impl Scope<'_>
{
    /// Scope of the top-level boxes of a file
    const TOP_LEVEL: Scope<'static> =
        Scope { path: "", parent_type: None, parent_kind: None, depth: 0, track: TrackContext { handler: None, stsd_version: 0 } };
}

/// Facts about the enclosing track that decide the layout of its sample entries
#[derive(Debug, Clone, Copy)]
struct TrackContext
{
    /// Handler type from the track's `hdlr`, once it has been decoded
    handler:      Option<FourCc>,
    /// Version of the enclosing `stsd`
    stsd_version: u8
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
        writeln!(out, "\n{}", "ISO Base Media File Format Header:".if_supports_color(Stream::Stdout, |text| text.style(Style::new().bright_cyan().bold())))?;
        // A file starts with ftyp; a media segment with styp, which has the same layout
        if let Some(file_type) = boxes.first() &&
            matches!(file_type.box_type.as_bytes(), b"ftyp" | b"styp")
        {
            writeln!(out, "{}", file_type)?;
        }
        writeln!(out)?;
    }

    if options.show_data == true
    {
        writeln!(out, "{}\n", "Box Structure:".if_supports_color(Stream::Stdout, |text| text.style(Style::new().bright_cyan().bold())))?;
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

    fn dissect(&self, source: &mut dyn ReadSeek, options: &DissectOptions, session: &mut DissectSession) -> Result<DissectedFormat>
    {
        let file_size = source_len(source)?;
        let mut boxes = Self::walk(source, file_size, options.show_dump, session).context("Failed to read ISOBMFF boxes")?;
        check_protection(&mut boxes, source, session).context("Failed to read sample encryption records")?;
        check_tracks(&boxes, file_size, &mut session.report);
        check_track_references(&boxes, &mut session.report);
        check_fragments(&boxes, file_size, &mut session.report);
        check_items(&boxes, file_size, &mut session.report);
        Ok(DissectedFormat::Isobmff(boxes))
    }
}

impl DetectableDissector for IsobmffDissector
{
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
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        isobmff::{r#box::get_box_description, content::MetaBox, itunes_metadata::ItunesContent},
        limits::{Budget, DissectLimits},
        test_fixtures::{ftyp, full_box_payload, isobmff_box, raw_box_header, sample_isobmff_file, visual_sample_entry, write_with_failures}
    };

    /// Runs the box walker over a whole in-memory file with custom limits
    fn walk_with_limits(bytes: &[u8], limits: DissectLimits) -> (Vec<IsobmffBox>, DissectSession)
    {
        let mut session = DissectSession { budget: Budget::new(limits), ..DissectSession::default() };
        let boxes = IsobmffDissector::walk(&mut Cursor::new(bytes), bytes.len() as u64, true, &mut session).unwrap();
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
        // Type 21 is a signed integer of 1 to 4 or 8 bytes, never 5
        let tempo = isobmff_box(b"tmpo", &isobmff_box(b"data", &[0, 0, 0, 21, 0, 0, 0, 0, 1, 2, 3, 4, 5]));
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
    fn test_truncated_text_and_timecode_entries_are_malformed()
    {
        for (handler, format) in [(b"text", b"tx3g"), (b"text", b"wvtt"), (b"tmcd", b"tmcd")]
        {
            let (_, session) = walk(&media_with_entries(handler, 0, &[isobmff_box(format, &[0, 0, 0, 0])]));
            let path = format!("mdia/minf/stbl/stsd/{}", FourCc(*format));
            assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, path.as_str())]);
        }
    }

    #[test]
    fn test_walk_zero_sized_sample_entries_are_malformed()
    {
        // Review probe stsd-zero: previously produced three identical entries from one header. Entries are now child
        // boxes: size 0 extends the entry to the end of stsd, which is too short for its visual fields
        let payload = full_box_payload(0, 0, &[&3u32.to_be_bytes()[..], &raw_box_header(0, b"avc1", None)].concat());
        let (boxes, session) = walk(&after_ftyp(&isobmff_box(b"stsd", &payload)));
        assert_eq!(boxes[1].children.len(), 1);
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "stsd/avc1"), (DiagnosticKind::Malformed, "stsd")]);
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
        let decoded: Vec<String> = all.iter().filter(|b| b.content.is_some()).map(|b| b.box_type.to_string()).collect();

        for expected in [
            "ftyp", "mvhd", "tkhd", "elst", "mdhd", "hdlr", "vmhd", "dref", "url ", "stsd", "avc1", "avcC", "colr", "pasp", "btrt", "stts", "stsc", "stsz", "stco",
            "sdtp", "sgpd", "sbgp", "meta", "data"
        ]
        {
            assert!(decoded.iter().any(|box_type| box_type == expected), "'{}' was not decoded; decoded: {:?}", expected, decoded);
        }
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());
    }

    /// Builds an `mdia` with a handler of `handler` and an `stsd` holding `entries`
    fn media_with_entries(handler: &[u8; 4], stsd_version: u8, entries: &[Vec<u8>]) -> Vec<u8>
    {
        let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], handler, &[0; 12], b"\0"].concat()));
        let stsd = isobmff_box(b"stsd", &full_box_payload(stsd_version, 0, &[&(entries.len() as u32).to_be_bytes()[..], &entries.concat()].concat()));
        isobmff_box(b"mdia", &[hdlr, isobmff_box(b"minf", &isobmff_box(b"stbl", &stsd))].concat())
    }

    /// Returns the sample entries of the single `stsd` in `boxes`
    fn sample_entries(boxes: &[IsobmffBox]) -> Vec<&IsobmffBox>
    {
        flatten(boxes).into_iter().find(|b| b.box_type == b"stsd").map(|stsd| stsd.children.iter().collect()).unwrap_or_default()
    }

    #[test]
    fn test_sample_entry_layout_follows_track_handler()
    {
        // An unknown format in a video track has the visual layout, so its configuration children are reached
        let entry = visual_sample_entry(b"xyz1", &isobmff_box(b"pasp", &[0, 0, 0, 1, 0, 0, 0, 1]));
        let (boxes, session) = walk(&media_with_entries(b"vide", 0, &[entry]));
        let entries = sample_entries(&boxes);
        assert!(matches!(entries[0].content, Some(IsobmffContent::SampleEntry(SampleEntry::Visual(_)))));
        assert!(matches!(entries[0].children[0].content, Some(IsobmffContent::PixelAspectRatio(_))));
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());

        // A QuickTime version 1 sound description with its 'wave' extension holding the ALAC configuration
        let alac_config = isobmff_box(b"alac", &full_box_payload(0, 0, &[&[0, 0, 0x10, 0, 0, 16, 40, 10, 14, 2, 0, 255][..], &[0; 12]].concat()));
        let audio_prefix = [&[0, 0, 0, 0, 0, 0, 0, 1, 0, 1][..], &[0; 6], &[0, 2, 0, 16, 0xFF, 0xFE, 0, 0, 0xAC, 0x44, 0, 0], &[0; 16]].concat();
        let entry = isobmff_box(b"alac", &[audio_prefix, isobmff_box(b"wave", &alac_config)].concat());
        let (boxes, session) = walk(&media_with_entries(b"soun", 0, &[entry]));
        let entries = sample_entries(&boxes);
        assert!(matches!(&entries[0].content, Some(IsobmffContent::SampleEntry(SampleEntry::Audio(audio))) if audio.prefix_len() == 44));
        assert!(matches!(entries[0].children[0].children[0].content, Some(IsobmffContent::AlacSpecific(_))));
        assert!(session.report.diagnostics().is_empty(), "{:?}", session.report.diagnostics());
    }

    #[test]
    fn test_sample_entries_without_known_layout_keep_common_fields()
    {
        let (boxes, session) = walk(&media_with_entries(b"hint", 0, &[isobmff_box(b"rtp ", &[0, 0, 0, 0, 0, 0, 0, 1, 9, 9])]));
        let entries = sample_entries(&boxes);
        assert!(entries[0].is_container == false);
        assert!(matches!(entries[0].content, Some(IsobmffContent::SampleEntry(SampleEntry::Other { data_reference_index: 1, format_data_len: 2 }))));
        assert!(session.report.diagnostics().is_empty());

        // An audio entry of an unsupported version keeps its bytes and is reported once
        let entry = isobmff_box(b"mp4a", &[&[0, 0, 0, 0, 0, 0, 0, 1, 0, 3][..], &[0; 18]].concat());
        let (_, session) = walk(&media_with_entries(b"soun", 0, &[entry]));
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Unsupported, "mdia/minf/stbl/stsd/mp4a")]);
    }

    /// Decodes a byte string literal body whose first byte may be written as a `\\xHH` escape
    fn unescape(text: &str) -> Vec<u8>
    {
        match text.strip_prefix("\\x")
        {
            | Some(escaped) => [&[u8::from_str_radix(&escaped[..2], 16).unwrap()][..], &escaped.as_bytes()[2..]].concat(),
            | None => text.as_bytes().to_vec()
        }
    }

    #[test]
    fn test_every_named_box_type_is_described_and_in_the_fuzz_dictionary()
    {
        let mut named = named_box_types();
        for code in &named
        {
            assert!(get_box_description(code) != "Unknown Box Type", "'{}' has no description", code);
        }

        let mut dictionary: Vec<FourCc> = include_str!("../../fuzz/isobmff.dict")
            .lines()
            .map(|line| FourCc(<[u8; 4]>::try_from(unescape(line.trim_matches('"')).as_slice()).expect("four-character entry")))
            .collect();
        named.sort_by_key(|code| *code.as_bytes());
        dictionary.sort_by_key(|code| *code.as_bytes());
        assert_eq!(named, dictionary, "regenerate fuzz/isobmff.dict with the command in fuzz/run.sh");
    }

    /// Returns the box types named in the description table of box.rs
    fn named_box_types() -> Vec<FourCc>
    {
        let source = include_str!("box.rs");
        four_cc_literals(&source[source.find("pub fn get_box_description").expect("description table")..])
    }

    /// Returns the distinct four-byte string literals in `source`, in order of appearance
    fn four_cc_literals(source: &str) -> Vec<FourCc>
    {
        let mut types = Vec::new();
        let mut rest = source;
        while let Some(start) = rest.find("b\"")
        {
            let literal = &rest[start + 2..];
            let end = literal.find('"').expect("unterminated literal");
            let bytes = unescape(&literal[..end]);
            if let Ok(code) = <[u8; 4]>::try_from(bytes.as_slice()) &&
                types.contains(&FourCc(code)) == false
            {
                types.push(FourCc(code));
            }
            rest = &literal[end + 1..];
        }
        types
    }

    /// Converts a backticked code of the README matrix, which shows the byte 0xA9 as `©`, into a FourCc
    fn readme_code(code: &str) -> FourCc
    {
        let bytes: Vec<u8> = code
            .chars()
            .map(|character| {
                if character == '©'
                {
                    0xA9
                }
                else
                {
                    character as u8
                }
            })
            .collect();
        FourCc(<[u8; 4]>::try_from(bytes.as_slice()).unwrap_or_else(|_| panic!("'{}' is not a four-character code", code)))
    }

    /// Returns a scope whose parent is `parent_type` of `parent_kind`
    fn scope_in(parent_type: Option<&[u8; 4]>, parent_kind: Option<ContainerKind>) -> Scope<'static>
    {
        Scope {
            path: "",
            parent_type: parent_type.map(|code| FourCc(*code)),
            parent_kind,
            depth: 1,
            track: TrackContext { handler: None, stsd_version: 0 }
        }
    }

    #[test]
    fn test_readme_capability_matrix_matches_the_dispatcher()
    {
        let readme = include_str!("../../README.md");
        let start = readme.find("<!-- capability-matrix:start -->").expect("matrix start marker");
        let end = readme.find("<!-- capability-matrix:end -->").expect("matrix end marker");
        let mut decoded = Vec::new();
        let mut walked = Vec::new();
        let mut in_stsd = Vec::new();
        for row in readme[start..end].lines().filter(|line| line.starts_with("| ")).skip(1)
        {
            let columns: Vec<&str> = row.split(" | ").collect();
            let codes: Vec<FourCc> = columns[1].split('`').skip(1).step_by(2).map(readme_code).collect();
            let support = columns[2].trim_end_matches(" |").trim();
            for code in codes
            {
                let ok = match support
                {
                    | "Decoded" =>
                    {
                        decoded.push(code);
                        true
                    }
                    | "Children walked" =>
                    {
                        walked.push(code);
                        true
                    }
                    | "Decoded inside `stsd`" =>
                    {
                        in_stsd.push(code);
                        sample_entry_kind(&code, None, 0).is_some()
                    }
                    | "Decoded inside audio sample entries" =>
                        IsobmffDissector::leaf_decoder(&code, &scope_in(Some(b"alac"), Some(ContainerKind::AudioSampleEntry { stsd_version: 0 }))).is_some(),
                    | "Decoded inside `ilst` items" => IsobmffDissector::leaf_decoder(&code, &scope_in(Some(b"\xA9nam"), Some(ContainerKind::MetadataItem))).is_some(),
                    | "Decoded inside `----` items" => IsobmffDissector::leaf_decoder(&code, &scope_in(Some(b"----"), Some(ContainerKind::MetadataItem))).is_some(),
                    | "Decoded inside `tref`" => IsobmffDissector::leaf_decoder(&code, &scope_in(Some(b"tref"), Some(ContainerKind::Plain))).is_some(),
                    | "Decoded inside `udta`" => IsobmffDissector::leaf_decoder(&code, &scope_in(Some(b"udta"), Some(ContainerKind::Plain))).is_some(),
                    | "Children walked inside `gmhd`" => ContainerKind::of(&code, Some(&FourCc(*b"gmhd"))) == Some(ContainerKind::Plain),
                    | other => panic!("unknown support level '{}' in row: {}", other, row)
                };
                assert!(ok == true, "'{}' is listed as '{}' but is not handled that way", code, support);
            }
        }

        // In any context, the decoded and walked boxes must be exactly those the matrix lists
        let top = scope_in(None, None);
        let named = named_box_types();
        let actually_decoded: Vec<&FourCc> = named
            .iter()
            .filter(|code| IsobmffDissector::leaf_decoder(code, &top).is_some() || matches!(ContainerKind::of(code, None), Some(kind) if kind != ContainerKind::Plain))
            .collect();
        let actually_walked: Vec<&FourCc> = named.iter().filter(|code| ContainerKind::of(code, None) == Some(ContainerKind::Plain)).collect();
        let missing: Vec<String> = actually_decoded.iter().filter(|code| decoded.contains(code) == false).map(|code| code.to_string()).collect();
        let extra: Vec<String> = decoded.iter().filter(|code| actually_decoded.contains(code) == false).map(FourCc::to_string).collect();
        assert!(missing.is_empty() == true && extra.is_empty() == true, "decoded but not listed: {:?}; listed but not decoded: {:?}", missing, extra);
        let missing: Vec<String> = actually_walked.iter().filter(|code| walked.contains(code) == false).map(|code| code.to_string()).collect();
        let extra: Vec<String> = walked.iter().filter(|code| actually_walked.contains(code) == false).map(FourCc::to_string).collect();
        assert!(missing.is_empty() == true && extra.is_empty() == true, "walked but not listed: {:?}; listed but not walked: {:?}", missing, extra);

        // Every format code with a layout of its own must be listed; not all of them are named types, so they are read from the code
        let source = include_str!("sample_entry.rs");
        let kinds = &source[source.find("pub fn sample_entry_kind").expect("sample entry kinds")..source.find("fn read_header").expect("end of sample entry kinds")];
        let unlisted: Vec<String> = four_cc_literals(kinds)
            .iter()
            .filter(|code| sample_entry_kind(code, None, 0).is_some() && in_stsd.contains(code) == false)
            .map(FourCc::to_string)
            .collect();
        assert!(unlisted.is_empty() == true, "sample entries decoded but not listed: {:?}", unlisted);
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
        assert!(boxes[0].children.iter().all(|item| item.children[0].content.is_some()));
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
        assert!(matches!(&item.content, Some(IsobmffContent::QuickTimeText(text)) if text.texts[0].text.as_deref() == Some("Title")));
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
            ("chap partial id", isobmff_box(b"tref", &isobmff_box(b"chap", &[0, 0, 0, 2, 0])), true, vec![Malformed]),
            ("udta text overrun", isobmff_box(b"udta", &isobmff_box(b"\xA9nam", &[0, 9, 0x55, 0xC4, b'x'])), false, vec![Malformed]),
            ("cprt version 1", isobmff_box(b"cprt", &full_box_payload(1, 0, &[0, 0])), false, vec![Unsupported]),
            ("gmin truncated", isobmff_box(b"gmin", &full_box_payload(0, 0, &[0; 10])), false, vec![Malformed]),
            ("clef trailing", isobmff_box(b"clef", &full_box_payload(0, 0, &[0; 9])), true, vec![Malformed]),
            ("chan truncated", isobmff_box(b"chan", &full_box_payload(0, 0, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])), false, vec![Malformed]),
            ("enda invalid", isobmff_box(b"enda", &[0, 7]), true, vec![Malformed]),
            ("mean invalid utf-8", freeform(isobmff_box(b"mean", &full_box_payload(0, 0, b"\xFF"))), true, vec![Malformed]),
            ("name version 1", freeform(isobmff_box(b"name", &full_box_payload(1, 0, b"KEY"))), false, vec![Unsupported]),
            ("dref version 1", isobmff_box(b"dref", &full_box_payload(1, 0, &[0; 4])), false, vec![Unsupported]),
            ("ipro version 1", isobmff_box(b"ipro", &full_box_payload(1, 0, &[0; 2])), false, vec![Unsupported]),
            ("meta version 1", isobmff_box(b"meta", &full_box_payload(1, 0, &[])), false, vec![Unsupported]),
            ("styp valid", isobmff_box(b"styp", b"msdh\0\0\0\0msdh"), true, vec![]),
            ("avcC version 0", isobmff_box(b"avcC", &[0; 7]), false, vec![Unsupported]),
            ("hvcC truncated", isobmff_box(b"hvcC", &[1; 22]), false, vec![Malformed]),
            ("av1C no marker", isobmff_box(b"av1C", &[0x01, 0, 0, 0]), true, vec![Malformed]),
            ("vpcC version 0", isobmff_box(b"vpcC", &full_box_payload(0, 0, &[0; 8])), false, vec![Unsupported]),
            ("esds empty", isobmff_box(b"esds", &full_box_payload(0, 0, &[])), true, vec![Malformed]),
            ("dac3 truncated", isobmff_box(b"dac3", &[0x10, 0x3D]), false, vec![Malformed]),
            ("dec3 truncated", isobmff_box(b"dec3", &[0x18]), false, vec![Malformed]),
            ("dOps version 1", isobmff_box(b"dOps", &[1; 11]), false, vec![Unsupported]),
            ("dfLa no streaminfo", isobmff_box(b"dfLa", &full_box_payload(0, 0, &[0x81, 0, 0, 0])), true, vec![Malformed]),
            ("alac outside sample entry", isobmff_box(b"alac", &[0; 28]), false, vec![]),
            ("pasp zero", isobmff_box(b"pasp", &[0; 8]), true, vec![Malformed]),
            ("clap truncated", isobmff_box(b"clap", &[0; 31]), false, vec![Malformed]),
            ("colr unknown type", isobmff_box(b"colr", b"abcd"), true, vec![]),
            ("btrt trailing", isobmff_box(b"btrt", &[0; 13]), true, vec![Malformed]),
            ("mdcv truncated", isobmff_box(b"mdcv", &[0; 23]), false, vec![Malformed]),
            ("clli valid", isobmff_box(b"clli", &[0, 1, 0, 1]), true, vec![]),
            ("stsd version 2", isobmff_box(b"stsd", &full_box_payload(2, 0, &[0; 4])), false, vec![Unsupported]),
            ("frma truncated", isobmff_box(b"frma", b"av"), false, vec![Malformed]),
            ("schm version 1", isobmff_box(b"schm", &full_box_payload(1, 0, &[0; 8])), false, vec![Unsupported]),
            ("tenc bad iv size", isobmff_box(b"tenc", &full_box_payload(0, 0, &[&[0, 0, 1, 4][..], &[0; 16]].concat())), true, vec![Malformed]),
            ("pssh data truncated", isobmff_box(b"pssh", &full_box_payload(0, 0, &[&[0; 16][..], &[0, 0, 0, 9]].concat())), false, vec![Malformed]),
            ("senc undefined flags", isobmff_box(b"senc", &full_box_payload(0, 1, &[0; 4])), true, vec![Malformed]),
            ("saiz sizes missing", isobmff_box(b"saiz", &full_box_payload(0, 0, &[0, 0, 0, 0, 2])), false, vec![Malformed]),
            ("saio version 2", isobmff_box(b"saio", &full_box_payload(2, 0, &[0; 4])), false, vec![Unsupported]),
            ("pitm truncated", isobmff_box(b"pitm", &full_box_payload(1, 0, &[0, 1])), false, vec![Malformed]),
            ("iinf version 2", isobmff_box(b"iinf", &full_box_payload(2, 0, &[0, 0])), false, vec![Unsupported]),
            ("infe version 4", isobmff_box(b"infe", &full_box_payload(4, 0, &[0; 8])), false, vec![Unsupported]),
            ("iloc invalid width", isobmff_box(b"iloc", &full_box_payload(0, 0, &[0x33, 0, 0, 0])), false, vec![Malformed]),
            ("iref bad child size", isobmff_box(b"iref", &full_box_payload(0, 0, &[0, 0, 0, 4, b'd', b'i', b'm', b'g'])), false, vec![Malformed]),
            ("ipma truncated", isobmff_box(b"ipma", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 1, 1])), false, vec![Malformed]),
            ("ispe trailing", isobmff_box(b"ispe", &full_box_payload(0, 0, &[0; 9])), true, vec![Malformed]),
            ("irot reserved", isobmff_box(b"irot", &[0x10]), true, vec![Malformed]),
            ("xml invalid utf-8", isobmff_box(b"xml ", &full_box_payload(0, 0, b"\xFF")), true, vec![Malformed]),
            ("sdtp version 1", isobmff_box(b"sdtp", &full_box_payload(1, 0, &[0])), false, vec![Unsupported]),
            ("stdp odd byte", isobmff_box(b"stdp", &full_box_payload(0, 0, &[0, 1, 0])), true, vec![Malformed]),
            ("padb truncated", isobmff_box(b"padb", &full_box_payload(0, 0, &[0, 0, 0, 3, 0x11])), false, vec![Malformed]),
            ("stsh truncated", isobmff_box(b"stsh", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1])), false, vec![Malformed]),
            ("subs version 2", isobmff_box(b"subs", &full_box_payload(2, 0, &[0; 4])), false, vec![Unsupported]),
            ("sbgp truncated", isobmff_box(b"sbgp", &full_box_payload(0, 0, &[&b"roll"[..], &[0, 0, 0, 1]].concat())), false, vec![Malformed]),
            ("sgpd bad length", isobmff_box(b"sgpd", &full_box_payload(1, 0, &[&b"roll"[..], &[0, 0, 0, 1, 0, 0, 0, 1, 0]].concat())), false, vec![Malformed]),
            ("mehd version 2", isobmff_box(b"mehd", &full_box_payload(2, 0, &[0; 8])), false, vec![Unsupported]),
            ("trex track 0", isobmff_box(b"trex", &full_box_payload(0, 0, &[&[0; 7][..], &[1], &[0; 12]].concat())), true, vec![Malformed]),
            ("mfhd sequence 0", isobmff_box(b"mfhd", &full_box_payload(0, 0, &[0; 4])), true, vec![Malformed]),
            ("tfhd missing base offset", isobmff_box(b"tfhd", &full_box_payload(0, 1, &[0, 0, 0, 1])), false, vec![Malformed]),
            ("tfdt version 1 short", isobmff_box(b"tfdt", &full_box_payload(1, 0, &[0; 4])), false, vec![Malformed]),
            ("trun records missing", isobmff_box(b"trun", &full_box_payload(0, 0x100, &[0, 0, 0, 2, 0, 0, 0, 1])), false, vec![Malformed]),
            ("sidx timescale 0", isobmff_box(b"sidx", &full_box_payload(0, 0, &[0; 20])), true, vec![Malformed]),
            ("ssix range missing", isobmff_box(b"ssix", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1])), false, vec![Malformed]),
            ("tfra version 2", isobmff_box(b"tfra", &full_box_payload(2, 0, &[0; 12])), false, vec![Unsupported]),
            ("mfro size 0", isobmff_box(b"mfro", &full_box_payload(0, 0, &[0; 4])), false, vec![Malformed]),
            ("prft truncated", isobmff_box(b"prft", &full_box_payload(0, 0, &[0; 15])), false, vec![Malformed]),
            ("emsg unterminated", isobmff_box(b"emsg", &full_box_payload(0, 0, b"urn")), false, vec![Malformed, Malformed, Malformed]),
        ];

        for (name, bytes, decoded, kinds) in cases
        {
            assert_eq!(outcome(&bytes), (decoded, kinds), "{}", name);
        }
    }

    /// Builds a `data` box with a well-known type code, locale and value
    fn data_box(code: u32, locale: u32, value: &[u8]) -> Vec<u8>
    {
        isobmff_box(b"data", &[&code.to_be_bytes()[..], &locale.to_be_bytes(), value].concat())
    }

    /// Returns the decoded iTunes values of the `data` children of `item`
    fn values(item: &IsobmffBox) -> Vec<&ItunesValue>
    {
        item.children
            .iter()
            .filter_map(|child| match &child.content
            {
                | Some(IsobmffContent::ItunesValue(value)) => Some(value),
                | _ => None
            })
            .collect()
    }

    #[test]
    fn test_every_item_value_is_decoded_with_locale()
    {
        // Review probe metadata-repeat: only the first of two values used to be decoded
        let item = isobmff_box(b"\xA9nam", &[data_box(1, 0, b"first"), data_box(1, 0x0000_0409, b"second")].concat());
        let (boxes, session) = walk(&isobmff_box(b"ilst", &item));

        let decoded: Vec<(String, u32)> = values(&boxes[0].children[0]).iter().map(|value| (value.to_string(), value.locale)).collect();
        assert_eq!(decoded.len(), 2);
        assert!(decoded[0].0.contains("\"first\""));
        assert_eq!(decoded[1].1, 0x409);
        assert!(decoded[1].0.contains("Locale: 0x00000409"));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_large_artwork_is_described_and_dump_is_bounded()
    {
        // Review probe metadata-large: an image above 1 MiB used to lose its type and size
        let image = vec![0xAB; 1024 * 1024 + 1];
        let cover = isobmff_box(b"covr", &data_box(13, 0, &image));
        let (boxes, session) = walk(&isobmff_box(b"ilst", &cover));

        let data = &boxes[0].children[0].children[0];
        assert_eq!(values(&boxes[0].children[0])[0].content, ItunesContent::Image { format: "JPEG", data_size: image.len() });
        assert_eq!(data.data.len() as u64, IMAGE_DUMP_LIMIT);
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_tables_above_one_mebibyte_are_decoded()
    {
        let count = 300_000u32;
        let sizes: Vec<u8> = (0..count).flat_map(|_| 7u32.to_be_bytes()).collect();
        let stsz = isobmff_box(b"stsz", &full_box_payload(0, 0, &[&[0, 0, 0, 0][..], &count.to_be_bytes(), &sizes].concat()));
        let (boxes, session) = walk(&stsz);

        assert!(matches!(&boxes[0].content, Some(IsobmffContent::SampleSize(table)) if table.entry_sizes.len() == count as usize));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_payloads_above_decode_limit_are_reported()
    {
        let stts = isobmff_box(b"stts", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]));
        let (boxes, session) = walk_with_limits(&stts, DissectLimits { max_decoded_payload: 8, ..DissectLimits::default() });
        assert!(boxes[0].content.is_none());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::LimitExceeded, "stts")]);
    }

    #[test]
    fn test_media_data_is_read_only_for_dumps()
    {
        let bytes = [ftyp(), isobmff_box(b"mdat", &vec![0x11; 10_000])].concat();

        let mut session = DissectSession::default();
        let boxes = IsobmffDissector::walk(&mut Cursor::new(&bytes), bytes.len() as u64, false, &mut session).unwrap();
        assert!(boxes[1].data.is_empty());

        let (boxes, _) = walk(&bytes);
        assert_eq!(boxes[1].data.len() as u64, DUMP_LIMIT);
        let rendered = VerboseBoxDisplay { box_ref: &boxes[1], verbose: true, show_dump: true }.to_string();
        assert!(rendered.contains("... 4096 of 10000 bytes shown"), "{}", rendered);
    }

    #[test]
    fn test_freeform_items_decode_all_parts()
    {
        let freeform = isobmff_box(
            b"----",
            &[isobmff_box(b"mean", &full_box_payload(0, 0, b"com.apple.iTunes")), isobmff_box(b"name", &full_box_payload(0, 0, b"MOOD")), data_box(1, 0, b"calm")]
                .concat()
        );
        let (boxes, session) = walk(&isobmff_box(b"ilst", &freeform));

        assert!(boxes[0].children[0].children.iter().all(|child| child.content.is_some()));
        assert!(session.report.diagnostics().is_empty());
    }

    #[test]
    fn test_indexed_items_resolve_through_keys()
    {
        let keys_payload = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &(8 + 25u32).to_be_bytes(), b"mdta", b"com.apple.quicktime.title"].concat();
        let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"mdta", &[0; 12], b"\0"].concat()));
        let ilst = isobmff_box(b"ilst", &[isobmff_box(&[0, 0, 0, 1], &data_box(1, 0, b"Clip")), isobmff_box(&[0, 0, 0, 2], &data_box(1, 0, b"?"))].concat());
        let meta = isobmff_box(b"meta", &[full_box_payload(0, 0, &[]), hdlr, isobmff_box(b"keys", &keys_payload), ilst].concat());
        let (boxes, session) = walk(&meta);

        let items = &boxes[0].children[2].children;
        assert!(matches!(&items[0].content, Some(IsobmffContent::MetadataItemKey(item)) if item.key.name == "com.apple.quicktime.title"));
        assert!(items[1].content.is_none());
        assert_eq!(diagnostics(&session), [(DiagnosticKind::Malformed, "meta/ilst/\\x00\\x00\\x00\\x02")]);
    }

    /// Returns files that between them decode every content kind the sample files lack, each with the box type to check
    fn every_content_kind() -> Vec<(&'static [u8; 4], Vec<u8>)>
    {
        let fields = |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|value| value.to_be_bytes()).collect() };
        let streaminfo = [&[0x80, 0, 0, 34][..], &[0x10, 0, 0x10, 0], &[0; 6], &[0x0A, 0xC4, 0x42, 0xF0], &[0; 20]].concat();
        let hvcc = [1, 0x01, 0x60, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 0x5D, 0xF0, 0, 0xFC, 0xFD, 0xF8, 0xF8, 0, 0, 0x0F, 0];
        let clap = fields(&[16, 1, 16, 1, 0, 1, 0, 1]);
        let alac = isobmff_box(b"alac", &full_box_payload(0, 0, &[&[0, 0, 0x10, 0, 0, 16, 40, 10, 14, 2, 0, 255][..], &[0; 12]].concat()));
        let audio_prefix = [&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0][..], &[0; 6], &[0, 2, 0, 16, 0, 0, 0, 0, 0xAC, 0x44, 0, 0]].concat();
        let keys = [&fields(&[0, 1, 8 + 25])[..], b"mdta", b"com.apple.quicktime.title"].concat();
        let mdta = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"mdta", &[0; 12], b"\0"].concat()));
        let indexed = isobmff_box(b"ilst", &isobmff_box(&[0, 0, 0, 1], &data_box(1, 0, b"Clip")));
        let freeform = |child: Vec<u8>| isobmff_box(b"ilst", &isobmff_box(b"----", &child));
        let mut zero_reference = visual_sample_entry(b"avc1", &[]);
        zero_reference[15] = 0;

        vec![
            (b"nmhd", isobmff_box(b"nmhd", &full_box_payload(0, 0, &[]))),
            (b"smhd", isobmff_box(b"smhd", &full_box_payload(0, 0, &[0; 4]))),
            (b"esds", isobmff_box(b"esds", &full_box_payload(0, 0, &[3, 3, 0, 1, 0]))),
            (b"ipro", isobmff_box(b"ipro", &full_box_payload(0, 0, &[0, 0]))),
            (b"keys", isobmff_box(b"meta", &[full_box_payload(0, 0, &[]), mdta, isobmff_box(b"keys", &keys), indexed].concat())),
            (b"stdp", isobmff_box(b"stdp", &full_box_payload(0, 0, &[0, 1]))),
            (b"padb", isobmff_box(b"padb", &full_box_payload(0, 0, &[0, 0, 0, 1, 0x11]))),
            (b"stsh", isobmff_box(b"stsh", &full_box_payload(0, 0, &fields(&[1, 1, 1])))),
            (b"subs", isobmff_box(b"subs", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 4, 0, 0, 0, 0, 0, 0]))),
            (b"irot", isobmff_box(b"irot", &[1])),
            (b"imir", isobmff_box(b"imir", &[0])),
            (b"auxC", isobmff_box(b"auxC", &full_box_payload(0, 0, b"urn:mpeg:hevc:2015:auxid:1\0"))),
            (b"xml ", isobmff_box(b"xml ", &full_box_payload(0, 0, b"<a/>"))),
            (b"bxml", isobmff_box(b"bxml", &full_box_payload(0, 0, &[1, 2]))),
            (b"hvcC", isobmff_box(b"hvcC", &hvcc)),
            (b"av1C", isobmff_box(b"av1C", &[0x81, 0, 0x0C, 0])),
            (b"vpcC", isobmff_box(b"vpcC", &full_box_payload(1, 0, &[0, 10, 0x82, 1, 1, 1, 0, 0]))),
            (b"dac3", isobmff_box(b"dac3", &[0x10, 0x3D, 0xE0])),
            (b"dec3", isobmff_box(b"dec3", &[0x18, 0x00, 0x20, 0x0F, 0x00])),
            (b"dOps", isobmff_box(b"dOps", &[0, 2, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 0])),
            (b"dfLa", isobmff_box(b"dfLa", &full_box_payload(0, 0, &streaminfo))),
            (b"alac", media_with_entries(b"soun", 0, &[isobmff_box(b"alac", &[audio_prefix, alac].concat())])),
            (b"clap", isobmff_box(b"clap", &clap)),
            (b"mdcv", isobmff_box(b"mdcv", &[0; 24])),
            (b"clli", isobmff_box(b"clli", &[0, 1, 0, 1])),
            (b"gmin", isobmff_box(b"gmin", &full_box_payload(0, 0, &[0; 12]))),
            (b"tcmi", isobmff_box(b"tcmi", &full_box_payload(0, 0, &[&[0; 20][..], &[0]].concat()))),
            (b"clef", isobmff_box(b"clef", &full_box_payload(0, 0, &[0; 8]))),
            (b"chan", isobmff_box(b"chan", &full_box_payload(0, 0, &[0; 12]))),
            (b"enda", isobmff_box(b"enda", &[0, 1])),
            (b"cprt", isobmff_box(b"cprt", &full_box_payload(0, 0, &[0x55, 0xC4, b'x', 0]))),
            (b"\xA9nam", isobmff_box(b"udta", &isobmff_box(b"\xA9nam", &[0, 1, 0x55, 0xC4, b'x']))),
            (b"mean", freeform(isobmff_box(b"mean", &full_box_payload(0, 0, b"com.apple.iTunes")))),
            (b"name", freeform(isobmff_box(b"name", &full_box_payload(0, 0, b"MOOD")))),
            (b"ctts", isobmff_box(b"ctts", &full_box_payload(0, 0, &fields(&[1, 1, 0])))),
            (b"stss", isobmff_box(b"stss", &full_box_payload(0, 0, &fields(&[1, 1])))),
            (b"stz2", isobmff_box(b"stz2", &full_box_payload(0, 0, &[0, 0, 0, 8, 0, 0, 0, 1, 5]))),
            (b"co64", isobmff_box(b"co64", &full_box_payload(0, 0, &fields(&[1, 0, 8])))),
            (b"ssix", isobmff_box(b"ssix", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 4]))),
            (b"chap", isobmff_box(b"tref", &isobmff_box(b"chap", &[0, 0, 0, 2]))),
            (b"urn ", isobmff_box(b"urn ", &full_box_payload(0, 0, b"urn:x\0"))),
            (b"uuid", isobmff_box(b"uuid", &[&[0x11; 16][..], b"abcd"].concat())),
            (b"avc1", media_with_entries(b"vide", 0, &[zero_reference])),
            (b"tx3g", media_with_entries(b"text", 0, &[isobmff_box(b"tx3g", &[&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 30]].concat())])),
            (b"wvtt", media_with_entries(b"text", 0, &[isobmff_box(b"wvtt", &[0, 0, 0, 0, 0, 0, 0, 1])])),
            (b"tmcd", media_with_entries(b"tmcd", 0, &[isobmff_box(b"tmcd", &[&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 8], &fields(&[2500, 100]), &[25, 0]].concat())])),
            (b"data", isobmff_box(b"ilst", &isobmff_box(b"covr", &data_box(14, 0, &[0; IMAGE_DUMP_LIMIT as usize + 1])))),
        ]
    }

    #[test]
    fn test_every_content_kind_is_decoded_and_rendered()
    {
        for (box_type, bytes) in every_content_kind()
        {
            let (boxes, _) = walk(&bytes);
            let target = flatten(&boxes).into_iter().find(|b| b.box_type == box_type).expect("target box");
            assert!(target.content.is_some() || box_type == b"uuid", "'{}' was not decoded", target.box_type);

            let output = write_with_failures(|out| render_boxes(&boxes, &DissectOptions::ALL, out));
            assert!(output.contains(target.get_description()), "{}", output);
        }
    }

    #[test]
    fn test_render_shows_only_the_selected_sections_and_hides_technical_boxes()
    {
        let (boxes, _) = walk(&[ftyp(), isobmff_box(b"free", &[]), isobmff_box(b"moov", &[])].concat());
        let only = |show_header, show_data| DissectOptions { show_header, show_data, show_verbose: false, show_dump: false, ..DissectOptions::ALL };

        let header = write_with_failures(|out| render_boxes(&boxes, &only(true, false), out));
        assert!(header.contains("Major Brand") && header.contains("Box Structure") == false, "{}", header);
        let data = write_with_failures(|out| render_boxes(&boxes, &only(false, true), out));
        assert!(data.starts_with("Box Structure:") && data.contains("moov") && data.contains("free") == false, "{}", data);
    }

    #[test]
    fn test_header_without_file_type_box_has_no_brands()
    {
        let output = write_with_failures(|out| render_boxes(&[], &DissectOptions::ALL, out));
        assert_eq!(output, "\nISO Base Media File Format Header:\n\nBox Structure:\n\n");
    }

    #[test]
    fn test_dumps_use_payload_file_offsets()
    {
        // The uuid payload starts after the 8-byte header and the 16-byte user type
        let (boxes, _) = walk(&[ftyp(), isobmff_box(b"uuid", &[&[0; 16][..], b"abcd"].concat())].concat());
        let rendered = VerboseBoxDisplay { box_ref: &boxes[1], verbose: true, show_dump: true }.to_string();
        assert!(rendered.contains("    Raw data:\n    0000002C  61 62 63 64"), "{}", rendered);

        let (boxes, _) = walk(&isobmff_box(b"dref", &dref_payload(1, &url_entry())));
        let rendered = VerboseBoxDisplay { box_ref: &boxes[0], verbose: true, show_dump: true }.to_string();
        assert!(rendered.contains("Raw data (before the first child):\n    00000008"), "{}", rendered);
    }
}
