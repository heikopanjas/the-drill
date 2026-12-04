use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        boxes::item_info::read_item_id,
        fields::{FullBoxHeader, read_null_terminated},
        table::{check_no_trailing_bytes, write_entries}
    },
    printable::Printable
};

/// One property of an item: a 1-based index into `ipco`, 0 meaning no property
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyAssociation
{
    pub essential: bool,
    pub index:     u16
}

/// Properties of one item
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemProperties
{
    pub item_id:      u32,
    pub associations: Vec<PropertyAssociation>
}

/// Item Property Association Box (ipma)
#[derive(Debug, Clone)]
pub struct ItemPropertyAssociationBox
{
    pub version: u8,
    pub flags:   u32,
    pub entries: Vec<ItemProperties>
}

impl ItemPropertyAssociationBox
{
    /// Parse ipma (Item Property Association) box
    ///
    /// Item IDs are 16 bits wide in version 0 and 32 bits in version 1; property indexes are 7 bits wide, or 15 bits
    /// when flag 0x000001 is set. Bytes after the entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "ipma", &[0, 1])?;
        let count = reader.u32()?;
        // Every entry has at least its item ID and association count
        reader.check_records_fit(
            u64::from(count) *
                if version == 0
                {
                    3
                }
                else
                {
                    5
                },
            count
        )?;
        let wide = flags & 1 != 0;
        let entries = (0..count)
            .map(|_| {
                let item_id = read_item_id(&mut reader, version == 0)?;
                let association_count = reader.u8()?;
                let associations = (0..association_count)
                    .map(|_| {
                        let value = if wide == true
                        {
                            u16::from_be_bytes(reader.array()?)
                        }
                        else
                        {
                            u16::from(reader.u8()?) << 8
                        };
                        Ok(PropertyAssociation {
                            essential: value & 0x8000 != 0,
                            index:     if wide == true
                            {
                                value & 0x7FFF
                            }
                            else
                            {
                                (value >> 8) & 0x7F
                            }
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(ItemProperties { item_id, associations })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        Ok(ItemPropertyAssociationBox { version, flags, entries })
    }
}

impl fmt::Display for ItemPropertyAssociationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} items", self.entries.len())?;
        write_entries(f, &self.entries, |entry| {
            let properties: Vec<String> = entry
                .associations
                .iter()
                .map(|association| {
                    format!(
                        "{}{}",
                        association.index,
                        if association.essential == true
                        {
                            "*"
                        }
                        else
                        {
                            ""
                        }
                    )
                })
                .collect();
            format!("item {}: properties {}", entry.item_id, properties.join(", "))
        })?;
        writeln!(f, "(* essential)")
    }
}

/// Image Spatial Extents Property (ispe)
#[derive(Debug, Clone)]
pub struct ImageSpatialExtentsBox
{
    pub width:  u32,
    pub height: u32
}

impl ImageSpatialExtentsBox
{
    /// Parse ispe (Image Spatial Extents) property; bytes after the dimensions are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the dimensions are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        FullBoxHeader::read(&mut reader, "ispe", &[0])?;
        let ispe = ImageSpatialExtentsBox { width: reader.u32()?, height: reader.u32()? };
        check_no_trailing_bytes(&reader, problems);
        Ok(ispe)
    }
}

impl fmt::Display for ImageSpatialExtentsBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Image Size: {} x {} pixels", self.width, self.height)
    }
}

/// Pixel Information Property (pixi)
#[derive(Debug, Clone)]
pub struct PixelInformationBox
{
    pub bits_per_channel: Vec<u8>
}

impl PixelInformationBox
{
    /// Parse pixi (Pixel Information) property; bytes after the channels are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the channels are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        FullBoxHeader::read(&mut reader, "pixi", &[0])?;
        let channels = usize::from(reader.u8()?);
        let pixi = PixelInformationBox { bits_per_channel: reader.bytes(channels)?.to_vec() };
        check_no_trailing_bytes(&reader, problems);
        Ok(pixi)
    }
}

