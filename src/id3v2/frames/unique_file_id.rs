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
