use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, read_null_terminated},
        fourcc::FourCc,
        table::check_no_trailing_bytes
    },
    printable::Printable
};

/// Reads an item ID that is 16 bits wide in `narrow` layouts and 32 bits wide otherwise
///
/// # Errors
///
/// Returns an error if the ID is truncated
pub fn read_item_id(reader: &mut ByteReader, narrow: bool) -> Result<u32>
{
    if narrow == true
    {
        Ok(u32::from(u16::from_be_bytes(reader.array()?)))
    }
    else
    {
        reader.u32()
    }
}

/// Primary Item Box (pitm)
#[derive(Debug, Clone)]
pub struct PrimaryItemBox
{
    pub version: u8,
    pub item_id: u32
}

impl PrimaryItemBox
{
    /// Parse pitm (Primary Item) box; the item ID is 16 bits wide in version 0 and 32 bits in version 1
    ///
    /// Bytes after the ID are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the ID is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "pitm", &[0, 1])?.version;
        let pitm = PrimaryItemBox { version, item_id: read_item_id(&mut reader, version == 0)? };
        check_no_trailing_bytes(&reader, problems);
        Ok(pitm)
    }
}

impl fmt::Display for PrimaryItemBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Primary Item ID: {}", self.item_id)
    }
}

/// Item Information Box (iinf) prefix: the item information entries follow as `infe` children
#[derive(Debug, Clone)]
pub struct ItemInfoBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl ItemInfoBox
{
    /// Parse the iinf prefix; the entry count is 16 bits wide in version 0 and 32 bits otherwise
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix is truncated
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "iinf", &[0, 1])?.version;
        Ok(ItemInfoBox { version, entry_count: read_item_id(&mut reader, version == 0)? })
    }

    /// Returns the number of payload bytes before the first entry
    pub fn prefix_len(&self) -> usize
    {
        if self.version == 0
        {
            6
        }
        else
        {
            8
        }
    }
}

impl fmt::Display for ItemInfoBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {}", self.entry_count)
    }
}

/// Item Information Entry (infe)
#[derive(Debug, Clone)]
pub struct ItemInfoEntryBox
{
    pub version:          u8,
    /// Flag 0x000001: the item is not intended to be displayed
    pub hidden:           bool,
    pub item_id:          u32,
    pub protection_index: u16,
    /// Item type (versions 2 and 3)
    pub item_type:        Option<FourCc>,
    pub item_name:        String,
    /// MIME type of `mime` items and of version 0 and 1 entries
    pub content_type:     Option<String>,
    pub content_encoding: Option<String>,
    /// URI type of `uri ` items
    pub item_uri_type:    Option<String>
}

impl ItemInfoEntryBox
{
    /// Parse infe (Item Information Entry) box
    ///
    /// Versions 0 and 1 describe an item by name and MIME type; versions 2 and 3 by an item type, with a 16-bit (version
    /// 2) or 32-bit (version 3) item ID. Unterminated strings and bytes after the fields are recorded in `problems`;
    /// version 1 extensions are not decoded.
    ///
    /// # Errors
    ///
    /// Returns an error if the fixed fields are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "infe", &[0, 1, 2, 3])?;
        let item_id = read_item_id(&mut reader, version < 3)?;
        let protection_index = u16::from_be_bytes(reader.array()?);
        let item_type = if version >= 2
        {
            Some(FourCc(reader.array()?))
        }
        else
        {
            None
        };
        let (item_name, rest) = read_null_terminated(reader.rest(), "item name", problems);

