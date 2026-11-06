//! Dissected ID3v2 tag model

use crate::id3v2::frame::{FrameOffset, Id3v2Frame};

/// Size of the fixed ID3v2 tag header
pub const TAG_HEADER_SIZE: usize = 10;

/// Header flag: tag-level unsynchronisation is applied
pub const FLAG_UNSYNCHRONISATION: u8 = 0x80;
/// Header flag: an extended header follows the tag header
pub const FLAG_EXTENDED_HEADER: u8 = 0x40;
/// Header flag: the tag is experimental
pub const FLAG_EXPERIMENTAL: u8 = 0x20;
/// Header flag (ID3v2.4 only): a footer follows the tag
pub const FLAG_FOOTER: u8 = 0x10;

/// A dissected ID3v2 tag
#[derive(Debug, Clone)]
pub struct Id3v2Tag
{
    /// The 10 header bytes as stored in the file
    pub header_bytes: [u8; TAG_HEADER_SIZE],
    /// The 10 footer bytes, when the ID3v2.4 footer flag is set and the footer is within the file
    pub footer_bytes: Option<[u8; TAG_HEADER_SIZE]>,
    /// Tag body; absent when only the header was requested, the tag is empty, or the body does not fit in the file
    pub body:         Option<Id3v2TagBody>
}

impl Id3v2Tag
{
    /// Returns the major version (3 for ID3v2.3, 4 for ID3v2.4)
    pub fn version_major(&self) -> u8
    {
        self.header_bytes[3]
    }

    /// Returns the revision number
    pub fn version_minor(&self) -> u8
    {
        self.header_bytes[4]
    }

    /// Returns the header flags byte
    pub fn flags(&self) -> u8
    {
        self.header_bytes[5]
    }

    /// Returns the size bytes of the header, a synchsafe integer
    pub fn size_bytes(&self) -> &[u8]
    {
        &self.header_bytes[6..TAG_HEADER_SIZE]
    }

    /// Returns the declared tag size, excluding the header and footer
    ///
    /// The size is decoded from the low 7 bits of each byte; bytes violating the synchsafe format are reported
    /// separately.
    pub fn size(&self) -> u32
    {
        crate::id3v2::tools::decode_synchsafe_masked(self.size_bytes())
    }

    /// Returns true if the ID3v2.4 footer flag is set
    pub fn has_footer(&self) -> bool
    {
        self.version_major() == 4 && self.flags() & FLAG_FOOTER != 0
    }
}

/// Contents of an ID3v2 tag after its header
#[derive(Debug, Clone)]
pub struct Id3v2TagBody
{
    /// Body length after removing ID3v2.3 tag-level unsynchronisation; ID3v2.4 undoes it per frame instead
    pub unsynchronised_len: Option<usize>,
    /// Extended header, when the flag is set and the header is valid
    pub extended_header:    Option<ExtendedHeader>,
    /// Frames in tag order
    pub frames:             Vec<Id3v2Frame>,
    /// Position where padding begins
    pub padding_offset:     Option<FrameOffset>,
    /// Number of padding bytes
    pub padding_len:        usize
}

/// A valid extended header
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedHeader
{
    /// Size as declared in the extended header (ID3v2.3 excludes the size field itself, ID3v2.4 includes it)
    pub declared_size: usize,
    /// Offset of the first frame in the tag body
    pub frames_start:  usize,
    /// ID3v2.4: the tag is an update of an earlier tag
    pub is_update:     bool,
    /// CRC-32 of the tag data, when present
    pub crc:           Option<u32>,
    /// ID3v2.4 tag restrictions byte, when present
    pub restrictions:  Option<u8>,
    /// ID3v2.3 declared padding size
    pub padding_size:  Option<u32>
}
