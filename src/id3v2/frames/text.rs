use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, decode_text_with_encoding},
    printable::Printable,
    require
};

/// Text Information Frame (T*** frames except TXXX)
///
/// Structure: Text encoding + Information
/// Examples: TIT2, TALB, TPE1, TPE2, TCON, TYER, etc.
#[derive(Debug, Clone)]
pub struct TextFrame
{
    pub encoding: TextEncoding,
    pub text:     String,
    /// Multiple strings (null-separated in original data)
    pub strings:  Vec<String>
}

impl TextFrame
{
    /// Parse a text frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty or has no text after the encoding byte, the encoding is unknown, or the text
    /// cannot be decoded
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("Text frame data is empty")));

        let encoding = TextEncoding::from_byte(data[0])?;
        if data.len() < 2
        {
            return Err(anyhow!("Text frame data too short"));
        }

        let text_data = &data[1..];
        let (text, strings) = decode_text_with_encoding(text_data, encoding)?;

        Ok(TextFrame { encoding, text, strings })
    }

    /// Get the first (primary) text string
    pub fn primary_text(&self) -> &str
    {
        &self.text
    }
}

impl fmt::Display for TextFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Encoding: {}", self.encoding)?;
        if self.strings.len() > 1
        {
            writeln!(f, "Values ({} strings):", self.strings.len())?;
            for (i, string) in self.strings.iter().enumerate()
            {
                writeln!(f, "  [{}] \"{}\"", i + 1, Printable(string))?;
            }
        }
        else if self.text.is_empty() == false
        {
            writeln!(f, "Value: \"{}\"", Printable(&self.text))?;
        }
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
    fn test_parse_multiple_strings_lists_each_value()
    {
        let frame = TextFrame::parse(b"\x00Rock\0Pop").unwrap();
        assert_eq!(frame.primary_text(), "Rock");
        assert_eq!(display_with_failures(&frame), "Encoding: ISO-8859-1\nValues (2 strings):\n  [1] \"Rock\"\n  [2] \"Pop\"\n");
    }

    #[test]
    fn test_display_single_value_and_empty_text()
    {
        assert_eq!(display_with_failures(&TextFrame::parse(b"\x03Title").unwrap()), "Encoding: UTF-8\nValue: \"Title\"\n");
        assert_eq!(display_with_failures(&TextFrame::parse(b"\x00\0").unwrap()), "Encoding: ISO-8859-1\n");
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| TextFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(b""), "Text frame data is empty");
        assert_eq!(error(b"\x04x"), "Unknown text encoding: 4");
        assert_eq!(error(b"\x00"), "Text frame data too short");
        assert_eq!(error(b"\x02\x00"), "UTF-16 data length must be even");
    }
}
