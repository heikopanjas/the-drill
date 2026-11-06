use std::fmt;

use crate::{Result, id3v2::text_encoding::decode_iso88591_string, printable::Printable};

/// URL Link Frame (W*** frames except WXXX)
///
/// Structure: URL (text string)
/// Examples: WCOM, WCOP, WOAF, WOAR, WOAS, WORS, WPAY, WPUB
#[derive(Debug, Clone)]
pub struct UrlFrame
{
    pub url: String
}

impl UrlFrame
{
    /// Parse a URL frame from raw data
    ///
    /// # Errors
    ///
    /// Never fails; every byte is a valid ISO-8859-1 character
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        // URL frames are always encoded in ISO-8859-1
        let url = decode_iso88591_string(data);
        Ok(UrlFrame { url })
    }
}

impl fmt::Display for UrlFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "URL: \"{}\"", Printable(&self.url))?;
        Ok(())
    }
}
