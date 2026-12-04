use std::fmt;

use anyhow::anyhow;

use crate::{Result, id3v2::text_encoding::decode_iso88591_string, printable::Printable, require};

/// Unique File Identifier Frame (UFID)
///
/// Structure: Owner identifier + Identifier
#[derive(Debug, Clone)]
pub struct UniqueFileIdFrame
{
    pub owner_identifier: String,
    pub identifier:       Vec<u8>
}

impl UniqueFileIdFrame
{
    /// Parse a UFID frame from raw data
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is empty or the owner identifier is unterminated
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.is_empty() == false, Err(anyhow!("UFID frame data is empty")));

        // Find null terminator for owner identifier
        let mut pos = 0;
        while pos < data.len() && data[pos] != 0
        {
            pos += 1;
        }
        if pos >= data.len()
        {
            return Err(anyhow!("UFID owner identifier not null-terminated"));
        }

        let owner_identifier = decode_iso88591_string(&data[0..pos]);
        pos += 1; // Skip null terminator

        // Identifier is the rest of the data (up to 64 bytes)
        let identifier = data[pos..].to_vec();
        if identifier.len() > 64
        {
            return Err(anyhow!("UFID identifier too long (max 64 bytes)"));
        }

        Ok(UniqueFileIdFrame { owner_identifier, identifier })
    }
}

impl fmt::Display for UniqueFileIdFrame
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Owner: \"{}\"", Printable(&self.owner_identifier))?;
        writeln!(f, "Identifier: {} bytes", self.identifier.len())?;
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
    fn test_parse_owner_and_identifier()
    {
        let frame = UniqueFileIdFrame::parse(b"http://www.id3.org/dummy/ufid.html\0\x01\x02\x03").unwrap();
        assert_eq!(frame.identifier, [1, 2, 3]);
        assert_eq!(display_with_failures(&frame), "Owner: \"http://www.id3.org/dummy/ufid.html\"\nIdentifier: 3 bytes\n");
        assert_eq!(UniqueFileIdFrame::parse(&[&b"o\0"[..], &[7; 64]].concat()).unwrap().identifier.len(), 64);
    }

    #[test]
    fn test_parse_invalid_data_errors()
    {
        let error = |data: &[u8]| UniqueFileIdFrame::parse(data).unwrap_err().to_string();
        assert_eq!(error(b""), "UFID frame data is empty");
        assert_eq!(error(b"owner"), "UFID owner identifier not null-terminated");
        assert_eq!(error(&[&b"o\0"[..], &[7; 65]].concat()), "UFID identifier too long (max 64 bytes)");
    }
}