impl fmt::Display for PixelInformationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let bits: Vec<String> = self.bits_per_channel.iter().map(u8::to_string).collect();
        writeln!(f, "Channels: {}, bits per channel: {}", self.bits_per_channel.len(), bits.join(", "))
    }
}

/// Image Rotation (irot) or Image Mirror (imir) property: a transformation in one byte
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageTransformBox
{
    /// Counter-clockwise rotation in degrees
    Rotation(u16),
    /// Mirror axis: 0 vertical (top and bottom swap), 1 horizontal (left and right swap)
    Mirror(u8)
}

impl ImageTransformBox
{
    /// Parse irot (Image Rotation) property; non-zero reserved bits and bytes after the field are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is empty
    pub fn parse_rotation(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let byte = Self::read_byte(data, 0xFC, problems)?;
        Ok(ImageTransformBox::Rotation(u16::from(byte & 0x03) * 90))
    }

    /// Parse imir (Image Mirror) property; non-zero reserved bits and bytes after the field are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is empty
    pub fn parse_mirror(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let byte = Self::read_byte(data, 0xFE, problems)?;
        Ok(ImageTransformBox::Mirror(byte & 0x01))
    }

    /// Reads the single field byte and checks its `reserved` bits
    fn read_byte(data: &[u8], reserved: u8, problems: &mut Vec<String>) -> Result<u8>
    {
        let mut reader = ByteReader::new(data);
        let byte = reader.u8()?;
        if byte & reserved != 0
        {
            problems.push("reserved bits are not zero".to_string());
        }
        check_no_trailing_bytes(&reader, problems);
        Ok(byte)
    }
}

impl fmt::Display for ImageTransformBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | ImageTransformBox::Rotation(degrees) => writeln!(f, "Rotation: {} degrees counter-clockwise", degrees),
            | ImageTransformBox::Mirror(axis) => writeln!(
                f,
                "Mirror Axis: {} ({})",
                axis,
                if *axis == 0
                {
                    "vertical"
                }
                else
                {
                    "horizontal"
                }
            )
        }
    }
}

/// Auxiliary Type Property (auxC): what an auxiliary image, such as an alpha plane or depth map, contains
#[derive(Debug, Clone)]
pub struct AuxiliaryTypeBox
{
    pub aux_type:    String,
    pub subtype_len: usize
}

impl AuxiliaryTypeBox
{
    /// Parse auxC (Auxiliary Type) property: a URN and optional subtype bytes
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        FullBoxHeader::read(&mut reader, "auxC", &[0])?;
        let (aux_type, rest) = read_null_terminated(reader.rest(), "auxiliary type", problems);
        Ok(AuxiliaryTypeBox { aux_type, subtype_len: rest.len() })
    }
}

