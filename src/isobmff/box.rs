use crate::isobmff::{content::IsobmffContent, fourcc::FourCc};

/// Represents an ISOBMFF box (also called "atom")
#[derive(Debug, Clone)]
pub struct IsobmffBox
{
    pub offset:       u64,
    pub box_type:     FourCc,
    /// 16-byte extended type of `uuid` boxes, part of the header
    pub user_type:    Option<[u8; 16]>,
    pub size:         u64,
    pub header_size:  u64,
    pub is_container: bool,
    pub children:     Vec<IsobmffBox>,
    /// Prefix before the first child of containers that have one; for leaf boxes, a bounded payload prefix kept for
    /// hexdumps
    pub data:         Vec<u8>,
    pub content:      Option<IsobmffContent>
}

impl IsobmffBox
{
    /// Create a new leaf ISOBMFF box without payload
    pub fn new(offset: u64, box_type: FourCc, user_type: Option<[u8; 16]>, size: u64, header_size: u64) -> Self
    {
        Self { offset, box_type, user_type, size, header_size, is_container: false, children: Vec::new(), data: Vec::new(), content: None }
    }

    /// Get human-readable description of box type
    pub fn get_description(&self) -> &'static str
    {
        get_box_description(&self.box_type)
    }

    /// Get the data size (excluding header)
    pub fn data_size(&self) -> u64
    {
        self.size.saturating_sub(self.header_size)
    }
}

