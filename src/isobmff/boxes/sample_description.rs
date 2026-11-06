use std::fmt;

use anyhow::{Context, anyhow};

use crate::{Result, byte_reader::ByteReader, isobmff::fourcc::FourCc};

/// Size of the size/type header that starts every sample entry
const SAMPLE_ENTRY_HEADER_SIZE: usize = 8;

/// Sample Description Box (stsd)
#[derive(Debug, Clone)]
pub struct SampleDescriptionBox
{
    pub version:     u8,
    pub entry_count: u32,
    pub entries:     Vec<FourCc>
}

impl SampleDescriptionBox
{
    /// Parse stsd (Sample Description) box
    ///
    /// Every claimed sample entry must be present, at least 8 bytes long and contained in the payload.
    ///
    /// # Errors
    ///
    /// Returns an error if the header is truncated, the entry count exceeds what the payload can hold, or an entry
    /// size is smaller than its header or extends beyond the payload
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = reader.u8()?;
        reader.skip(3)?; // flags
        let entry_count = reader.u32()?;

        // Every entry starts with an 8-byte size/type header, so a larger count cannot be satisfied
        let max_entries = reader.remaining() / SAMPLE_ENTRY_HEADER_SIZE;
        if entry_count as usize > max_entries
        {
            return Err(anyhow!("stsd entry count {} exceeds the {} entries that fit in {} bytes", entry_count, max_entries, reader.remaining()));
        }

        let mut entries = Vec::with_capacity(entry_count as usize);
        for index in 0..entry_count
        {
            entries.push(Self::read_entry_format(&mut reader).with_context(|| format!("stsd entry {} of {}", index + 1, entry_count))?);
        }

        Ok(SampleDescriptionBox { version, entry_count, entries })
    }

    /// Reads one sample entry and returns its format code, advancing past the entry body
    fn read_entry_format(reader: &mut ByteReader) -> Result<FourCc>
    {
        let entry_size = reader.u32()? as usize;
        let format = reader.array::<4>()?;
        if entry_size < SAMPLE_ENTRY_HEADER_SIZE
        {
            return Err(anyhow!("Invalid sample entry size {} (minimum {})", entry_size, SAMPLE_ENTRY_HEADER_SIZE));
        }
        reader.skip(entry_size - SAMPLE_ENTRY_HEADER_SIZE)?;

        Ok(FourCc(format))
    }
}

impl fmt::Display for SampleDescriptionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {}", self.entry_count)?;
        if self.entries.is_empty() == false
        {
            write!(f, "Sample Entries: ")?;
            let entry_list: Vec<String> = self.entries.iter().map(|e| format!("'{}'", e)).collect();
            writeln!(f, "{}", entry_list.join(", "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::test_fixtures::{full_box_payload, raw_box_header};

    /// Builds an stsd payload with the given entry count followed by raw entry bytes
    fn stsd_payload(entry_count: u32, entries: &[u8]) -> Vec<u8>
    {
        full_box_payload(0, 0, &[&entry_count.to_be_bytes()[..], entries].concat())
    }

    /// Builds a sample entry header with an explicit size field and body
    fn sample_entry(size: u32, format: &[u8; 4], body: &[u8]) -> Vec<u8>
    {
        [raw_box_header(size, format, None), body.to_vec()].concat()
    }

    #[test]
    fn test_parse_valid_entries_returns_formats()
    {
        let mut entries = sample_entry(12, b"avc1", &[1, 2, 3, 4]);
        entries.extend(sample_entry(8, b"mp4a", &[]));

        let stsd = SampleDescriptionBox::parse(&stsd_payload(2, &entries)).unwrap();
        assert_eq!(stsd.entry_count, 2);
        assert_eq!(stsd.entries, [FourCc(*b"avc1"), FourCc(*b"mp4a")]);
    }

    #[test]
    fn test_parse_empty_entry_list_succeeds()
    {
        let stsd = SampleDescriptionBox::parse(&stsd_payload(0, &[])).unwrap();
        assert!(stsd.entries.is_empty());
    }

    #[test]
    fn test_parse_entry_size_below_header_errors()
    {
        for size in 0..8
        {
            let entries = sample_entry(size, b"avc1", &[0; 16]);
            assert!(SampleDescriptionBox::parse(&stsd_payload(3, &entries)).is_err(), "entry size {} must be rejected", size);
        }
    }

    #[test]
    fn test_parse_truncated_headers_error()
    {
        for len in 0..8
        {
            assert!(SampleDescriptionBox::parse(&stsd_payload(0, &[])[..len]).is_err(), "header length {} must be rejected", len);
        }
        let entry = sample_entry(8, b"avc1", &[]);
        assert!(SampleDescriptionBox::parse(&stsd_payload(1, &entry[..7])).is_err());
    }

    #[test]
    fn test_parse_huge_count_errors_before_iterating()
    {
        let entries = sample_entry(8, b"avc1", &[]);
        assert!(SampleDescriptionBox::parse(&stsd_payload(u32::MAX, &entries)).is_err());
    }

    #[test]
    fn test_parse_overlong_entry_errors()
    {
        let entries = sample_entry(100, b"avc1", &[0; 8]);
        assert!(SampleDescriptionBox::parse(&stsd_payload(1, &entries)).is_err());
    }

    #[test]
    fn test_parse_missing_claimed_entry_errors()
    {
        let mut entries = sample_entry(8, b"avc1", &[]);
        entries.extend([0; 7]);
        assert!(SampleDescriptionBox::parse(&stsd_payload(2, &entries)).is_err());
    }
}
