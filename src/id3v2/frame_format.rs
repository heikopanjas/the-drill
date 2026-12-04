//! Frame format flags: the transformations applied to a frame's data and the bytes they add after the frame header

use anyhow::Context;

use crate::{
    Result,
    byte_reader::ByteReader,
    id3v2::tools::{decode_synchsafe_int, remove_unsynchronization}
};

/// ID3v2.3 flag: zlib compression, with a 4-byte decompressed size after the header
const V3_COMPRESSION: u16 = 0x0080;
/// ID3v2.3 flag: encryption, with a 1-byte method after the header
const V3_ENCRYPTION: u16 = 0x0040;
/// ID3v2.3 flag: grouping, with a 1-byte group identifier after the header
const V3_GROUPING: u16 = 0x0020;
/// ID3v2.3 flags that are defined: three status and three format flags
const V3_DEFINED: u16 = 0xE000 | V3_COMPRESSION | V3_ENCRYPTION | V3_GROUPING;

/// ID3v2.4 flag: grouping, with a 1-byte group identifier after the header
const V4_GROUPING: u16 = 0x0040;
/// ID3v2.4 flag: zlib compression; requires a data length indicator
const V4_COMPRESSION: u16 = 0x0008;
/// ID3v2.4 flag: encryption, with a 1-byte method after the header
const V4_ENCRYPTION: u16 = 0x0004;
/// ID3v2.4 flag: unsynchronisation of everything after the frame header
const V4_UNSYNCHRONISATION: u16 = 0x0002;
/// ID3v2.4 flag: a 4-byte synchsafe data length indicator after the header
const V4_DATA_LENGTH: u16 = 0x0001;
/// ID3v2.4 flags that are defined: three status and five format flags
const V4_DEFINED: u16 = 0x7000 | V4_GROUPING | V4_COMPRESSION | V4_ENCRYPTION | V4_UNSYNCHRONISATION | V4_DATA_LENGTH;

/// Decoded format flags of a frame and the information they add after the frame header
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameFormat
{
    /// Group identifier of grouped frames
    pub group_id:          Option<u8>,
    /// Encryption method of encrypted frames
    pub encryption_method: Option<u8>,
    /// ID3v2.3 decompressed size, or ID3v2.4 data length indicator
    pub data_length:       Option<u32>,
    /// Whether the data is zlib-compressed
    pub compressed:        bool,
    /// Whether unsynchronisation was undone for this frame
    pub unsynchronised:    bool
}

impl FrameFormat
{
    /// Undoes the format transformations of a frame's on-disk data and returns the format with the frame data
    ///
    /// ID3v2.4 first undoes unsynchronisation, when the frame flag or the tag-wide flag `tag_unsynchronised` is set,
    /// then reads the group identifier, encryption method and data length indicator in that order. ID3v2.3 reads the
    /// decompressed size, encryption method and group identifier; its unsynchronisation applies to the whole tag. Unknown
    /// flags, compression without a data length indicator and a data length indicator that disagrees with the data are
    /// recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the bytes the flags announce are missing, or a data length indicator is not synchsafe
    pub fn decode(encoded: &[u8], flags: u16, version_major: u8, tag_unsynchronised: bool, problems: &mut Vec<String>) -> Result<(Self, Vec<u8>)>
    {
        if version_major == 4
        {
            Self::decode_v4(encoded, flags, tag_unsynchronised, problems)
        }
        else
        {
            Self::decode_v3(encoded, flags, problems)
        }
    }

    /// Decodes ID3v2.4 frame format flags
    fn decode_v4(encoded: &[u8], flags: u16, tag_unsynchronised: bool, problems: &mut Vec<String>) -> Result<(Self, Vec<u8>)>
    {
        report_unknown_flags(flags, V4_DEFINED, problems);
        let unsynchronised = flags & V4_UNSYNCHRONISATION != 0 || tag_unsynchronised == true;
        let bytes = if unsynchronised == true
        {
            remove_unsynchronization(encoded).0
        }
        else
        {
            encoded.to_vec()
        };

        let mut reader = ByteReader::new(&bytes);
        let group_id = read_if(flags & V4_GROUPING != 0, || reader.u8()).context("Frame is missing its group identifier")?;
        let encryption_method = read_if(flags & V4_ENCRYPTION != 0, || reader.u8()).context("Frame is missing its encryption method")?;
        let data_length =
            read_if(flags & V4_DATA_LENGTH != 0, || decode_synchsafe_int(reader.bytes(4)?)).context("Frame data length indicator is missing or not synchsafe")?;
        let compressed = flags & V4_COMPRESSION != 0;
        let data = reader.rest().to_vec();

        if compressed == true && data_length.is_none() == true
        {
            problems.push("compressed frame has no data length indicator".to_string());
        }
        if let Some(length) = data_length &&
            compressed == false &&
            encryption_method.is_none() == true &&
            length as usize != data.len()
        {
            problems.push(format!("data length indicator is {}, but the frame data is {} bytes", length, data.len()));
        }

        Ok((FrameFormat { group_id, encryption_method, data_length, compressed, unsynchronised }, data))
    }

