use std::fmt;

/// User-Defined URL Link Frame (WXXX)
///
/// Structure: Text encoding + Description + URL
use anyhow::anyhow;

use crate::{
    Result,
    id3v2::text_encoding::{TextEncoding, decode_iso88591_string, decode_text_with_encoding_simple, find_text_terminator},
    printable::Printable
};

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
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        if data.is_empty()
        {
            return Err(anyhow!("User URL frame data is empty"));
        }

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
