use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader};

/// Video Media Header Box (vmhd)
#[derive(Debug, Clone)]
pub struct VideoMediaHeaderBox
{
    pub version:       u8,
    pub graphics_mode: u16,
    pub opcolor:       [u16; 3]
}

impl VideoMediaHeaderBox
{
    /// Parse vmhd (Video Media Header) box
    ///
    /// The specification requires flags 1; other flags are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the 12-byte payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "vmhd", &[0])?;
        let graphics_mode = u16::from_be_bytes(reader.array()?);
        let opcolor = [u16::from_be_bytes(reader.array()?), u16::from_be_bytes(reader.array()?), u16::from_be_bytes(reader.array()?)];

        if flags != 1
        {
            problems.push(format!("vmhd flags are 0x{:06X}, the specification requires 0x000001", flags));
        }

        Ok(VideoMediaHeaderBox { version, graphics_mode, opcolor })
    }
}

impl fmt::Display for VideoMediaHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Graphics Mode: {}", self.graphics_mode)?;
        writeln!(f, "OpColor: R={}, G={}, B={}", self.opcolor[0], self.opcolor[1], self.opcolor[2])?;
        Ok(())
    }
}

/// Sound Media Header Box (smhd)
#[derive(Debug, Clone)]
pub struct SoundMediaHeaderBox
{
    pub version: u8,
    pub balance: f64
}

impl SoundMediaHeaderBox
{
    /// Parse smhd (Sound Media Header) box
    ///
    /// # Errors
    ///
    /// Returns an error if the 8-byte payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "smhd", &[0])?.version;
        let balance = f64::from(reader.i16()?) / 256.0;
        reader.skip(2)?; // reserved

        Ok(SoundMediaHeaderBox { version, balance })
    }
}

impl fmt::Display for SoundMediaHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Balance: {:.2} (0=center, -1=full left, 1=full right)", self.balance)?;
        Ok(())
    }
}

/// Null Media Header Box (nmhd)
#[derive(Debug, Clone)]
pub struct NullMediaHeaderBox
{
    pub version: u8
}

impl NullMediaHeaderBox
{
    /// Parse nmhd (Null Media Header) box
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let version = FullBoxHeader::read(&mut ByteReader::new(data), "nmhd", &[0])?.version;
        Ok(NullMediaHeaderBox { version })
    }
}

impl fmt::Display for NullMediaHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    #[test]
    fn test_vmhd_layout_and_flags()
    {
        let payload = [0, 0, 0, 1, 0, 0x40, 0, 1, 0, 2, 0, 3];
        let mut problems = Vec::new();
        let vmhd = VideoMediaHeaderBox::parse(&payload, &mut problems).unwrap();
        assert_eq!((vmhd.graphics_mode, vmhd.opcolor), (0x40, [1, 2, 3]));
        assert!(problems.is_empty());

        VideoMediaHeaderBox::parse(&[0; 12], &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
        for len in 0..12
        {
            assert!(VideoMediaHeaderBox::parse(&payload[..len], &mut Vec::new()).is_err());
        }
    }

    #[test]
    fn test_smhd_and_nmhd_layouts()
    {
        let smhd = SoundMediaHeaderBox::parse(&[0, 0, 0, 0, 0xFF, 0x00, 0, 0], &mut Vec::new()).unwrap();
        assert_eq!(smhd.balance, -1.0);
        for len in 0..8
        {
            assert!(SoundMediaHeaderBox::parse(&[0; 8][..len], &mut Vec::new()).is_err());
        }
        assert_eq!(NullMediaHeaderBox::parse(&[0, 0, 0, 0], &mut Vec::new()).unwrap().version, 0);
        assert!(NullMediaHeaderBox::parse(&[0, 0, 0], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_unknown_versions_are_unsupported()
    {
        assert!(VideoMediaHeaderBox::parse(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
        assert!(SoundMediaHeaderBox::parse(&[1, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
        assert!(NullMediaHeaderBox::parse(&[1, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display()
    {
        let vmhd = VideoMediaHeaderBox::parse(&[0, 0, 0, 1, 0, 0x40, 0, 1, 0, 2, 0, 3], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&vmhd), "Version: 0\nGraphics Mode: 64\nOpColor: R=1, G=2, B=3\n");
        let smhd = SoundMediaHeaderBox::parse(&[0, 0, 0, 0, 0x00, 0x80, 0, 0], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&smhd), "Version: 0\nBalance: 0.50 (0=center, -1=full left, 1=full right)\n");
        assert_eq!(display_with_failures(&NullMediaHeaderBox { version: 0 }), "Version: 0\n");
    }
}
