use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, decode_iso88591_string, decode_text_with_encoding_simple, find_text_terminator},
    printable::Printable,
    require
};

/// User-Defined URL Link Frame (WXXX)
///
/// Structure: Text encoding + Description + URL
#[derive(Debug, Clone)]
pub struct UserUrlFrame
{
    pub encoding:    TextEncoding,
    pub description: String,
    pub url:         String
}

impl UserUrlFrame
{
    /// Parse a WXXX frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty or has no data after the encoding byte, the encoding is unknown, or the
    /// description cannot be decoded
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("User URL frame data is empty")));

        let encoding = TextEncoding::from_byte(data[0])?;
        if data.len() < 2
        {
            return Err(anyhow!("User URL frame data too short"));
        }

        let text_data = &data[1..];

        // Find the null terminator for description
        let (description_bytes, url_bytes) = find_text_terminator(text_data, encoding);
        let description = decode_text_with_encoding_simple(description_bytes, encoding)?;

        // URL is always ISO-8859-1
        let url = decode_iso88591_string(url_bytes);

        Ok(UserUrlFrame { encoding, description, url })
    }
}

impl fmt::Display for UserUrlFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Encoding: {}", self.encoding)?;
        writeln!(f, "Description: \"{}\"", Printable(&self.description))?;
        writeln!(f, "URL: \"{}\"", Printable(&self.url))?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_parse_utf16_description_and_iso_url()
    {
        let frame = UserUrlFrame::parse(b"\x02\x00h\x00i\x00\x00https://example.com/\xE9").unwrap();
        assert_eq!(frame.encoding, TextEncoding::Utf16Be);
        assert_eq!(display_with_failures(&frame), "Encoding: UTF-16BE\nDescription: \"hi\"\nURL: \"https://example.com/\u{e9}\"\n");
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| UserUrlFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(b""), "User URL frame data is empty");
        assert_eq!(error(b"\x04x"), "Unknown text encoding: 4");
        assert_eq!(error(b"\x00"), "User URL frame data too short");
        assert_eq!(error(b"\x02\x00"), "UTF-16 data length must be even");
    }
}