/// Get human-readable description for box types
pub fn get_box_description(box_type: &FourCc) -> &'static str
{
    match box_type.as_bytes()
    {
        // File-level boxes
        | b"ftyp" => "File Type and Compatibility",
        | b"moov" => "Movie Metadata Container",
        | b"mdat" => "Media Data",
        | b"free" => "Free Space",
        | b"skip" => "Free Space",
        | b"moof" => "Movie Fragment",
        | b"mfra" => "Movie Fragment Random Access",
        | b"meta" => "Metadata Container",
        | b"pdin" => "Progressive Download Information",
        | b"styp" => "Segment Type",
        | b"sidx" => "Segment Index",

        // Movie box children
        | b"mvhd" => "Movie Header",
        | b"trak" => "Track Container",
        | b"mvex" => "Movie Extends",
        | b"udta" => "User Data",
        | b"iods" => "Initial Object Descriptor",

        // Track box children
        | b"tkhd" => "Track Header",
        | b"tref" => "Track Reference",
        | b"edts" => "Edit List Container",
        | b"mdia" => "Media Container",

        // Track reference box children
        | b"chap" => "Chapter Track Reference",
        | b"tmcd" => "Timecode",
        | b"hint" => "Hint Track Reference",
        | b"subt" => "Subtitle Track Reference",
        | b"thmb" => "Thumbnail Track Reference",
        | b"auxl" => "Auxiliary Reference",
        | b"vdep" => "Auxiliary Depth Video Reference",
        | b"forc" => "Forced Subtitle Track Reference",
        | b"folw" => "Subtitle Follow Reference",
        | b"gmhd" => "Base Media Header (QuickTime)",
        | b"gmin" => "Base Media Information (QuickTime)",
        | b"tcmi" => "Timecode Media Information (QuickTime)",
        | b"tapt" => "Track Aperture Mode Dimensions (QuickTime)",
        | b"clef" => "Clean Aperture Dimensions (QuickTime)",
        | b"prof" => "Production Aperture Dimensions (QuickTime)",
        | b"enof" => "Encoded Pixels Dimensions (QuickTime)",
        | b"\xA9des" => "Description (QuickTime)",
        | b"sync" => "Sync Track Reference",
        | b"scpt" => "Script Track Reference",
        | b"ssrc" => "Non-Primary Source",
        | b"cdsc" => "Content Description Track Reference",

        // Edit box children
        | b"elst" => "Edit List",

        // Media box children
        | b"mdhd" => "Media Header",
        | b"hdlr" => "Handler Reference",
        | b"minf" => "Media Information",

        // Media information box children
        | b"vmhd" => "Video Media Header",
        | b"smhd" => "Sound Media Header",
        | b"hmhd" => "Hint Media Header",
        | b"nmhd" => "Null Media Header",
        | b"dinf" => "Data Information",
        | b"stbl" => "Sample Table",

        // Data information box children
        | b"dref" => "Data Reference",
        | b"url " => "Data Entry URL",
        | b"urn " => "Data Entry URN",

        // Sample table box children
        | b"stsd" => "Sample Description",
        | b"stts" => "Time-to-Sample",
        | b"ctts" => "Composition Time-to-Sample",
        | b"stsc" => "Sample-to-Chunk",
        | b"stsz" => "Sample Sizes",
        | b"stz2" => "Compact Sample Sizes",
        | b"stco" => "Chunk Offset (32-bit)",
        | b"co64" => "Chunk Offset (64-bit)",
        | b"stss" => "Sync Sample Table",
        | b"stsh" => "Shadow Sync Sample",
        | b"padb" => "Padding Bits",
        | b"stdp" => "Sample Degradation Priority",
        | b"sdtp" => "Sample Dependency",
        | b"sbgp" => "Sample-to-Group",
        | b"sgpd" => "Sample Group Description",
        | b"subs" => "Sub-Sample Information",

        // Movie extends box children
        | b"mehd" => "Movie Extends Header",
        | b"trex" => "Track Extends Defaults",
        | b"leva" => "Level Assignment",

        // Movie fragment box children
        | b"mfhd" => "Movie Fragment Header",
        | b"traf" => "Track Fragment",

        // Track fragment box children
        | b"tfhd" => "Track Fragment Header",
        | b"trun" => "Track Fragment Run",
        | b"tfdt" => "Track Fragment Decode Time",

        // Movie fragment random access box children
        | b"tfra" => "Track Fragment Random Access",
        | b"mfro" => "Movie Fragment Random Access Offset",

        // Metadata box children
        | b"iloc" => "Item Location",
        | b"ipro" => "Item Protection",
        | b"iinf" => "Item Information",
        | b"xml " => "XML Metadata",
        | b"bxml" => "Binary XML Metadata",
        | b"pitm" => "Primary Item",
        | b"idat" => "Item Data",
        | b"iref" => "Item Reference",
        | b"infe" => "Item Information Entry",
        | b"iprp" => "Item Properties",
        | b"ipco" => "Item Property Container",
        | b"ipma" => "Item Property Association",
        | b"ispe" => "Image Spatial Extents",
        | b"pixi" => "Pixel Information",
        | b"irot" => "Image Rotation",
        | b"imir" => "Image Mirror",
        | b"auxC" => "Auxiliary Type",

        // User data box children
        | b"cprt" => "Copyright",
        | b"name" => "Name",
        | b"\xA9nam" => "Name (iTunes)",
        | b"\xA9ART" => "Artist (iTunes)",
        | b"\xA9alb" => "Album (iTunes)",
        | b"\xA9day" => "Year (iTunes)",
        | b"\xA9cmt" => "Comment (iTunes)",
        | b"\xA9gen" => "Genre (iTunes)",
        | b"\xA9too" => "Encoding Tool (iTunes)",
        | b"\xA9wrt" => "Composer (iTunes)",
        | b"\xA9grp" => "Grouping (iTunes)",
        | b"\xA9lyr" => "Lyrics (iTunes)",
        | b"trkn" => "Track Number (iTunes)",
        | b"disk" => "Disk Number (iTunes)",
        | b"tmpo" => "Tempo (iTunes)",
        | b"covr" => "Cover Art (iTunes)",
        | b"aART" => "Album Artist (iTunes)",
        | b"----" => "Custom iTunes Metadata",
        | b"ilst" => "iTunes Metadata List",
        | b"keys" => "Metadata Item Keys",
        | b"mean" => "iTunes Metadata Mean",
        | b"data" => "iTunes Metadata Data",
        | b"keyw" => "Keywords",
        | b"catg" => "Category",
        | b"purl" => "Podcast URL",
        | b"egid" => "Episode Global Unique ID",
        | b"desc" => "Description",
        | b"ldes" => "Long Description",
        | b"sdes" => "Short Description",

        // Sample description entries (video)
        | b"avc1" => "AVC/H.264 Video",
        | b"avc2" => "AVC/H.264 Video (with extractors or aggregators)",
        | b"avc3" => "AVC/H.264 Video (parameter sets may be in-band)",
        | b"avc4" => "AVC/H.264 Video (parameter sets may be in-band, with extractors or aggregators)",
        | b"hvc1" => "HEVC/H.265 Video",
        | b"hev1" => "HEVC/H.265 Video (parameter sets may be in-band)",
        | b"mp4v" => "MPEG-4 Visual",
        | b"s263" => "H.263 Video",
        | b"vp08" => "VP8 Video",
        | b"vp09" => "VP9 Video",
        | b"av01" => "AV1 Video",
        | b"dvh1" => "Dolby Vision HEVC",
        | b"dvhe" => "Dolby Vision HEVC (parameter sets may be in-band)",
        | b"dva1" => "Dolby Vision AVC",
        | b"dvav" => "Dolby Vision AVC (parameter sets may be in-band)",
        | b"mjp2" => "Motion JPEG 2000",
        | b"apch" => "Apple ProRes 422 HQ",
        | b"apcn" => "Apple ProRes 422",
        | b"apcs" => "Apple ProRes 422 LT",
        | b"apco" => "Apple ProRes 422 Proxy",
        | b"ap4h" => "Apple ProRes 4444",
        | b"ap4x" => "Apple ProRes 4444 XQ",

        // Sample description entries (audio)
        | b"mp4a" => "MPEG-4 Audio (codec in esds)",
        | b"samr" => "AMR Narrow-Band Audio",
        | b"sawb" => "AMR Wide-Band Audio",
        | b"sawp" => "AMR Wide-Band+ Audio",
        | b"ac-3" => "AC-3 Audio (Dolby Digital)",
        | b"ec-3" => "Enhanced AC-3 Audio (Dolby Digital Plus)",
        | b"ac-4" => "AC-4 Audio (Dolby AC-4)",
        | b"mha1" => "MPEG-H 3D Audio",
        | b"mhm1" => "MPEG-H 3D Audio (MHAS stream)",
        | b"dtsc" => "DTS Coherent Acoustics",
        | b"dtsh" => "DTS-HD High Resolution",
        | b"dtsl" => "DTS-HD Master Audio",
        | b"dtse" => "DTS Express",
        | b"alac" => "Apple Lossless Audio",
        | b"fLaC" => "FLAC Audio",
        | b"Opus" => "Opus Audio",
        | b"mp3 " | b".mp3" => "MPEG-1/2 Audio Layer III",
        | b"alaw" => "A-law Audio",
        | b"ulaw" => "μ-law Audio",
        | b"sowt" => "PCM Signed Little-Endian",
        | b"twos" => "PCM Signed Big-Endian",
        | b"raw " => "Uncompressed (QuickTime)",
        | b"lpcm" => "Linear PCM",
        | b"in24" => "PCM 24-bit Integer (QuickTime)",
        | b"in32" => "PCM 32-bit Integer (QuickTime)",
        | b"fl32" => "PCM 32-bit Float (QuickTime)",
        | b"fl64" => "PCM 64-bit Float (QuickTime)",
        | b"ipcm" => "Integer PCM",
        | b"fpcm" => "Floating-Point PCM",

        // Sample description entries (text/subtitle)
        | b"tx3g" => "3GPP Timed Text",
        | b"text" => "QuickTime Text",
        | b"wvtt" => "WebVTT Subtitle",
        | b"stpp" => "XML Subtitle",
        | b"c608" => "CEA-608 Closed Captions",
        | b"c708" => "CEA-708 Closed Captions",

        // Sample description entries (metadata)
        | b"mett" => "Metadata Text",
        | b"metx" => "Metadata XML",
        | b"urim" => "URI Metadata",

        // Protection/encryption boxes
        | b"sinf" => "Protection Scheme Information",
        | b"frma" => "Original Format",
        | b"schm" => "Scheme Type",
        | b"schi" => "Scheme Information",
        | b"tenc" => "Track Encryption",
        | b"pssh" => "Protection System Specific Header",
        | b"senc" => "Sample Encryption",
        | b"saiz" => "Sample Auxiliary Information Sizes",
        | b"saio" => "Sample Auxiliary Information Offsets",
        | b"encv" => "Encrypted Video Sample Entry",
        | b"enca" => "Encrypted Audio Sample Entry",
        | b"enct" => "Encrypted Text Sample Entry",

        // Additional container boxes
        | b"rinf" => "Restricted Scheme Information",
        | b"trgr" => "Track Grouping",
        | b"grpl" => "Group List",

        // QuickTime specific
        | b"wide" => "QuickTime Wide Atom (deprecated)",
        | b"pnot" => "Preview",
        | b"clip" => "Clipping",
        | b"crgn" => "Clipping Region",
        | b"matt" => "Matte",
        | b"kmat" => "Compressed Matte",
        | b"load" => "Track Load Settings",
        | b"imap" => "Track Input Map",
        | b"uuid" => "User Extension (UUID)",

        // Additional audio/video configuration boxes
        | b"esds" => "MPEG-4 Elementary Stream Descriptor",
        | b"avcC" => "AVC Configuration",
        | b"hvcC" => "HEVC Configuration",
        | b"vpcC" => "VP Codec Configuration",
        | b"av1C" => "AV1 Configuration",
        | b"dac3" => "AC-3 Specific Box",
        | b"dec3" => "Enhanced AC-3 Specific Box",
        | b"dOps" => "Opus Specific",
        | b"dfLa" => "FLAC Specific",
        | b"wave" => "QuickTime Sound Extensions",
        | b"chan" => "Audio Channel Layout (QuickTime)",
        | b"enda" => "Audio Endianness (QuickTime)",
        | b"dvc1" => "VC-1 Configuration",
        | b"btrt" => "Bit Rate",
        | b"colr" => "Color Information",
        | b"pasp" => "Pixel Aspect Ratio",
        | b"clap" => "Clean Aperture",
        | b"mdcv" => "Mastering Display Color Volume",
        | b"clli" => "Content Light Level",
        | b"fiel" => "Field/Frame Information",

        // Additional iTunes metadata boxes
        | b"\xA9cpy" => "Copyright (iTunes)",
        | b"\xA9dir" => "Director (iTunes)",
        | b"\xA9ed1" => "Edit Date 1 (iTunes)",
        | b"\xA9ed2" => "Edit Date 2 (iTunes)",
        | b"\xA9ed3" => "Edit Date 3 (iTunes)",
        | b"\xA9fmt" => "Format (iTunes)",
        | b"\xA9inf" => "Information (iTunes)",
        | b"\xA9prd" => "Producer (iTunes)",
        | b"\xA9prf" => "Performers (iTunes)",
        | b"\xA9req" => "Requirements (iTunes)",
        | b"\xA9src" => "Source (iTunes)",
        | b"\xA9swr" => "Software (iTunes)",
        | b"gnre" => "Genre (iTunes old)",
        | b"hdvd" => "HD Video (iTunes)",
        | b"pgap" => "Gapless Playback (iTunes)",
        | b"pcst" => "Podcast (iTunes)",
        | b"cpil" => "Compilation (iTunes)",
        | b"rtng" => "Rating (iTunes)",
        | b"stik" => "Media Type (iTunes)",
        | b"tven" => "TV Episode (iTunes)",
        | b"tves" => "TV Episode Number (iTunes)",
        | b"tvnn" => "TV Network Name (iTunes)",
        | b"tvsh" => "TV Show Name (iTunes)",
        | b"tvsn" => "TV Season (iTunes)",
        | b"apID" => "Apple Store Account (iTunes)",
        | b"akID" => "Apple Store Kind (iTunes)",
        | b"atID" => "Album iTunes ID (iTunes)",
        | b"cnID" => "iTunes Catalog ID (iTunes)",
        | b"geID" => "Genre iTunes ID (iTunes)",
        | b"plID" => "Playlist iTunes ID (iTunes)",
        | b"sfID" => "Store Front ID (iTunes)",
        | b"soaa" => "Sort Album Artist (iTunes)",
        | b"soal" => "Sort Album (iTunes)",
        | b"soar" => "Sort Artist (iTunes)",
        | b"soco" => "Sort Composer (iTunes)",
        | b"sonm" => "Sort Name (iTunes)",
        | b"sosn" => "Sort Show (iTunes)",
        | b"xid " => "Vendor ID (iTunes)",

        // Additional DASH/streaming boxes (not duplicating existing ones)
        | b"tfxd" => "Track Fragment Extended Decode Time",
        | b"tfrf" => "Track Fragment Reference",
        | b"ssix" => "Subsegment Index",
        | b"prft" => "Producer Reference Time",
        | b"emsg" => "Event Message",

        // Default
        | _ => "Unknown Box Type"
    }
}
