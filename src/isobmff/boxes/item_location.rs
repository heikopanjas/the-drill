use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        boxes::item_info::read_item_id,
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, write_entries}
    }
};

/// Decodes a big-endian unsigned field of 0 (absent, read as 0), 4 or 8 bytes
fn be_value(bytes: &[u8]) -> u64
{
    bytes.iter().fold(0, |value, &byte| value << 8 | u64::from(byte))
}

/// One contiguous piece of an item
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemExtent
{
    /// Index of the item the extent refers to (construction method 2)
    pub index:  u64,
    pub offset: u64,
    /// Length in bytes; 0 means the extent continues to the end of its source
    pub length: u64
}

/// Location of one item's data
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLocation
{
    pub item_id:              u32,
    /// 0: file offsets, 1: offsets into `idat`, 2: extents of other items
    pub construction_method:  u8,
    pub data_reference_index: u16,
    pub base_offset:          u64,
    pub extents:              Vec<ItemExtent>
}

/// Item Location Box (iloc)
#[derive(Debug, Clone)]
pub struct ItemLocationBox
{
    pub version:          u8,
    pub offset_size:      u8,
    pub length_size:      u8,
    pub base_offset_size: u8,
    pub index_size:       u8,
    pub items:            Vec<ItemLocation>
}

impl ItemLocationBox
{
    /// Parse iloc (Item Location) box
    ///
    /// The widths of offsets, lengths, base offsets and extent indexes are declared in the box; versions 1 and 2 add a
    /// construction method, and version 2 widens item IDs and the item count to 32 bits. Construction methods other
    /// than 0, 1 and 2 and bytes after the items are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a declared width is invalid, an item is truncated, or the version is not supported
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "iloc", &[0, 1, 2])?.version;
        let [sizes, more_sizes] = reader.array()?;
        let (offset_size, length_size, base_offset_size) = (sizes >> 4, sizes & 0x0F, more_sizes >> 4);
        let index_size = if version == 0
        {
            0
        }
        else
        {
            more_sizes & 0x0F
        };
        if let Some(size) = [offset_size, length_size, base_offset_size, index_size].into_iter().find(|size| matches!(size, 0 | 4 | 8) == false)
        {
            return Err(anyhow!("field size {} is invalid; 0, 4 or 8 bytes are allowed", size));
        }
        let item_count = read_item_id(&mut reader, version < 2)?;
        // Every item needs at least its ID, data reference index and extent count
        let min_item = if version < 2
        {
            6
        }
        else
        {
            8
        };
        if u64::from(item_count) * min_item > reader.remaining() as u64
        {
            return Err(anyhow!("{} items need at least {} bytes, but only {} remain", item_count, u64::from(item_count) * min_item, reader.remaining()));
        }

        let items = (0..item_count)
            .map(|_| {
                let item_id = read_item_id(&mut reader, version < 2)?;
                let construction_method = if version == 0
                {
                    0
                }
                else
                {
                    (u16::from_be_bytes(reader.array()?) & 0x0F) as u8
                };
                let data_reference_index = u16::from_be_bytes(reader.array()?);
                let base_offset = be_value(reader.bytes(usize::from(base_offset_size))?);
                let extent_count = u16::from_be_bytes(reader.array()?);
                let extent_len = usize::from(index_size) + usize::from(offset_size) + usize::from(length_size);
                let extents = if extent_len > 0
                {
                    let table = reader.table(u64::from(extent_count) * extent_len as u64, u32::from(extent_count))?;
                    table
                        .chunks_exact(extent_len)
                        .map(|extent| {
                            let (index, fields) = extent.split_at(usize::from(index_size));
                            let (offset, length) = fields.split_at(usize::from(offset_size));
                            ItemExtent { index: be_value(index), offset: be_value(offset), length: be_value(length) }
                        })
                        .collect()
                }
                else if extent_count <= 1
                {
                    // An extent without fields means the whole source
                    vec![ItemExtent::default(); usize::from(extent_count)]
                }
                else
                {
                    // Extents without fields all mean the whole source, so more than one cannot be meaningful
                    return Err(anyhow!("item {} declares {} extents without offset or length fields", item_id, extent_count));
                };
                Ok(ItemLocation { item_id, construction_method, data_reference_index, base_offset, extents })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        if let Some(item) = items.iter().find(|item| item.construction_method > 2)
        {
            problems.push(format!("item {} uses construction method {}; only 0, 1 and 2 are defined", item.item_id, item.construction_method));
        }

        Ok(ItemLocationBox { version, offset_size, length_size, base_offset_size, index_size, items })
    }
}

