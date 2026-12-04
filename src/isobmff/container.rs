//! Container box kinds and the prefixes some containers carry before their first child

use crate::{
    Result,
    isobmff::{
        content::{DataReferenceBox, IsobmffContent, ItemInfoBox, ItemProtectionBox, MetaBox, SampleDescriptionBox},
        fourcc::FourCc,
        sample_entry::{SampleEntry, VISUAL_PREFIX_LEN}
    }
};

/// Number of payload bytes that suffice to decode any container prefix; the visual sample entry prefix is the longest
pub const MAX_PREFIX_LEN: usize = VISUAL_PREFIX_LEN;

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
    MetadataItem,
    /// `iinf`: FullBox header and an entry count of 16 or 32 bits, then `infe` entries
    ItemInfo,
    /// `stsd`: FullBox header and entry count, then the sample entries
    SampleDescription,
    /// Sample entry of a video track: the visual fields, then codec configuration boxes
    VisualSampleEntry,
    /// Sample entry of a sound track: the audio fields of the entry's version, then codec configuration boxes
    AudioSampleEntry
    {
        /// Version of the enclosing `stsd`, which decides the meaning of audio entry version 1
        stsd_version: u8
    },
    /// 3GPP timed text (`tx3g`) sample entry: display settings and default style, then a font table
    TimedTextSampleEntry,
    /// WebVTT (`wvtt`) sample entry: the common fields, then configuration boxes
    WebVttSampleEntry,
    /// QuickTime timecode (`tmcd`) sample entry: the timecode format, then an optional `name` box
    TimecodeSampleEntry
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
    /// Children of `stsd` are sample entries, whose kind depends on the track's handler; see
    /// [`sample_entry_kind`](crate::isobmff::sample_entry::sample_entry_kind).
    ///
    /// Every child of `ilst` is a metadata item regardless of its type, which may be a `©`-prefixed code, another
    /// four-character code or a binary key index. Outside `ilst` the same codes are leaf boxes, such as QuickTime
    /// user data text in `udta`.
    pub fn of(box_type: &FourCc, parent_type: Option<&FourCc>) -> Option<Self>
    {
        if parent_type.is_some_and(|parent| *parent == b"ilst") == true
        {
            return Some(ContainerKind::MetadataItem);
        }

        match box_type.as_bytes()
        {
            | b"moov" | b"trak" | b"edts" | b"mdia" | b"minf" | b"dinf" | b"stbl" | b"mvex" | b"moof" | b"traf" | b"mfra" | b"sinf" | b"rinf" | b"udta" |
            b"tref" | b"ilst" | b"trgr" | b"grpl" | b"schi" | b"wave" | b"iprp" | b"ipco" | b"gmhd" | b"tapt" => Some(ContainerKind::Plain),
            // In a QuickTime base media header, tmcd holds the timecode media information
            | b"tmcd" if parent_type.is_some_and(|parent| *parent == b"gmhd") == true => Some(ContainerKind::Plain),
            | b"iinf" => Some(ContainerKind::ItemInfo),
            | b"stsd" => Some(ContainerKind::SampleDescription),
            | b"dref" => Some(ContainerKind::DataReference),
            | b"ipro" => Some(ContainerKind::ItemProtection),
            | b"meta" => Some(ContainerKind::Meta),
            | _ => None
        }
    }

    /// Decodes the prefix of a container of this kind from the first bytes of its payload
    ///
    /// `payload` holds at most [`MAX_PREFIX_LEN`] bytes; fewer when the payload is shorter. Defects that still allow
    /// decoding are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is too short for the prefix this kind requires, or its version is not supported
    pub fn decode_prefix(self, payload: &[u8], problems: &mut Vec<String>) -> Result<ContainerPrefix>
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
            | ContainerKind::ItemInfo =>
            {
                let iinf = ItemInfoBox::parse(payload)?;
                ContainerPrefix {
                    len:               iinf.prefix_len(),
                    declared_children: Some(u64::from(iinf.entry_count)),
                    content:           Some(IsobmffContent::ItemInfo(iinf))
                }
            }
            | ContainerKind::SampleDescription =>
            {
                let stsd = SampleDescriptionBox::parse(payload)?;
                ContainerPrefix {
                    len:               SampleDescriptionBox::PREFIX_LEN,
                    declared_children: Some(u64::from(stsd.entry_count)),
                    content:           Some(IsobmffContent::SampleDescription(stsd))
                }
            }
            | ContainerKind::VisualSampleEntry => Self::sample_entry(SampleEntry::parse_visual(payload, problems)?),
            | ContainerKind::AudioSampleEntry { stsd_version } => Self::sample_entry(SampleEntry::parse_audio(payload, stsd_version, problems)?),
            | ContainerKind::TimedTextSampleEntry => Self::sample_entry(SampleEntry::parse_timed_text(payload, problems)?),
            | ContainerKind::WebVttSampleEntry => Self::sample_entry(SampleEntry::parse_webvtt(payload, problems)?),
            | ContainerKind::TimecodeSampleEntry => Self::sample_entry(SampleEntry::parse_timecode(payload, problems)?)
        };
        Ok(prefix)
    }

    /// Returns the prefix of a decoded sample entry, whose children follow its fields
    fn sample_entry(entry: SampleEntry) -> ContainerPrefix
    {
        ContainerPrefix { len: entry.prefix_len(), declared_children: None, content: Some(IsobmffContent::SampleEntry(entry)) }
    }
}

#[cfg(test)]
#[coverage(off)]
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
        let dref = ContainerKind::DataReference.decode_prefix(&[0, 0, 0, 0, 0, 0, 0, 2], &mut Vec::new()).unwrap();
        assert_eq!((dref.len, dref.declared_children), (8, Some(2)));

        let ipro = ContainerKind::ItemProtection.decode_prefix(&[0, 0, 0, 0, 0, 1], &mut Vec::new()).unwrap();
        assert_eq!((ipro.len, ipro.declared_children), (6, Some(1)));

        let plain = ContainerKind::Plain.decode_prefix(&[], &mut Vec::new()).unwrap();
        assert_eq!((plain.len, plain.declared_children), (0, None));
    }

    #[test]
    fn test_short_prefixes_are_rejected()
    {
        for len in 0..8
        {
            assert!(ContainerKind::DataReference.decode_prefix(&[0; 8][..len], &mut Vec::new()).is_err(), "dref length {} must be rejected", len);
        }
        for len in 0..6
        {
            assert!(ContainerKind::ItemProtection.decode_prefix(&[0; 6][..len], &mut Vec::new()).is_err(), "ipro length {} must be rejected", len);
        }
    }
}