    /// Decodes ID3v2.3 frame format flags
    fn decode_v3(encoded: &[u8], flags: u16, problems: &mut Vec<String>) -> Result<(Self, Vec<u8>)>
    {
        report_unknown_flags(flags, V3_DEFINED, problems);
        let mut reader = ByteReader::new(encoded);
        let data_length = read_if(flags & V3_COMPRESSION != 0, || reader.u32()).context("Frame is missing its decompressed size")?;
        let encryption_method = read_if(flags & V3_ENCRYPTION != 0, || reader.u8()).context("Frame is missing its encryption method")?;
        let group_id = read_if(flags & V3_GROUPING != 0, || reader.u8()).context("Frame is missing its group identifier")?;
        let data = reader.rest().to_vec();

        Ok((FrameFormat { group_id, encryption_method, data_length, compressed: flags & V3_COMPRESSION != 0, unsynchronised: false }, data))
    }

    /// Returns why the frame data cannot be decoded, if it is compressed or encrypted
    pub fn opaque_reason(&self) -> Option<String>
    {
        match (self.compressed, self.encryption_method)
        {
            | (_, Some(method)) => Some(format!("frame is encrypted with method {}; its content is not decoded", method)),
            | (true, None) => Some("frame is zlib-compressed; its content is not decoded".to_string()),
            | (false, None) => None
        }
    }

    /// Returns short descriptions of the transformations and additions, empty for a plain frame
    pub fn describe(&self) -> Vec<String>
    {
        let mut parts = Vec::new();
        if self.unsynchronised == true
        {
            parts.push("unsynchronised".to_string());
        }
        if self.compressed == true
        {
            parts.push("compressed".to_string());
        }
        if let Some(method) = self.encryption_method
        {
            parts.push(format!("encrypted with method {}", method));
        }
        if let Some(group) = self.group_id
        {
            parts.push(format!("group {}", group));
        }
        if let Some(length) = self.data_length
        {
            parts.push(format!("data length {}", length));
        }
        parts
    }
}

/// Reads a value with `read` only when `present` is true
fn read_if<T>(present: bool, read: impl FnOnce() -> Result<T>) -> Result<Option<T>>
{
    if present == true
    {
        read().map(Some)
    }
    else
    {
        Ok(None)
    }
}

