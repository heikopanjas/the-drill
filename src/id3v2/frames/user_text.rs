use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, split_terminated_text},
    printable::Printable,
    require
};

/// User-Defined Text Information Frame (TXXX)
///
/// Structure: Text encoding + Description + Value
#[derive(Debug, Clone)]
pub struct UserTextFrame
{
    pub encoding:    TextEncoding,
    pub description: String,
    pub value:       String
}

impl UserTextFrame
{
    /// Parse a TXXX frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty or has no text after the encoding byte, the encoding is unknown, or the text
    /// cannot be decoded
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("User text frame data is empty")));

        let encoding = TextEncoding::from_byte(data[0])?;
        if data.len() < 2
        {
            return Err(anyhow!("User text frame data too short"));
        }

        let text_data = &data[1..];
        let (description, value) = split_terminated_text(text_data, encoding)?;

        Ok(UserTextFrame { encoding, description, value })
    }
}

impl fmt::Display for UserTextFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Encoding: {}", self.encoding)?;
        writeln!(f, "Description: \"{}\"", Printable(&self.description))?;
        writeln!(f, "Value: \"{}\"", Printable(&self.value))?;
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
    fn test_parse_utf16_txxx_keeps_description_and_value()
    {
        let data = [0x01, 0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00, 0xFF, 0xFE, 0x42, 0x00];
        let frame = UserTextFrame::parse(&data).unwrap();
        assert_eq!(frame.description, "A");
        assert_eq!(frame.value, "B");
    }

    #[test]
    fn test_display_shows_description_and_value()
    {
        let frame = UserTextFrame::parse(b"\x03key\0value").unwrap();
        assert_eq!(display_with_failures(&frame), "Encoding: UTF-8\nDescription: \"key\"\nValue: \"value\"\n");
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| UserTextFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(b""), "User text frame data is empty");
        assert_eq!(error(b"\x04x"), "Unknown text encoding: 4");
        assert_eq!(error(b"\x00"), "User text frame data too short");
        assert_eq!(error(b"\x02\x00"), "UTF-16 data length must be even");
    }
}
