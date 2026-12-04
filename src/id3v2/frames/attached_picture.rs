use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, decode_iso88591_string, decode_text_with_encoding_simple, find_terminator_offset, get_terminator_length},
    printable::Printable,
    require
};

/// Attached Picture Frame (APIC)
///
/// Structure: Text encoding + MIME type + Picture type + Description + Picture data
#[derive(Debug, Clone)]
pub struct AttachedPictureFrame
{
    pub encoding:     TextEncoding,
    pub mime_type:    String,
    pub picture_type: u8,
    pub description:  String,
    pub picture_data: Vec<u8>
}

impl AttachedPictureFrame
{
    /// Parse an APIC frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is too short, the encoding is unknown, the MIME type or description is unterminated, or
    /// the picture type is missing
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.len() >= 2, Err(anyhow!("Picture frame data too short")));

        let encoding = TextEncoding::from_byte(data[0])?;

        // MIME type (null-terminated, ISO-8859-1)
        let mime_data = &data[1..];
        let mime_len = find_terminator_offset(mime_data, TextEncoding::Iso88591).ok_or_else(|| anyhow!("Picture frame MIME type not null-terminated"))?;
        let mime_type = decode_iso88591_string(&mime_data[..mime_len]);

        // Picture type (1 byte)
        let picture_type = *mime_data.get(mime_len + 1).ok_or_else(|| anyhow!("Picture frame missing picture type"))?;

        // Description (null-terminated according to encoding), followed by the picture data
        let description_data = &mime_data[mime_len + 2..];
        let description_len = find_terminator_offset(description_data, encoding).ok_or_else(|| anyhow!("Picture frame description not properly terminated"))?;
        let description = decode_text_with_encoding_simple(&description_data[..description_len], encoding)?;
        let picture_data = description_data[description_len + get_terminator_length(encoding)..].to_vec();

        Ok(AttachedPictureFrame { encoding, mime_type, picture_type, description, picture_data })
    }

    /// Get picture type description
    pub fn picture_type_description(&self) -> &'static str
    {
        match self.picture_type
        {
            | 0x00 => "Other",
            | 0x01 => "32x32 pixels 'file icon' (PNG only)",
            | 0x02 => "Other file icon",
            | 0x03 => "Cover (front)",
            | 0x04 => "Cover (back)",
            | 0x05 => "Leaflet page",
            | 0x06 => "Media (e.g. label side of CD)",
            | 0x07 => "Lead artist/lead performer/soloist",
            | 0x08 => "Artist/performer",
            | 0x09 => "Conductor",
            | 0x0A => "Band/Orchestra",
            | 0x0B => "Composer",
            | 0x0C => "Lyricist/text writer",
            | 0x0D => "Recording Location",
            | 0x0E => "During recording",
            | 0x0F => "During performance",
            | 0x10 => "Movie/video screen capture",
            | 0x11 => "A bright coloured fish",
            | 0x12 => "Illustration",
            | 0x13 => "Band/artist logotype",
            | 0x14 => "Publisher/Studio logotype",
            | _ => "Unknown"
        }
    }
}

impl fmt::Display for AttachedPictureFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Encoding: {}", self.encoding)?;
        writeln!(f, "MIME type: {}", Printable(&self.mime_type))?;
        writeln!(f, "Picture type: {} ({})", self.picture_type, self.picture_type_description())?;
        if self.description.is_empty() == false
        {
            writeln!(f, "Description: \"{}\"", Printable(&self.description))?;
        }
        writeln!(f, "Data size: {} bytes", self.picture_data.len())?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds an APIC payload from its parts
    fn apic_payload(encoding: u8, description: &[u8], picture: &[u8]) -> Vec<u8>
    {
        let mut data = vec![encoding];
        data.extend(b"image/png\0");
        data.push(3);
        data.extend(description);
        data.extend(picture);
        data
    }

    #[test]
    fn test_parse_utf16_description_followed_by_binary_picture()
    {
        let data = apic_payload(1, &[0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00], &[0x00, 0x89, 0x50]);
        let frame = AttachedPictureFrame::parse(&data).unwrap();
        assert_eq!(frame.mime_type, "image/png");
        assert_eq!(frame.picture_type, 3);
        assert_eq!(frame.description, "A");
        assert_eq!(frame.picture_data, [0x00, 0x89, 0x50]);
    }

    #[test]
    fn test_parse_iso_description()
    {
        let frame = AttachedPictureFrame::parse(&apic_payload(0, b"cover\0", &[0xFF, 0xD8])).unwrap();
        assert_eq!(frame.description, "cover");
        assert_eq!(frame.picture_data, [0xFF, 0xD8]);
    }

    #[test]
    fn test_parse_unterminated_parts_error()
    {
        assert!(AttachedPictureFrame::parse(&apic_payload(1, &[0xFF, 0xFE, 0x41, 0x00], &[])).is_err());
        assert!(AttachedPictureFrame::parse(&[0, b'i', b'm']).is_err());
        assert!(AttachedPictureFrame::parse(&[0, b'i', 0]).is_err());
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| AttachedPictureFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(&[0]), "Picture frame data too short");
        assert_eq!(error(&apic_payload(4, b"\0", &[])), "Unknown text encoding: 4");
        assert_eq!(error(&apic_payload(2, &[0xD8, 0x00, 0x00, 0x00], &[])), "Invalid UTF-16 sequence");
    }

    #[test]
    fn test_picture_type_descriptions()
    {
        let frame = AttachedPictureFrame::parse(&apic_payload(0, b"\0", &[])).unwrap();
        let description = |picture_type: u8| AttachedPictureFrame { picture_type, ..frame.clone() }.picture_type_description();
        let descriptions: Vec<&str> = (0..=u8::MAX).map(description).collect();
        assert_eq!(descriptions[0x00], "Other");
        assert_eq!(descriptions[0x03], "Cover (front)");
        assert_eq!(descriptions[0x11], "A bright coloured fish");
        assert_eq!(descriptions[0x14], "Publisher/Studio logotype");
        // Types 0x00 to 0x14 are defined and distinct; every later type is unknown
        let defined: std::collections::HashSet<&str> = descriptions[..=0x14].iter().copied().collect();
        assert_eq!(defined.len(), 0x15);
        assert!(defined.contains("Unknown") == false);
        assert!(descriptions[0x15..].iter().all(|&name| name == "Unknown"));
    }

    #[test]
    fn test_display_with_and_without_description()
    {
        let frame = AttachedPictureFrame::parse(&apic_payload(0, b"cover\0", &[0xFF, 0xD8])).unwrap();
        assert_eq!(
            display_with_failures(&frame),
            "Encoding: ISO-8859-1\nMIME type: image/png\nPicture type: 3 (Cover (front))\nDescription: \"cover\"\nData size: 2 bytes\n"
        );

        let frame = AttachedPictureFrame::parse(&apic_payload(3, b"\0", &[])).unwrap();
        assert_eq!(display_with_failures(&frame), "Encoding: UTF-8\nMIME type: image/png\nPicture type: 3 (Cover (front))\nData size: 0 bytes\n");
    }
}
