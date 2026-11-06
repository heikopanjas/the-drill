use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, read_versioned_u64},
        table::{check_no_trailing_bytes, check_records_fit, write_entries}
    }
};

/// One random access point of a track
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomAccessEntry
{
    pub time:          u64,
    pub moof_offset:   u64,
    pub traf_number:   u32,
    pub trun_number:   u32,
    pub sample_number: u32
}

/// Track Fragment Random Access Box (tfra)
#[derive(Debug, Clone)]
pub struct TrackFragmentRandomAccessBox
{
    pub version:  u8,
    pub track_id: u32,
    pub entries:  Vec<RandomAccessEntry>
}

/// Reads a big-endian unsigned integer of 1 to 4 bytes
fn read_sized(reader: &mut ByteReader, len: usize) -> Result<u32>
{
    Ok(reader.bytes(len)?.iter().fold(0, |value, &byte| (value << 8) | u32::from(byte)))
}

impl TrackFragmentRandomAccessBox
{
    /// Parse tfra (Track Fragment Random Access) box
    ///
    /// Times and moof offsets are 32 bits in version 0 and 64 bits in version 1; the traf, trun and sample numbers are 1
    /// to 4 bytes wide as declared. Numbers below 1 and bytes after the entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, .. } = FullBoxHeader::read(&mut reader, "tfra", &[0, 1])?;
        let track_id = reader.u32()?;
        let sizes = reader.u32()?;
        let (traf_len, trun_len, sample_len) = (((sizes >> 4) & 3) as usize + 1, ((sizes >> 2) & 3) as usize + 1, (sizes & 3) as usize + 1);
        let count = reader.u32()?;
        let wide = if version == 1
        {
            16
        }
        else
        {
            8
        };
        check_records_fit(&reader, u64::from(count) * (wide + traf_len + trun_len + sample_len) as u64, count)?;

        let entries = (0..count)
            .map(|_| {
                Ok(RandomAccessEntry {
                    time:          read_versioned_u64(&mut reader, version)?,
                    moof_offset:   read_versioned_u64(&mut reader, version)?,
                    traf_number:   read_sized(&mut reader, traf_len)?,
                    trun_number:   read_sized(&mut reader, trun_len)?,
                    sample_number: read_sized(&mut reader, sample_len)?
                })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        if entries.iter().any(|entry| entry.traf_number == 0 || entry.trun_number == 0 || entry.sample_number == 0)
        {
            problems.push("traf, trun and sample numbers start at 1; an entry uses 0".to_string());
        }

        Ok(TrackFragmentRandomAccessBox { version, track_id, entries })
    }
}

impl fmt::Display for TrackFragmentRandomAccessBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Track ID: {}", self.track_id)?;
        writeln!(f, "Entry Count: {} random access points", self.entries.len())?;
        write_entries(f, &self.entries, |entry| {
            format!("time {}, moof at 0x{:08X}, traf {}, trun {}, sample {}", entry.time, entry.moof_offset, entry.traf_number, entry.trun_number, entry.sample_number)
        })
    }
}

/// Movie Fragment Random Access Offset Box (mfro): the size of the enclosing `mfra`, read from the end of a file
#[derive(Debug, Clone)]
pub struct MovieFragmentRandomAccessOffsetBox
{
    pub version:   u8,
    pub mfra_size: u32
}

impl MovieFragmentRandomAccessOffsetBox
{
    /// Parse mfro (Movie Fragment Random Access Offset) box
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is truncated or the size is zero, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mfro", &[0])?.version;
        let mfra_size = reader.u32()?;
        if mfra_size == 0
        {
            return Err(anyhow!("mfro declares an mfra size of 0"));
        }
        Ok(MovieFragmentRandomAccessOffsetBox { version, mfra_size })
    }
}

impl fmt::Display for MovieFragmentRandomAccessOffsetBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "mfra Size: {} bytes", self.mfra_size)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_tfra_variable_number_widths()
    {
        // traf number 1 byte, trun number 2 bytes, sample number 4 bytes
        let header = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0, 0, 0, 0b0000_0111], &[0, 0, 0, 1]].concat();
        let entry = [&[0, 0, 0x03, 0xE8][..], &[0, 0, 0x10, 0], &[1], &[0, 1], &[0, 0, 0, 1]].concat();
        let mut problems = Vec::new();
        let tfra = TrackFragmentRandomAccessBox::parse(&[header.clone(), entry.clone()].concat(), &mut problems).unwrap();
        assert_eq!(tfra.entries, [RandomAccessEntry { time: 1000, moof_offset: 0x1000, traf_number: 1, trun_number: 1, sample_number: 1 }]);
        assert!(problems.is_empty());

        assert!(TrackFragmentRandomAccessBox::parse(&[header, entry[..entry.len() - 1].to_vec()].concat(), &mut Vec::new()).is_err());
    }

    #[test]
    fn test_mfro_size()
    {
        assert_eq!(MovieFragmentRandomAccessOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 64], &mut Vec::new()).unwrap().mfra_size, 64);
        assert!(MovieFragmentRandomAccessOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).is_err());
    }
}