impl fmt::Display for ItemLocationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Field Sizes: offset {}, length {}, base offset {}, index {} bytes", self.offset_size, self.length_size, self.base_offset_size, self.index_size)?;
        writeln!(f, "Item Count: {}", self.items.len())?;
        write_entries(f, &self.items, |item| {
            let method = match item.construction_method
            {
                | 0 => "file",
                | 1 => "idat",
                | 2 => "items",
                | _ => "reserved"
            };
            let extents: Vec<String> = item.extents.iter().map(|extent| format!("0x{:X}+{}", item.base_offset + extent.offset, extent.length)).collect();
            format!("item {}: {} (method {}), extents {}", item.item_id, method, item.construction_method, extents.join(", "))
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_version_widths()
    {
        let mut problems = Vec::new();
        // Version 0: 4-byte offsets and lengths, no base offset; one item with one extent
        let v0 = ItemLocationBox::parse(&[0, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0x01, 0, 0, 0, 0, 100], &mut problems).unwrap();
        assert_eq!(v0.items, [ItemLocation {
            item_id:              1,
            construction_method:  0,
            data_reference_index: 0,
            base_offset:          0,
            extents:              vec![ItemExtent { index: 0, offset: 256, length: 100 }]
        }]);

        // Version 1: construction method 1 (idat), 4-byte base offset, 4-byte index
        let v1 = [&[1, 0, 0, 0, 0x04, 0x44, 0, 1, 0, 2, 0, 1, 0, 0, 0, 0, 0, 8, 0, 1][..], &[0, 0, 0, 0], &[0, 0, 0, 16]].concat();
        let v1 = ItemLocationBox::parse(&v1, &mut problems).unwrap();
        assert_eq!((v1.items[0].construction_method, v1.items[0].base_offset, v1.items[0].extents[0].length), (1, 8, 16));

        // Version 2: 32-bit item count and IDs, 8-byte offsets
        let v2 = [&[2, 0, 0, 0, 0x80, 0x00, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1][..], &[0, 0, 0, 0, 0, 0, 1, 0]].concat();
        assert_eq!(ItemLocationBox::parse(&v2, &mut problems).unwrap().items[0].extents[0].offset, 256);
        assert!(problems.is_empty(), "{:?}", problems);
    }

    #[test]
    fn test_invalid_layouts()
    {
        assert!(ItemLocationBox::parse(&[0, 0, 0, 0, 0x34, 0x00, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).is_err());
        assert!(ItemLocationBox::parse(&[0, 0, 0, 0, 0x44, 0x00, 0xFF, 0xFF, 0, 1], &mut Vec::new()).is_err());
        assert!(ItemLocationBox::parse(&[0, 0, 0, 0, 0x00, 0x00, 0, 1, 0, 1, 0, 0, 0xFF, 0xFF], &mut Vec::new()).is_err());
        assert!(ItemLocationBox::parse(&[0, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 1, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0], &mut Vec::new()).is_err());
        let mut problems = Vec::new();
        ItemLocationBox::parse(&[1, 0, 0, 0, 0x00, 0x00, 0, 1, 0, 1, 0, 3, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(problems, ["item 1 uses construction method 3; only 0, 1 and 2 are defined"]);
    }

    /// Version 1 payload with 4-byte fields: item 1 in idat at base 8, item 2 built from item 1
    fn two_items() -> Vec<u8>
    {
        let item = |id: u8, method: u8, base: u8| [&[0, id, 0, method, 0, 0, 0, 0, 0, base, 0, 1][..], &[0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3]].concat();
        [&[1, 0, 0, 0, 0x44, 0x44, 0, 2][..], &item(1, 1, 8), &item(2, 2, 0)].concat()
    }

    #[test]
    fn test_truncated_items_are_errors()
    {
        let payload = two_items();
        for len in 0..payload.len()
        {
            assert!(ItemLocationBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
        let error = ItemLocationBox::parse(&payload[..payload.len() - 1], &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "1 entries need 12 bytes, but only 11 remain");
    }

    #[test]
    fn test_extent_without_fields_means_whole_source()
    {
        let iloc = ItemLocationBox::parse(&[0, 0, 0, 0, 0x00, 0x00, 0, 2, 0, 1, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0], &mut Vec::new()).unwrap();
        assert_eq!(iloc.items[0].extents, [ItemExtent::default()]);
        assert!(iloc.items[1].extents.is_empty());
        let error = ItemLocationBox::parse(&[0, 0, 0, 0, 0x00, 0x00, 0, 1, 0, 1, 0, 0, 0, 2], &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "item 1 declares 2 extents without offset or length fields");
    }

    #[test]
    fn test_display_names_construction_methods()
    {
        let mut problems = Vec::new();
        let mut payload = two_items();
        payload.extend([0, 3, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0]);
        payload[7] = 3;
        let iloc = ItemLocationBox::parse(&payload, &mut problems).unwrap();
        assert_eq!(problems, ["item 3 uses construction method 7; only 0, 1 and 2 are defined"]);
        let v0 = ItemLocationBox::parse(&[0, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0x01, 0, 0, 0, 0, 100], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&iloc),
            "Version: 1\nField Sizes: offset 4, length 4, base offset 4, index 4 bytes\nItem Count: 3\n\x20 [1] item 1: idat (method 1), extents 0xA+3\n  [2] item \
             2: items (method 2), extents 0x2+3\n\x20 [3] item 3: reserved (method 7), extents \n"
        );
        assert_eq!(
            display_with_failures(&v0),
            "Version: 0\nField Sizes: offset 4, length 4, base offset 0, index 0 bytes\nItem Count: 1\n  [1] item 1: file (method 0), extents 0x100+100\n"
        );
    }
}
