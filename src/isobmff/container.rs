//! Container box kinds and the prefixes some containers carry before their first child

use crate::{
    Result,
    isobmff::{
        content::{DataReferenceBox, IsobmffContent, ItemProtectionBox, MetaBox},
        fourcc::FourCc
    }
};

/// Number of payload bytes that suffice to decode any container prefix
pub const MAX_PREFIX_LEN: usize = 8;

/// How a container box lays out its payload
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerKind
{
    /// Children start at the beginning of the payload
    Plain,
    /// `dref`: FullBox header and entry count, then the data entries
    DataReference,
    /// `ipro`: FullBox header and protection count, then `sinf` boxes
    ItemProtection,
    /// `meta`: ISO FullBox header, or none in the QuickTime layout, then the children
    Meta,
    /// Child of `ilst`: an iTunes metadata item holding `data`, `mean` and `name` boxes
    MetadataItem
}

/// Decoded prefix of a container
#[derive(Debug)]
pub struct ContainerPrefix
{
    /// Number of payload bytes before the first child
    pub len:               usize,
    /// Decoded prefix fields, for containers that have a prefix
    pub content:           Option<IsobmffContent>,
    /// Number of children the prefix declares, for containers that declare one
    pub declared_children: Option<u64>
}

impl ContainerKind
{
    /// Returns the container kind of a box of `box_type` inside a parent of `parent_type`, or `None` for leaf boxes
    ///
    /// Every child of `ilst` is a metadata item regardless of its type, which may be a `©`-prefixed code, another
    /// four-character code or a binary key index. Outside `ilst` the same codes are leaf boxes, such as QuickTime
    /// user data text in `udta`.
    pub fn of(box_type: &FourCc, parent_type: Option<&FourCc>) -> Option<Self>
    {
        if parent_type.is_some_and(|parent| *parent == b"ilst")
        {
            return Some(ContainerKind::MetadataItem);
        }

        match box_type.as_bytes()
        {
            | b"moov" | b"trak" | b"edts" | b"mdia" | b"minf" | b"dinf" | b"stbl" | b"mvex" | b"moof" | b"traf" | b"mfra" | b"sinf" | b"rinf" | b"udta" |
            b"tref" | b"ilst" | b"trgr" | b"grpl" | b"schi" => Some(ContainerKind::Plain),
            | b"dref" => Some(ContainerKind::DataReference),
            | b"ipro" => Some(ContainerKind::ItemProtection),
            | b"meta" => Some(ContainerKind::Meta),
            | _ => None
        }
    }

    /// Decodes the prefix of a container of this kind from the first bytes of its payload
    ///
    /// `payload` holds at most [`MAX_PREFIX_LEN`] bytes; fewer when the payload is shorter.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is too short for the prefix this kind requires
    pub fn decode_prefix(self, payload: &[u8]) -> Result<ContainerPrefix>
    {
        let prefix = match self
        {
            | ContainerKind::Plain | ContainerKind::MetadataItem => ContainerPrefix { len: 0, content: None, declared_children: None },
            | ContainerKind::DataReference =>
            {
                let dref = DataReferenceBox::parse(payload)?;
                ContainerPrefix {
                    len:               8,
                    declared_children: Some(u64::from(dref.entry_count)),
                    content:           Some(IsobmffContent::DataReference(dref))
                }
            }
            | ContainerKind::ItemProtection =>
            {
                let ipro = ItemProtectionBox::parse(payload)?;
                ContainerPrefix {
                    len:               ItemProtectionBox::PREFIX_LEN,
                    declared_children: Some(u64::from(ipro.protection_count)),
                    content:           Some(IsobmffContent::ItemProtection(ipro))
                }
            }
            | ContainerKind::Meta =>
            {
                let meta = MetaBox::parse(payload)?;
                ContainerPrefix { len: meta.prefix_len(), declared_children: None, content: Some(IsobmffContent::Meta(meta)) }
            }
        };
        Ok(prefix)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_metadata_items_are_containers_only_under_ilst()
    {
        let title = FourCc(*b"\xA9nam");
        assert_eq!(ContainerKind::of(&title, Some(&FourCc(*b"ilst"))), Some(ContainerKind::MetadataItem));
        assert_eq!(ContainerKind::of(&FourCc([0, 0, 0, 1]), Some(&FourCc(*b"ilst"))), Some(ContainerKind::MetadataItem));
        assert_eq!(ContainerKind::of(&title, Some(&FourCc(*b"udta"))), None);
        assert_eq!(ContainerKind::of(&FourCc(*b"trkn"), None), None);
    }

    #[test]
    fn test_prefix_lengths_and_declared_children()
    {
        let dref = ContainerKind::DataReference.decode_prefix(&[0, 0, 0, 0, 0, 0, 0, 2]).unwrap();
        assert_eq!((dref.len, dref.declared_children), (8, Some(2)));

        let ipro = ContainerKind::ItemProtection.decode_prefix(&[0, 0, 0, 0, 0, 1]).unwrap();
        assert_eq!((ipro.len, ipro.declared_children), (6, Some(1)));

        let plain = ContainerKind::Plain.decode_prefix(&[]).unwrap();
        assert_eq!((plain.len, plain.declared_children), (0, None));
    }

    #[test]
    fn test_short_prefixes_are_rejected()
    {
        for len in 0..8
        {
            assert!(ContainerKind::DataReference.decode_prefix(&[0; 8][..len]).is_err(), "dref length {} must be rejected", len);
        }
        for len in 0..6
        {
            assert!(ContainerKind::ItemProtection.decode_prefix(&[0; 6][..len]).is_err(), "ipro length {} must be rejected", len);
        }
    }
}
