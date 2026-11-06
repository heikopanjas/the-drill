//! Dissected ID3v2 tag model

use crate::id3v2::frame::Id3v2Frame;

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

    /// Returns the declared tag size, excluding the header
    pub fn size(&self) -> u32
    {
        crate::id3v2::tools::decode_synchsafe_int(self.size_bytes())
    }
}

/// Contents of an ID3v2 tag after its header
#[derive(Debug, Clone)]
pub struct Id3v2TagBody
{
    /// Body length after removing tag-level unsynchronisation, when the unsynchronisation flag is set
    pub unsynchronised_len: Option<usize>,
    /// Extended header, when the flag is set and the header is valid
    pub extended_header:    Option<ExtendedHeader>,
    /// Frames in tag order
    pub frames:             Vec<FrameEntry>,
    /// Offset where padding or other non-frame data ends the frame list
    pub padding_offset:     Option<usize>
}

/// Location of a valid extended header
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedHeader
{
    /// Size as declared in the extended header (ID3v2.3 excludes the size field itself, ID3v2.4 includes it)
    pub declared_size: usize,
    /// Offset of the first frame in the tag body
    pub frames_start:  usize
}

/// One frame header found while walking the frame list
#[derive(Debug, Clone)]
pub enum FrameEntry
{
    /// A frame whose ID is defined for the tag's version, with its data and decoded content
    Frame(Id3v2Frame),
    /// A frame whose ID is not defined for the tag's version; only its header is kept
    Undefined(Id3v2Frame)
}
