use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, check_padding, read_null_terminated},
    printable::Printable
};

/// Data Reference Box (dref) prefix: FullBox header and the number of data entries that follow
#[derive(Debug, Clone)]
pub struct DataReferenceBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl DataReferenceBox
{
    /// Parse the dref prefix from the start of its payload
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 8 bytes are available, or an unsupported-version error
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "dref", &[0])?.version;
        Ok(DataReferenceBox { version, entry_count: reader.u32()? })
    }
}

impl fmt::Display for DataReferenceBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {}", self.entry_count)?;
        Ok(())
    }
}

/// Data entry flag: the media data is in the same file as the box, and no location follows
const SELF_CONTAINED: u32 = 0x000001;

/// URL Entry Box (url )
#[derive(Debug, Clone)]
pub struct UrlEntryBox
{
    pub version:  u8,
    pub flags:    u32,
    /// Location of the media data; absent for self-contained entries
    pub location: Option<String>
}

impl UrlEntryBox
{
    /// Parse url  (URL entry) box
    ///
    /// Without the self-contained flag a null-terminated location is required; problems with it, or non-zero bytes
    /// after it, are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "url ", &[0])?;
        let rest = reader.rest();

        let location = if flags & SELF_CONTAINED != 0
        {
            check_padding(rest, "a self-contained entry", problems);
            None
        }
        else
        {
            let (location, rest) = read_null_terminated(rest, "location", problems);
            check_padding(rest, "the location", problems);
            Some(location)
        };

        Ok(UrlEntryBox { version, flags, location })
    }
}

impl fmt::Display for UrlEntryBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Flags: 0x{:06X}", self.flags)?;
        match &self.location
        {
            | Some(location) => writeln!(f, "Location: {}", Printable(location))?,
            | None => writeln!(f, "Location: (data in same file)")?
        }
        Ok(())
    }
}

/// URN Entry Box (urn )
#[derive(Debug, Clone)]
pub struct UrnEntryBox
{
    pub version:  u8,
    pub flags:    u32,
    pub name:     String,
    /// Optional location of the media data
    pub location: Option<String>
}

impl UrnEntryBox
{
    /// Parse urn  (URN entry) box
    ///
    /// The null-terminated name is required and the null-terminated location optional; problems with either, or
    /// non-zero bytes after them, are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "urn ", &[0])?;

        let (name, rest) = read_null_terminated(reader.rest(), "name", problems);
        let location = if rest.is_empty() == true
        {
            None
        }
        else
        {
            let (location, rest) = read_null_terminated(rest, "location", problems);
            check_padding(rest, "the location", problems);
            Some(location)
        };

        Ok(UrnEntryBox { version, flags, name, location })
    }
}

impl fmt::Display for UrnEntryBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Flags: 0x{:06X}", self.flags)?;
        writeln!(f, "Name: {}", Printable(&self.name))?;
        if let Some(location) = &self.location
        {
            writeln!(f, "Location: {}", Printable(location))?;
        }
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
    fn test_url_self_contained_and_located()
    {
        let mut problems = Vec::new();
        assert_eq!(UrlEntryBox::parse(&[0, 0, 0, 1], &mut problems).unwrap().location, None);
        assert_eq!(UrlEntryBox::parse(b"\0\0\0\0http://x\0", &mut problems).unwrap().location.as_deref(), Some("http://x"));
        assert!(problems.is_empty());

        UrlEntryBox::parse(b"\0\0\0\0http://x", &mut problems).unwrap();
        UrlEntryBox::parse(b"\0\0\0\x01junk", &mut problems).unwrap();
        assert_eq!(problems, ["location is not null-terminated", "4 unexpected bytes after a self-contained entry"]);
    }

    #[test]
    fn test_urn_name_and_optional_location()
    {
        let mut problems = Vec::new();
        let urn = UrnEntryBox::parse(b"\0\0\0\0urn:x\0", &mut problems).unwrap();
        assert_eq!((urn.name.as_str(), urn.location), ("urn:x", None));
        let urn = UrnEntryBox::parse(b"\0\0\0\0urn:x\0http://y\0", &mut problems).unwrap();
        assert_eq!(urn.location.as_deref(), Some("http://y"));
        assert!(problems.is_empty());

        UrnEntryBox::parse(b"\0\0\0\0", &mut problems).unwrap();
        assert_eq!(problems, ["name is not null-terminated"]);
    }

    #[test]
    fn test_entries_reject_short_and_unknown_versions()
    {
        for len in 0..4
        {
            assert!(UrlEntryBox::parse(&[0, 0, 0, 1][..len], &mut Vec::new()).is_err());
            assert!(UrnEntryBox::parse(&[0; 4][..len], &mut Vec::new()).is_err());
            assert!(DataReferenceBox::parse(&[0; 8][..len]).is_err());
        }
        assert!(UrlEntryBox::parse(&[1, 0, 0, 1], &mut Vec::new()).unwrap_err().is::<Unsupported>());
        assert!(DataReferenceBox::parse(&[1, 0, 0, 0, 0, 0, 0, 0]).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display()
    {
        assert_eq!(display_with_failures(&DataReferenceBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1]).unwrap()), "Version: 0\nEntry Count: 1\n");
        let mut problems = Vec::new();
        let local = UrlEntryBox::parse(&[0, 0, 0, 1], &mut problems).unwrap();
        assert_eq!(display_with_failures(&local), "Version: 0\nFlags: 0x000001\nLocation: (data in same file)\n");
        let remote = UrlEntryBox::parse(b"\0\0\0\0http://x\0", &mut problems).unwrap();
        assert_eq!(display_with_failures(&remote), "Version: 0\nFlags: 0x000000\nLocation: http://x\n");
        let name_only = UrnEntryBox::parse(b"\0\0\0\0urn:x\0", &mut problems).unwrap();
        assert_eq!(display_with_failures(&name_only), "Version: 0\nFlags: 0x000000\nName: urn:x\n");
        let located = UrnEntryBox::parse(b"\0\0\0\0urn:x\0http://y\0", &mut problems).unwrap();
        assert_eq!(display_with_failures(&located), "Version: 0\nFlags: 0x000000\nName: urn:x\nLocation: http://y\n");
        assert!(problems.is_empty(), "{:?}", problems);
    }
}
