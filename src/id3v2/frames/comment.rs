use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, split_terminated_text},
    printable::Printable,
    require
};

/// Comment Frame (COMM, USLT)
///
/// Structure: Text encoding + Language + Short description + Full text
#[derive(Debug, Clone)]
pub struct CommentFrame
{
    pub encoding:    TextEncoding,
    pub language:    String,
    pub description: String,
    pub text:        String
}

impl CommentFrame
{
    /// Parse a COMM or USLT frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is too short for the encoding and language, the encoding is unknown, or the text cannot
    /// be decoded
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.len() >= 5, Err(anyhow!("Comment frame data too short")));

        let encoding = TextEncoding::from_byte(data[0])?;

        // Language is always 3 bytes (ISO-639-2)
        let language_bytes = &data[1..4];
        let language = String::from_utf8_lossy(language_bytes).to_string();

        let text_data = &data[4..];
        let (description, text) = split_terminated_text(text_data, encoding)?;

        Ok(CommentFrame { encoding, language, description, text })
    }
}

impl fmt::Display for CommentFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Encoding: {}", self.encoding)?;
        writeln!(f, "Language: \"{}\"", self.language)?;
        if self.description.is_empty() == false
        {
            writeln!(f, "Description: \"{}\"", Printable(&self.description))?;
        }
        writeln!(f, "Text: \"{}\"", Printable(&self.text))?;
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
    fn test_display_with_and_without_description()
    {
        let frame = CommentFrame::parse(b"\x00engdesc\0comment").unwrap();
        assert_eq!(display_with_failures(&frame), "Encoding: ISO-8859-1\nLanguage: \"eng\"\nDescription: \"desc\"\nText: \"comment\"\n");

        let frame = CommentFrame::parse(b"\x03deu\0Text").unwrap();
        assert_eq!(display_with_failures(&frame), "Encoding: UTF-8\nLanguage: \"deu\"\nText: \"Text\"\n");
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| CommentFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(b"\x00eng"), "Comment frame data too short");
        assert_eq!(error(b"\x04engx"), "Unknown text encoding: 4");
        assert_eq!(error(b"\x02engx"), "UTF-16 data length must be even");
    }
}
