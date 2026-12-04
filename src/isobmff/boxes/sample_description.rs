use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader};

/// Sample Description Box (stsd) prefix: the sample entries follow as child boxes
#[derive(Debug, Clone)]
pub struct SampleDescriptionBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl SampleDescriptionBox
{
    /// Number of payload bytes before the first sample entry
    pub const PREFIX_LEN: usize = 8;

    /// Parse the stsd (Sample Description) prefix: FullBox header and entry count
    ///
    /// The entries are walked as children, so their sizes are validated like those of any other box, and the count is
    /// compared with the entries found.
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix is truncated, or an unsupported-version error for versions other than 0 and 1
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "stsd", &[0, 1])?.version;
        Ok(SampleDescriptionBox { version, entry_count: reader.u32()? })
    }
}

impl fmt::Display for SampleDescriptionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {}", self.entry_count)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    #[test]
    fn test_prefix_versions_and_truncation()
    {
        let stsd = SampleDescriptionBox::parse(&[1, 0, 0, 0, 0, 0, 0, 2]).unwrap();
        assert_eq!((stsd.version, stsd.entry_count), (1, 2));
        for len in 0..8
        {
            assert!(SampleDescriptionBox::parse(&[0; 8][..len]).is_err(), "prefix length {} must be rejected", len);
        }
        assert!(SampleDescriptionBox::parse(&[2, 0, 0, 0, 0, 0, 0, 0]).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display()
    {
        let stsd = SampleDescriptionBox::parse(&[1, 0, 0, 0, 0, 0, 0, 2]).unwrap();
        assert_eq!(display_with_failures(&stsd), "Version: 1\nEntry Count: 2\n");
    }
}
