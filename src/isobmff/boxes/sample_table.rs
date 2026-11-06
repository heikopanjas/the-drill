use std::fmt;

use anyhow::{Context, anyhow};

use crate::{Result, byte_reader::ByteReader};

/// Size of the size/type header that starts every sample entry
const SAMPLE_ENTRY_HEADER_SIZE: usize = 8;

/// Sample Description Box (stsd)
#[derive(Debug, Clone)]
pub struct SampleDescriptionBox
{
    pub version:     u8,
    pub entry_count: u32,
    pub entries:     Vec<String>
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
    fn read_entry_format(reader: &mut ByteReader) -> Result<String>
    {
        let entry_size = reader.u32()? as usize;
        let format = reader.array::<4>()?;
        if entry_size < SAMPLE_ENTRY_HEADER_SIZE
        {
            return Err(anyhow!("Invalid sample entry size {} (minimum {})", entry_size, SAMPLE_ENTRY_HEADER_SIZE));
        }
        reader.skip(entry_size - SAMPLE_ENTRY_HEADER_SIZE)?;

        Ok(String::from_utf8_lossy(&format).into_owned())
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

/// Time-to-Sample Box (stts)
#[derive(Debug, Clone)]
pub struct TimeToSampleBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl TimeToSampleBox
{
    /// Parse stts (Time-to-Sample) box
    pub fn parse(data: &[u8]) -> Result<Self, String>
    {
        if data.len() < 8
        {
            return Err("stts box too short".to_string());
        }

        let version = data[0];
        let entry_count = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);

        Ok(TimeToSampleBox { version, entry_count })
    }
}

impl fmt::Display for TimeToSampleBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} time-to-sample entries", self.entry_count)?;
        Ok(())
    }
}

/// Sample-to-Chunk Box (stsc)
#[derive(Debug, Clone)]
pub struct SampleToChunkBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl SampleToChunkBox
{
    /// Parse stsc (Sample-to-Chunk) box
    pub fn parse(data: &[u8]) -> Result<Self, String>
    {
        if data.len() < 8
        {
            return Err("stsc box too short".to_string());
        }

        let version = data[0];
        let entry_count = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);

        Ok(SampleToChunkBox { version, entry_count })
    }
}

impl fmt::Display for SampleToChunkBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} sample-to-chunk entries", self.entry_count)?;
        Ok(())
    }
}

/// Sample Size Box (stsz)
#[derive(Debug, Clone)]
pub struct SampleSizeBox
{
    pub version:      u8,
    pub sample_size:  u32,
    pub sample_count: u32
}

impl SampleSizeBox
{
    /// Parse stsz (Sample Size) box
    pub fn parse(data: &[u8]) -> Result<Self, String>
    {
        if data.len() < 12
        {
            return Err("stsz box too short".to_string());
        }

        let version = data[0];
        let sample_size = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
        let sample_count = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);

        Ok(SampleSizeBox { version, sample_size, sample_count })
    }
}

impl fmt::Display for SampleSizeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        if self.sample_size == 0
        {
            writeln!(f, "Sample Size: Variable")?;
            writeln!(f, "Sample Count: {} (with individual sizes)", self.sample_count)?;
        }
        else
        {
            writeln!(f, "Sample Size: {} bytes (constant)", self.sample_size)?;
            writeln!(f, "Sample Count: {}", self.sample_count)?;
        }
        Ok(())
    }
}

/// Chunk Offset Box (stco)
#[derive(Debug, Clone)]
pub struct ChunkOffsetBox
{
    pub version:     u8,
    pub entry_count: u32
}

impl ChunkOffsetBox
{
    /// Parse stco (Chunk Offset) box
    pub fn parse(data: &[u8]) -> Result<Self, String>
    {
        if data.len() < 8
        {
            return Err("stco box too short".to_string());
        }

        let version = data[0];
        let entry_count = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);

        Ok(ChunkOffsetBox { version, entry_count })
    }
}

impl fmt::Display for ChunkOffsetBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} chunk offsets (32-bit)", self.entry_count)?;
        Ok(())
    }
}

/// 64-bit Chunk Offset Box (co64)
#[derive(Debug, Clone)]
pub struct ChunkOffset64Box
{
    pub version:     u8,
    pub entry_count: u32
}

impl ChunkOffset64Box
{
    /// Parse co64 (64-bit Chunk Offset) box
    pub fn parse(data: &[u8]) -> Result<Self, String>
    {
        if data.len() < 8
        {
            return Err("co64 box too short".to_string());
        }

        let version = data[0];
        let entry_count = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);

        Ok(ChunkOffset64Box { version, entry_count })
    }
}

impl fmt::Display for ChunkOffset64Box
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} chunk offsets (64-bit)", self.entry_count)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    /// Builds an stsd payload with the given entry count followed by raw entry bytes
    fn stsd_payload(entry_count: u32, entries: &[u8]) -> Vec<u8>
    {
        let mut payload = vec![0, 0, 0, 0];
        payload.extend(entry_count.to_be_bytes());
        payload.extend(entries);
        payload
    }

    /// Builds a sample entry header with an explicit size field and body
    fn sample_entry(size: u32, format: &[u8; 4], body: &[u8]) -> Vec<u8>
    {
        let mut entry = size.to_be_bytes().to_vec();
        entry.extend(format);
        entry.extend(body);
        entry
    }

    #[test]
    fn test_parse_valid_entries_returns_formats()
    {
        let mut entries = sample_entry(12, b"avc1", &[1, 2, 3, 4]);
        entries.extend(sample_entry(8, b"mp4a", &[]));

        let stsd = SampleDescriptionBox::parse(&stsd_payload(2, &entries)).unwrap();
        assert_eq!(stsd.entry_count, 2);
        assert_eq!(stsd.entries, ["avc1", "mp4a"]);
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