impl fmt::Display for AuxiliaryTypeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Auxiliary Type: \"{}\"", Printable(&self.aux_type))?;
        if self.subtype_len > 0
        {
            writeln!(f, "Subtype: {} bytes", self.subtype_len)?;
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
    fn test_ipma_widths()
    {
        let mut problems = Vec::new();
        let narrow = ItemPropertyAssociationBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 2, 0x81, 0x02], &mut problems).unwrap();
        assert_eq!(narrow.entries[0].associations, [PropertyAssociation { essential: true, index: 1 }, PropertyAssociation { essential: false, index: 2 }]);

        let wide = ItemPropertyAssociationBox::parse(&[1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 7, 1, 0x80, 0xC8], &mut problems).unwrap();
        assert_eq!((wide.entries[0].item_id, wide.entries[0].associations[0]), (7, PropertyAssociation { essential: true, index: 200 }));
        assert!(problems.is_empty());

        assert!(ItemPropertyAssociationBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 2, 0x81], &mut Vec::new()).is_err());
        assert!(ItemPropertyAssociationBox::parse(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_image_properties()
    {
        let mut problems = Vec::new();
        assert_eq!(
            ImageSpatialExtentsBox::parse(&[0, 0, 0, 0, 0, 0, 0x0F, 0, 0, 0, 0x08, 0x70], &mut problems).unwrap().to_string(),
            "Image Size: 3840 x 2160 pixels\n"
        );
        assert_eq!(PixelInformationBox::parse(&[0, 0, 0, 0, 3, 8, 8, 8], &mut problems).unwrap().bits_per_channel, [8, 8, 8]);
        assert_eq!(ImageTransformBox::parse_rotation(&[3], &mut problems).unwrap(), ImageTransformBox::Rotation(270));
        assert_eq!(ImageTransformBox::parse_mirror(&[1], &mut problems).unwrap(), ImageTransformBox::Mirror(1));
        let aux = AuxiliaryTypeBox::parse(&[&[0, 0, 0, 0][..], b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0"].concat(), &mut problems).unwrap();
        assert_eq!((aux.aux_type.as_str(), aux.subtype_len), ("urn:mpeg:mpegB:cicp:systems:auxiliary:alpha", 0));
        assert!(problems.is_empty());

        ImageTransformBox::parse_rotation(&[0x05], &mut problems).unwrap();
        assert_eq!(problems, ["reserved bits are not zero"]);
        assert!(PixelInformationBox::parse(&[0, 0, 0, 0, 3, 8], &mut Vec::new()).is_err());
        assert!(ImageTransformBox::parse_mirror(&[], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_ipma_truncated_entries_are_errors()
    {
        let payload = [&[1, 0, 0, 1, 0, 0, 0, 2][..], &[0, 0, 0, 7, 2, 0x80, 0xC8, 0, 3], &[0, 0, 0, 8, 1, 0, 1]].concat();
        for len in 0..payload.len()
        {
            assert!(ItemPropertyAssociationBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
        let ipma = ItemPropertyAssociationBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&ipma), "Version: 1\nEntry Count: 2 items\n  [1] item 7: properties 200*, 3\n  [2] item 8: properties 1\n(* essential)\n");
    }

    #[test]
    fn test_property_truncations_are_errors()
    {
        let ispe = [0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 48];
        for len in 0..ispe.len()
        {
            assert!(ImageSpatialExtentsBox::parse(&ispe[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
        let pixi = [0, 0, 0, 0, 1, 8];
        for len in 0..pixi.len()
        {
            assert!(PixelInformationBox::parse(&pixi[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
        for len in 0..4
        {
            assert!(AuxiliaryTypeBox::parse(&[0; 4][..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
        assert!(ImageTransformBox::parse_rotation(&[], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_property_display()
    {
        let pixi = PixelInformationBox::parse(&[0, 0, 0, 0, 3, 8, 8, 8], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&pixi), "Channels: 3, bits per channel: 8, 8, 8\n");
        let ispe = ImageSpatialExtentsBox::parse(&[0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 48], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&ispe), "Image Size: 64 x 48 pixels\n");
    }

    #[test]
    fn test_image_transform_display()
    {
        assert_eq!(display_with_failures(&ImageTransformBox::Rotation(90)), "Rotation: 90 degrees counter-clockwise\n");
        assert_eq!(display_with_failures(&ImageTransformBox::Mirror(0)), "Mirror Axis: 0 (vertical)\n");
        assert_eq!(display_with_failures(&ImageTransformBox::Mirror(1)), "Mirror Axis: 1 (horizontal)\n");
    }

    #[test]
    fn test_auxc_display_with_and_without_subtype()
    {
        let mut problems = Vec::new();
        let alpha = AuxiliaryTypeBox::parse(&[&[0, 0, 0, 0][..], b"urn:alpha\0"].concat(), &mut problems).unwrap();
        assert_eq!(display_with_failures(&alpha), "Auxiliary Type: \"urn:alpha\"\n");
        let depth = AuxiliaryTypeBox::parse(&[&[0, 0, 0, 0][..], b"urn:depth\0\x01\x02"].concat(), &mut problems).unwrap();
        assert_eq!(display_with_failures(&depth), "Auxiliary Type: \"urn:depth\"\nSubtype: 2 bytes\n");
        assert!(problems.is_empty(), "{:?}", problems);
    }
}
