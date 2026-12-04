use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{boxes::item_info::read_item_id, fields::FullBoxHeader, fourcc::FourCc}
};

/// Most referenced item IDs listed per reference before the rest is summarized
const SHOWN_IDS: usize = 16;

/// References of one type from one item to other items
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReference
{
    /// Reference type, such as `thmb` (thumbnail), `dimg` (derived image), `auxl` (auxiliary) or `cdsc` (describes)
    pub reference_type: FourCc,
    pub from_item_id:   u32,
    pub to_item_ids:    Vec<u32>
}

/// Item Reference Box (iref)
///
/// Its children are single item type reference boxes whose item IDs are 16 bits wide in version 0 and 32 bits in
/// version 1, so they are decoded with the box rather than walked as independent boxes.
#[derive(Debug, Clone)]
pub struct ItemReferenceBox
{
    pub version:    u8,
    pub references: Vec<ItemReference>
}

impl ItemReferenceBox
{
    /// Parse iref (Item Reference) box and its reference boxes
    ///
    /// # Errors
    ///
    /// Returns an error if a reference box has an invalid size or is truncated, or the version is not supported
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "iref", &[0, 1])?.version;
        let mut references = Vec::new();
        while reader.remaining() > 0
        {
            let size = reader.u32()? as usize;
            let reference_type = FourCc(reader.array()?);
            let Some(body) = size.checked_sub(8).and_then(|len| reader.bytes(len).ok())
            else
            {
                return Err(anyhow!("'{}' reference box size {} does not fit the {} bytes left in iref", reference_type, size, reader.remaining() + 8));
            };
            let mut body = ByteReader::new(body);
            let from_item_id = read_item_id(&mut body, version == 0)?;
            let count = u16::from_be_bytes(body.array()?);
            let to_item_ids = (0..count).map(|_| read_item_id(&mut body, version == 0)).collect::<Result<Vec<_>>>()?;
            if body.remaining() > 0
            {
                problems.push(format!("{} bytes follow the '{}' reference of item {}", body.remaining(), reference_type, from_item_id));
            }
            references.push(ItemReference { reference_type, from_item_id, to_item_ids });
        }
        Ok(ItemReferenceBox { version, references })
    }
}

impl fmt::Display for ItemReferenceBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        for reference in &self.references
        {
            let ids: Vec<String> = reference.to_item_ids.iter().take(SHOWN_IDS).map(u32::to_string).collect();
            let more = reference.to_item_ids.len().saturating_sub(SHOWN_IDS);
            let suffix = if more > 0
            {
                format!(" ... {} more", more)
            }
            else
            {
                String::new()
            };
            writeln!(f, "'{}': item {} -> {}{}", reference.reference_type, reference.from_item_id, ids.join(", "), suffix)?;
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
    fn test_reference_widths()
    {
        let mut problems = Vec::new();
        let v0 = [&[0, 0, 0, 0][..], &[0, 0, 0, 14], b"thmb", &[0, 2, 0, 1, 0, 1], &[0, 0, 0, 16], b"dimg", &[0, 9, 0, 2, 0, 3, 0, 4]].concat();
        let iref = ItemReferenceBox::parse(&v0, &mut problems).unwrap();
        assert_eq!(iref.references[1], ItemReference { reference_type: FourCc(*b"dimg"), from_item_id: 9, to_item_ids: vec![3, 4] });
        assert!(iref.to_string().contains("'thmb': item 2 -> 1\n'dimg': item 9 -> 3, 4"), "{}", iref);

        let v1 = [&[1, 0, 0, 0][..], &[0, 0, 0, 18], b"cdsc", &[0, 0, 0, 7, 0, 1, 0, 0, 0, 1]].concat();
        assert_eq!(ItemReferenceBox::parse(&v1, &mut problems).unwrap().references[0].to_item_ids, [1]);
        assert!(problems.is_empty());

        assert!(ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, 30], b"thmb", &[0, 2, 0, 1, 0, 1]].concat(), &mut Vec::new()).is_err());
        assert!(ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, 12], b"thmb", &[0, 2, 0, 1]].concat(), &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_references_are_errors()
    {
        let payload = [&[0, 0, 0, 0][..], &[0, 0, 0, 14], b"thmb", &[0, 2, 0, 1, 0, 1]].concat();
        for len in 0..payload.len()
        {
            // A prefix of the header or of the reference box header, or a box size that no longer fits
            assert_eq!(ItemReferenceBox::parse(&payload[..len], &mut Vec::new()).is_err(), len != 4, "{} bytes", len);
        }
        for body in [&[0][..], &[0, 2], &[0, 2, 0]]
        {
            let size = 8 + body.len() as u8;
            assert!(ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, size], b"thmb", body].concat(), &mut Vec::new()).is_err());
        }
        let error = ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, 7], b"thmb"].concat(), &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "'thmb' reference box size 7 does not fit the 8 bytes left in iref");
    }

    #[test]
    fn test_bytes_after_reference_are_problems()
    {
        let mut problems = Vec::new();
        let iref = ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, 15], b"auxl", &[0, 2, 0, 1, 0, 1, 9]].concat(), &mut problems).unwrap();
        assert_eq!(iref.references[0].to_item_ids, [1]);
        assert_eq!(problems, ["1 bytes follow the 'auxl' reference of item 2"]);
    }

    #[test]
    fn test_display_summarizes_long_reference_lists()
    {
        let ids: Vec<u8> = (1..=18).flat_map(|id| [0, id]).collect();
        let iref = ItemReferenceBox::parse(&[&[0, 0, 0, 0][..], &[0, 0, 0, 48], b"dimg", &[0, 20, 0, 18], &ids].concat(), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&iref), "Version: 0\n'dimg': item 20 -> 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16 ... 2 more\n");
    }
}