        let mut entry = ItemInfoEntryBox {
            version,
            hidden: flags & 1 != 0,
            item_id,
            protection_index,
            item_type,
            item_name,
            content_type: None,
            content_encoding: None,
            item_uri_type: None
        };
        let rest = match item_type.as_ref().map(FourCc::as_bytes)
        {
            | None | Some(b"mime") =>
            {
                let (content_type, rest) = read_null_terminated(rest, "content type", problems);
                entry.content_type = Some(content_type);
                // The content encoding is optional and may be absent entirely
                if rest.is_empty() == false && version != 1
                {
                    let (encoding, rest) = read_null_terminated(rest, "content encoding", problems);
                    entry.content_encoding = Some(encoding);
                    rest
                }
                else
                {
                    rest
                }
            }
            | Some(b"uri ") =>
            {
                let (uri_type, rest) = read_null_terminated(rest, "item URI type", problems);
                entry.item_uri_type = Some(uri_type);
                rest
            }
            | Some(_) => rest
        };
        // Version 1 may end with a content encoding and an extension, which are not decoded
        if rest.is_empty() == false && version != 1
        {
            problems.push(format!("{} bytes follow the item information", rest.len()));
        }
        Ok(entry)
    }
}

impl fmt::Display for ItemInfoEntryBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(
            f,
            "Item ID: {}{}",
            self.item_id,
            if self.hidden == true
            {
                " (hidden)"
            }
            else
            {
                ""
            }
        )?;
        if let Some(item_type) = &self.item_type
        {
            writeln!(f, "Item Type: '{}'", item_type)?;
        }
        writeln!(f, "Item Name: \"{}\"", Printable(&self.item_name))?;
        if self.protection_index != 0
        {
            writeln!(f, "Protection Index: {}", self.protection_index)?;
        }
        if let Some(content_type) = &self.content_type
        {
            writeln!(f, "Content Type: \"{}\"", Printable(content_type))?;
        }
        if let Some(encoding) = self.content_encoding.as_ref().filter(|encoding| encoding.is_empty() == false)
        {
            writeln!(f, "Content Encoding: \"{}\"", Printable(encoding))?;
        }
        if let Some(uri_type) = &self.item_uri_type
        {
            writeln!(f, "Item URI Type: \"{}\"", Printable(uri_type))?;
        }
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
    fn test_pitm_and_iinf_versions()
    {
        let mut problems = Vec::new();
        assert_eq!(PrimaryItemBox::parse(&[0, 0, 0, 0, 0, 7], &mut problems).unwrap().item_id, 7);
        assert_eq!(PrimaryItemBox::parse(&[1, 0, 0, 0, 0, 1, 0, 0], &mut problems).unwrap().item_id, 65536);
        assert!(problems.is_empty());
        assert!(PrimaryItemBox::parse(&[1, 0, 0, 0, 0, 1], &mut Vec::new()).is_err());

        let v0 = ItemInfoBox::parse(&[0, 0, 0, 0, 0, 3]).unwrap();
        assert_eq!((v0.entry_count, v0.prefix_len()), (3, 6));
        assert_eq!(ItemInfoBox::parse(&[1, 0, 0, 0, 0, 0, 0, 9]).unwrap().prefix_len(), 8);
    }

    #[test]
    fn test_infe_versions()
    {
        let mut problems = Vec::new();
        let coded = ItemInfoEntryBox::parse(&[&[2, 0, 0, 1, 0, 5, 0, 0][..], b"hvc1", b"Image\0"].concat(), &mut problems).unwrap();
        assert_eq!((coded.item_id, coded.hidden, coded.item_type, coded.item_name.as_str()), (5, true, Some(FourCc(*b"hvc1")), "Image"));

        let mime = ItemInfoEntryBox::parse(&[&[3, 0, 0, 0, 0, 1, 0, 0, 0, 0][..], b"mime", b"\0application/rdf+xml\0"].concat(), &mut problems).unwrap();
        assert_eq!((mime.item_id, mime.content_type.as_deref(), mime.content_encoding.as_deref()), (65536, Some("application/rdf+xml"), None));

        let uri = ItemInfoEntryBox::parse(&[&[2, 0, 0, 0, 0, 2, 0, 0][..], b"uri ", b"\0urn:mpeg:x\0"].concat(), &mut problems).unwrap();
        assert_eq!(uri.item_uri_type.as_deref(), Some("urn:mpeg:x"));

        let v0 = ItemInfoEntryBox::parse(&[&[0, 0, 0, 0, 0, 3, 0, 0][..], b"a\0text/plain\0gzip\0"].concat(), &mut problems).unwrap();
        assert_eq!((v0.content_type.as_deref(), v0.content_encoding.as_deref()), (Some("text/plain"), Some("gzip")));
        assert!(problems.is_empty(), "{:?}", problems);

        ItemInfoEntryBox::parse(&[&[2, 0, 0, 0, 0, 1, 0, 0][..], b"Exif", b"\0junk"].concat(), &mut problems).unwrap();
        assert_eq!(problems, ["4 bytes follow the item information"]);
        assert!(ItemInfoEntryBox::parse(&[2, 0, 0, 0, 0, 1, 0, 0, b'h', b'v'], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_fixed_fields_are_errors()
    {
        let pitm = [1, 0, 0, 0, 0, 0, 0, 7];
        let iinf = [1, 0, 0, 0, 0, 0, 0, 2];
        let infe = [&[2, 0, 0, 0, 0, 1, 0, 0][..], b"hvc1"].concat();
        for len in 0..pitm.len()
        {
            assert!(PrimaryItemBox::parse(&pitm[..len], &mut Vec::new()).is_err(), "{} bytes", len);
            assert!(ItemInfoBox::parse(&iinf[..len]).is_err(), "{} bytes", len);
        }
        for len in 0..infe.len()
        {
            assert!(ItemInfoEntryBox::parse(&infe[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_pitm_and_iinf_display()
    {
        assert_eq!(display_with_failures(&PrimaryItemBox::parse(&[0, 0, 0, 0, 0, 7], &mut Vec::new()).unwrap()), "Version: 0\nPrimary Item ID: 7\n");
        assert_eq!(display_with_failures(&ItemInfoBox::parse(&[0, 0, 0, 0, 0, 3]).unwrap()), "Version: 0\nEntry Count: 3\n");
    }

    #[test]
    fn test_infe_version_1_ignores_trailing_extension()
    {
        let mut problems = Vec::new();
        let v1 = ItemInfoEntryBox::parse(&[&[1, 0, 0, 0, 0, 4, 0, 0][..], b"n\0image/jpeg\0\0ext"].concat(), &mut problems).unwrap();
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!(v1.content_encoding, None);
        assert_eq!(display_with_failures(&v1), "Version: 1\nItem ID: 4\nItem Name: \"n\"\nContent Type: \"image/jpeg\"\n");
    }

    #[test]
    fn test_infe_display_of_mime_fields()
    {
        let v0 = ItemInfoEntryBox::parse(&[&[0, 0, 0, 1, 0, 3, 0, 2][..], b"a\0text/plain\0gzip\0"].concat(), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&v0),
            "Version: 0\nItem ID: 3 (hidden)\nItem Name: \"a\"\nProtection Index: 2\nContent Type: \"text/plain\"\nContent Encoding: \"gzip\"\n"
        );
        let no_encoding = ItemInfoEntryBox::parse(&[&[0, 0, 0, 0, 0, 3, 0, 0][..], b"a\0text/plain\0\0"].concat(), &mut Vec::new()).unwrap();
        assert_eq!(no_encoding.content_encoding.as_deref(), Some(""));
        assert_eq!(display_with_failures(&no_encoding), "Version: 0\nItem ID: 3\nItem Name: \"a\"\nContent Type: \"text/plain\"\n");
    }

    #[test]
    fn test_infe_display_of_item_type_and_uri()
    {
        let uri = ItemInfoEntryBox::parse(&[&[2, 0, 0, 0, 0, 2, 0, 0][..], b"uri ", b"\0urn:mpeg:x\0"].concat(), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&uri), "Version: 2\nItem ID: 2\nItem Type: 'uri '\nItem Name: \"\"\nItem URI Type: \"urn:mpeg:x\"\n");
    }
}
