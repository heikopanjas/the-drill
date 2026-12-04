use std::fmt;

use anyhow::anyhow;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader, require};

/// Metadata Box (meta) layout
///
/// ISO/IEC 14496-12 defines `meta` as a FullBox, so its children follow a 4-byte version/flags header. QuickTime
/// `meta` atoms have no such header; their payload starts directly with the `hdlr` child.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaBox
{
    /// ISO FullBox layout with its version and flags
    Iso
    {
        version: u8, flags: u32
    },
    /// QuickTime layout without a FullBox header
    QuickTime
}

impl MetaBox
{
    /// Detects the layout from the start of the payload
    ///
    /// The payload is QuickTime when its first child, at offset 0, is `hdlr`; otherwise it must start with a FullBox
    /// header.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is too short for a FullBox header, or an unsupported-version error
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        require!(data.get(4..8) != Some(b"hdlr".as_slice()), Ok(MetaBox::QuickTime));
        require!(data.is_empty() == false, Err(anyhow!("meta box has no FullBox header (version and flags) and no QuickTime 'hdlr' child")));

        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut ByteReader::new(data), "meta", &[0])?;
        Ok(MetaBox::Iso { version, flags })
    }

    /// Returns the length of the header before the first child
    pub fn prefix_len(&self) -> usize
    {
        match self
        {
            | MetaBox::Iso { .. } => 4,
            | MetaBox::QuickTime => 0
        }
    }
}

impl fmt::Display for MetaBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | MetaBox::Iso { version, flags } => writeln!(f, "Layout: ISO FullBox (version {}, flags 0x{:06X})", version, flags),
            | MetaBox::QuickTime => writeln!(f, "Layout: QuickTime (no FullBox header)")
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_parse_detects_quicktime_layout_by_hdlr_child()
    {
        let payload = [0, 0, 0, 33, b'h', b'd', b'l', b'r', 0, 0, 0, 0];
        assert_eq!(MetaBox::parse(&payload).unwrap(), MetaBox::QuickTime);
        assert_eq!(MetaBox::QuickTime.prefix_len(), 0);
    }

    #[test]
    fn test_parse_reads_iso_fullbox_header()
    {
        let payload = [0, 0, 0, 1, 0, 0, 0, 33, b'h', b'd', b'l', b'r'];
        let meta = MetaBox::parse(&payload).unwrap();
        assert_eq!(meta, MetaBox::Iso { version: 0, flags: 1 });
        assert_eq!(meta.prefix_len(), 4);
    }

    #[test]
    fn test_parse_rejects_missing_or_truncated_fullbox_header()
    {
        for len in 0..4
        {
            assert!(MetaBox::parse(&[0; 4][..len]).is_err(), "length {} must be rejected", len);
        }
    }

    #[test]
    fn test_display_names_the_layout()
    {
        assert_eq!(display_with_failures(&MetaBox::Iso { version: 0, flags: 1 }), "Layout: ISO FullBox (version 0, flags 0x000001)\n");
        assert_eq!(display_with_failures(&MetaBox::QuickTime), "Layout: QuickTime (no FullBox header)\n");
    }
}
