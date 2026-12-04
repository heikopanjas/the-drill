use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, decode_utf8},
        fourcc::FourCc,
        table::{check_no_trailing_bytes, write_entries}
    },
    printable::Printable
};

/// Metadata key: a namespace such as `mdta` and the key name
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataKey
{
    pub namespace: FourCc,
    pub name:      String
}

impl fmt::Display for MetadataKey
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "'{}' {}", self.namespace, Printable(&self.name))
    }
}

/// Metadata Item Keys Box (keys): the keys that `ilst` items in an `mdta` metadata box refer to by 1-based index
#[derive(Debug, Clone)]
pub struct KeysBox
{
    pub version: u8,
    pub keys:    Vec<MetadataKey>
}

impl KeysBox
{
    /// Parse keys (Metadata Item Keys) box
    ///
    /// Each key is a 32-bit size including its 8-byte header, a namespace and the UTF-8 key name. Invalid UTF-8 and
    /// bytes after the last key are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a key is truncated or declares a size below 8, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "keys", &[0])?.version;
        let count = reader.u32()?;
        // Every key has at least its 8-byte header, which bounds the count before anything is allocated
        reader.check_records_fit(u64::from(count) * 8, count)?;

        let keys = (1..=count)
            .map(|index| {
                let size = reader.u32()? as usize;
                let namespace = FourCc(reader.array()?);
                let value_len = size.checked_sub(8).ok_or_else(|| anyhow!("key {} declares size {}, below its 8-byte header", index, size))?;
                let name = decode_utf8(reader.bytes(value_len)?, "key name", problems);
                Ok(MetadataKey { namespace, name })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);

        Ok(KeysBox { version, keys })
    }
}

impl fmt::Display for KeysBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} keys", self.keys.len())?;
        write_entries(f, &self.keys, |key| key.to_string())
    }
}

/// Key that an `ilst` item refers to through its 1-based index type code
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataItemKey
{
    pub index: u32,
    pub key:   MetadataKey
}

impl fmt::Display for MetadataItemKey
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Key: {} (index {})", self.key, self.index)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    /// Builds a keys payload from `mdta` key names
    fn keys_payload(names: &[&str]) -> Vec<u8>
    {
        let mut payload = vec![0, 0, 0, 0];
        payload.extend((names.len() as u32).to_be_bytes());
        for name in names
        {
            payload.extend((8 + name.len() as u32).to_be_bytes());
            payload.extend(b"mdta");
            payload.extend(name.as_bytes());
        }
        payload
    }

    #[test]
    fn test_parse_keys()
    {
        let mut problems = Vec::new();
        let keys = KeysBox::parse(&keys_payload(&["com.apple.quicktime.title", "com.apple.quicktime.make"]), &mut problems).unwrap();
        assert_eq!(keys.keys[1], MetadataKey { namespace: FourCc(*b"mdta"), name: "com.apple.quicktime.make".to_string() });
        assert!(problems.is_empty());
    }

    #[test]
    fn test_parse_rejects_invalid_layouts()
    {
        let payload = keys_payload(&["title"]);
        for len in 8..payload.len()
        {
            assert!(KeysBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        let mut short_key = keys_payload(&["title"]);
        short_key[11] = 7;
        assert!(KeysBox::parse(&short_key, &mut Vec::new()).is_err());
        assert!(KeysBox::parse(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &mut Vec::new()).is_err());
        assert!(KeysBox::parse(&[1, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_parse_truncated_count_fails()
    {
        for len in 4..8
        {
            let error = KeysBox::parse(&keys_payload(&[])[..len], &mut Vec::new()).unwrap_err();
            assert_eq!(error.to_string(), format!("Need 4 bytes at offset 4, only {} remain", len - 4));
        }
    }

    #[test]
    fn test_parse_key_after_oversized_key_fails()
    {
        // The count check passes, but the first key takes the bytes the second key needs for its size or namespace
        let mut missing_size = keys_payload(&["12345678"]);
        missing_size[7] = 2;
        let error = KeysBox::parse(&missing_size, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "Need 4 bytes at offset 24, only 0 remain");

        let missing_namespace = keys_payload(&["1234", ""]);
        let error = KeysBox::parse(&missing_namespace[..24], &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "Need 4 bytes at offset 24, only 0 remain");
    }

    #[test]
    fn test_display_lists_keys()
    {
        let keys = KeysBox::parse(&keys_payload(&["title", "make"]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&keys), "Version: 0\nEntry Count: 2 keys\n  [1] 'mdta' title\n  [2] 'mdta' make\n");
    }

    #[test]
    fn test_display_item_key_names_key_and_index()
    {
        let item_key = MetadataItemKey { index: 3, key: MetadataKey { namespace: FourCc(*b"mdta"), name: "make".to_string() } };
        assert_eq!(display_with_failures(&item_key), "Key: 'mdta' make (index 3)\n");
    }
}
