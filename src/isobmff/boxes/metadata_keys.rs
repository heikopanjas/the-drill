use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, decode_utf8},
    printable::Printable
};

/// iTunes Metadata Mean/Namespace Box (mean)
#[derive(Debug, Clone)]
pub struct MetadataMeanBox
{
    pub version:   u8,
    pub namespace: String
}

impl MetadataMeanBox
{
    /// Parse mean (iTunes Metadata Mean/Namespace) box
    ///
    /// The namespace is UTF-8 up to the end of the box; invalid UTF-8 is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mean", &[0])?.version;
        let namespace = decode_utf8(reader.bytes(reader.remaining())?, "namespace", problems);
        Ok(MetadataMeanBox { version, namespace })
    }
}

impl fmt::Display for MetadataMeanBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Namespace: {}", Printable(&self.namespace))?;
        Ok(())
    }
}

/// iTunes Metadata Name Box (name)
#[derive(Debug, Clone)]
pub struct MetadataNameBox
{
    pub version: u8,
    pub name:    String
}

impl MetadataNameBox
{
    /// Parse name (iTunes Metadata Name) box
    ///
    /// The name is UTF-8 up to the end of the box; invalid UTF-8 is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "name", &[0])?.version;
        let name = decode_utf8(reader.bytes(reader.remaining())?, "name", problems);
        Ok(MetadataNameBox { version, name })
    }
}

impl fmt::Display for MetadataNameBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Name: {}", Printable(&self.name))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::diagnostic::Unsupported;

    #[test]
    fn test_parse_strings_and_problems()
    {
        let mut problems = Vec::new();
        assert_eq!(MetadataMeanBox::parse(b"\0\0\0\0com.apple.iTunes", &mut problems).unwrap().namespace, "com.apple.iTunes");
        assert_eq!(MetadataNameBox::parse(b"\0\0\0\0", &mut problems).unwrap().name, "");
        assert!(problems.is_empty());

        MetadataNameBox::parse(b"\0\0\0\0\xFF", &mut problems).unwrap();
        assert_eq!(problems, ["name is not valid UTF-8"]);
    }

    #[test]
    fn test_parse_short_and_unsupported()
    {
        for len in 0..4
        {
            assert!(MetadataMeanBox::parse(&[0; 4][..len], &mut Vec::new()).is_err());
            assert!(MetadataNameBox::parse(&[0; 4][..len], &mut Vec::new()).is_err());
        }
        assert!(MetadataMeanBox::parse(&[1, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }
}