/// Records a problem if flags outside `defined` are set
fn report_unknown_flags(flags: u16, defined: u16, problems: &mut Vec<String>)
{
    if flags & !defined != 0
    {
        problems.push(format!("undefined frame flags 0x{:04X} are set", flags & !defined));
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    /// Decodes a frame and returns the format, the data and the problems
    fn decode(encoded: &[u8], flags: u16, version: u8, tag_unsynchronised: bool) -> (FrameFormat, Vec<u8>, Vec<String>)
    {
        let mut problems = Vec::new();
        let (format, data) = FrameFormat::decode(encoded, flags, version, tag_unsynchronised, &mut problems).unwrap();
        (format, data, problems)
    }

    #[test]
    fn test_v4_frame_unsynchronisation_is_undone()
    {
        // Review probe id3-unsync: FF 00 E0 must become FF E0 before the text is decoded
        let (format, data, problems) = decode(&[0x00, 0x41, 0xFF, 0x00, 0xE0, 0x42], V4_UNSYNCHRONISATION, 4, false);
        assert_eq!(data, [0x00, 0x41, 0xFF, 0xE0, 0x42]);
        assert!(format.unsynchronised);
        assert!(problems.is_empty());

        let (_, data, _) = decode(&[0xFF, 0x00, 0x00], 0, 4, true);
        assert_eq!(data, [0xFF, 0x00]);
    }

    #[test]
    fn test_v4_additions_in_flag_order()
    {
        let flags = V4_GROUPING | V4_ENCRYPTION | V4_DATA_LENGTH;
        let (format, data, _) = decode(&[7, 3, 0, 0, 0, 2, 0xAA, 0xBB], flags, 4, false);
        assert_eq!((format.group_id, format.encryption_method, format.data_length), (Some(7), Some(3), Some(2)));
        assert_eq!(data, [0xAA, 0xBB]);
        assert!(format.opaque_reason().is_some());
    }

    #[test]
    fn test_v4_data_length_indicator_checks()
    {
        let (_, _, problems) = decode(&[0, 0, 0, 5, 1, 2], V4_DATA_LENGTH, 4, false);
        assert_eq!(problems, ["data length indicator is 5, but the frame data is 2 bytes"]);

        let (format, _, problems) = decode(&[0x78, 0x9C], V4_COMPRESSION, 4, false);
        assert!(format.compressed);
        assert_eq!(problems, ["compressed frame has no data length indicator"]);

        let mut problems = Vec::new();
        assert!(FrameFormat::decode(&[0, 0, 0x80, 0], V4_DATA_LENGTH, 4, false, &mut problems).is_err());
        assert!(FrameFormat::decode(&[1], V4_GROUPING | V4_ENCRYPTION, 4, false, &mut problems).is_err());
    }

    #[test]
    fn test_v3_additions_in_flag_order()
    {
        let flags = V3_COMPRESSION | V3_ENCRYPTION | V3_GROUPING;
        let (format, data, _) = decode(&[0, 0, 1, 0, 4, 9, 0x78], flags, 3, false);
        assert_eq!((format.data_length, format.encryption_method, format.group_id), (Some(256), Some(4), Some(9)));
        assert_eq!(data, [0x78]);
        assert!(format.compressed);
        assert!(format.unsynchronised == false);
    }

    #[test]
    fn test_unknown_flags_are_reported()
    {
        let (_, _, problems) = decode(b"x", 0x0010, 4, false);
        assert_eq!(problems, ["undefined frame flags 0x0010 are set"]);
        let (_, _, problems) = decode(b"x", 0x0002, 3, false);
        assert_eq!(problems, ["undefined frame flags 0x0002 are set"]);
    }

    /// Returns the error of decoding each proper prefix of `encoded`
    fn prefix_errors(encoded: &[u8], flags: u16, version: u8) -> Vec<String>
    {
        (0..encoded.len()).map(|len| FrameFormat::decode(&encoded[..len], flags, version, false, &mut Vec::new()).unwrap_err().to_string()).collect()
    }

    #[test]
    fn test_v4_truncated_additions_error()
    {
        let errors = prefix_errors(&[7, 3, 0, 0, 0, 2], V4_GROUPING | V4_ENCRYPTION | V4_DATA_LENGTH, 4);
        let data_length = "Frame data length indicator is missing or not synchsafe";
        assert_eq!(errors, ["Frame is missing its group identifier", "Frame is missing its encryption method", data_length, data_length, data_length, data_length]);
    }

    #[test]
    fn test_v3_truncated_additions_error()
    {
        let errors = prefix_errors(&[0, 0, 1, 0, 4, 9], V3_COMPRESSION | V3_ENCRYPTION | V3_GROUPING, 3);
        let size = "Frame is missing its decompressed size";
        assert_eq!(errors, [size, size, size, size, "Frame is missing its encryption method", "Frame is missing its group identifier"]);
    }

    #[test]
    fn test_describe_lists_every_transformation_and_addition()
    {
        let format =
            FrameFormat { group_id: Some(9), encryption_method: Some(3), data_length: Some(20), compressed: true, unsynchronised: true };
        assert_eq!(format.describe(), ["unsynchronised", "compressed", "encrypted with method 3", "group 9", "data length 20"]);
        assert_eq!(format.opaque_reason().unwrap(), "frame is encrypted with method 3; its content is not decoded");

        let compressed = FrameFormat { compressed: true, ..FrameFormat::default() };
        assert_eq!(compressed.opaque_reason().unwrap(), "frame is zlib-compressed; its content is not decoded");
        assert!(FrameFormat::default().describe().is_empty());
    }

    #[test]
    fn test_plain_frame_is_unchanged()
    {
        let (format, data, problems) = decode(b"\x03text", 0x6000, 4, false);
        assert_eq!((format, data.as_slice()), (FrameFormat::default(), &b"\x03text"[..]));
        assert!(problems.is_empty());
    }
}
