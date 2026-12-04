use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader};

/// Item Protection Box (ipro) prefix: FullBox header and the number of protection scheme boxes that follow
#[derive(Debug, Clone)]
pub struct ItemProtectionBox
{
    pub version:          u8,
    pub flags:            u32,
    pub protection_count: u16
}

impl ItemProtectionBox
{
    /// Length of the prefix before the first `sinf` child
    pub const PREFIX_LEN: usize = 6;

    /// Parse the ipro prefix from the start of its payload
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 6 bytes are available, or an unsupported-version error
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "ipro", &[0])?;
        Ok(ItemProtectionBox { version, flags, protection_count: u16::from_be_bytes(reader.array()?) })
    }
}

impl fmt::Display for ItemProtectionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Flags: 0x{:06X}", self.flags)?;
        writeln!(f, "Protection Count: {}", self.protection_count)?;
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
    fn test_prefix_and_display()
    {
        let ipro = ItemProtectionBox::parse(&[0, 0, 0, 1, 0, 2]).unwrap();
        assert_eq!(display_with_failures(&ipro), "Version: 0\nFlags: 0x000001\nProtection Count: 2\n");
        for len in 0..ItemProtectionBox::PREFIX_LEN
        {
            assert!(ItemProtectionBox::parse(&[0, 0, 0, 1, 0, 2][..len]).is_err(), "{} bytes", len);
        }
    }
}
