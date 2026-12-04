use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, write_entries}
    },
    record::Record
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
fn read_sized(record: &mut Record, len: usize) -> u32
{
    (0..len).fold(0, |value, _| (value << 8) | u32::from(record.u8()))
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
        let entries: Vec<RandomAccessEntry> = reader
            .records(count, wide + traf_len + trun_len + sample_len)?
            .map(|mut record| RandomAccessEntry {
                time:          record.versioned_u64(version),
                moof_offset:   record.versioned_u64(version),
                traf_number:   read_sized(&mut record, traf_len),
                trun_number:   read_sized(&mut record, trun_len),
                sample_number: read_sized(&mut record, sample_len)
            })
            .collect();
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
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Version 1 tfra payload for track 3 with 1-byte traf, 2-byte trun and 3-byte sample numbers and the given entries
    fn tfra_v1(entries: &[(u64, u64, u8, u16, u32)]) -> Vec<u8>
    {
        let mut payload = [&[1, 0, 0, 0, 0, 0, 0, 3][..], &[0, 0, 0, 0b0000_0110]].concat();
        payload.extend((entries.len() as u32).to_be_bytes());
        for &(time, moof_offset, traf, trun, sample) in entries
        {
            payload.extend([&time.to_be_bytes()[..], &moof_offset.to_be_bytes(), &[traf], &trun.to_be_bytes(), &sample.to_be_bytes()[1..]].concat());
        }
        payload
    }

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

    #[test]
    fn test_tfra_version_1_and_zero_numbers()
    {
        let mut problems = Vec::new();
        let tfra = TrackFragmentRandomAccessBox::parse(&tfra_v1(&[(1 << 33, 0x1000, 1, 2, 0x10203)]), &mut problems).unwrap();
        assert_eq!(tfra.entries, [RandomAccessEntry { time: 1 << 33, moof_offset: 0x1000, traf_number: 1, trun_number: 2, sample_number: 0x10203 }]);
        assert!(problems.is_empty());

        for (traf, trun, sample) in [(0, 1, 1), (1, 0, 1), (1, 1, 0)]
        {
            let mut problems = Vec::new();
            TrackFragmentRandomAccessBox::parse(&tfra_v1(&[(0, 0, traf, trun, sample)]), &mut problems).unwrap();
            assert_eq!(problems, ["traf, trun and sample numbers start at 1; an entry uses 0"]);
        }
    }

    #[test]
    fn test_tfra_truncated_payload_errors()
    {
        let payload = tfra_v1(&[(1, 2, 1, 1, 1)]);
        for len in 0..payload.len()
        {
            assert!(TrackFragmentRandomAccessBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        assert_eq!(TrackFragmentRandomAccessBox::parse(&payload[..20], &mut Vec::new()).unwrap_err().to_string(), "1 entries need 22 bytes, but only 4 remain");
    }

    #[test]
    fn test_tfra_display_lists_access_points()
    {
        let tfra = TrackFragmentRandomAccessBox::parse(&tfra_v1(&[(1000, 0x1000, 1, 2, 3)]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&tfra),
            "Version: 1\nTrack ID: 3\nEntry Count: 1 random access points\n  [1] time 1000, moof at 0x00001000, traf 1, trun 2, sample 3\n"
        );
    }

    #[test]
    fn test_mfro_truncated_and_display()
    {
        for len in 0..8
        {
            assert!(MovieFragmentRandomAccessOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 64][..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        let mfro = MovieFragmentRandomAccessOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 64], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&mfro), "Version: 0\nmfra Size: 64 bytes\n");
    }
}
