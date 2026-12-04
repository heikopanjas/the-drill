use std::fmt;

use crate::{id3v2::text_encoding::decode_iso88591_string, printable::Printable};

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
    /// Never fails; every byte is a valid ISO-8859-1 character.
    pub fn parse(data: &[u8]) -> Self
    {
        // URL frames are always encoded in ISO-8859-1
        UrlFrame { url: decode_iso88591_string(data) }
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

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_parse_decodes_iso_8859_1_and_display_escapes()
    {
        let frame = UrlFrame::parse(b"https://example.com/\xE9\n");
        assert_eq!(frame.url, "https://example.com/\u{e9}\n");
        assert_eq!(display_with_failures(&frame), "URL: \"https://example.com/\u{e9}\\n\"\n");
    }
}
