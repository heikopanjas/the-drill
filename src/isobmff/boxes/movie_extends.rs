use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, SampleFlags, read_versioned_u64}
};

/// Movie Extends Header Box (mehd): duration of the whole fragmented movie
#[derive(Debug, Clone)]
pub struct MovieExtendsHeaderBox
{
    pub version:           u8,
    /// Duration in movie timescale units, including all fragments
    pub fragment_duration: u64
}

impl MovieExtendsHeaderBox
{
    /// Parse mehd (Movie Extends Header) box; the duration is 32 bits wide in version 0 and 64 bits in version 1
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mehd", &[0, 1])?.version;
        Ok(MovieExtendsHeaderBox { version, fragment_duration: read_versioned_u64(&mut reader, version)? })
    }
}

impl fmt::Display for MovieExtendsHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Fragment Duration: {} units (movie timescale)", self.fragment_duration)
    }
}

/// Track Extends Box (trex): sample defaults for the fragments of one track
#[derive(Debug, Clone)]
pub struct TrackExtendsBox
{
    pub version:                          u8,
    pub track_id:                         u32,
    pub default_sample_description_index: u32,
    pub default_sample_duration:          u32,
    pub default_sample_size:              u32,
    pub default_sample_flags:             SampleFlags
}

impl TrackExtendsBox
{
    /// Parse trex (Track Extends) box
    ///
    /// A zero track ID or sample description index is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the 24-byte payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "trex", &[0])?.version;
        let trex = TrackExtendsBox {
            version,
            track_id: reader.u32()?,
            default_sample_description_index: reader.u32()?,
            default_sample_duration: reader.u32()?,
            default_sample_size: reader.u32()?,
            default_sample_flags: SampleFlags(reader.u32()?)
        };
        if trex.track_id == 0
        {
            problems.push("track_ID is 0, which is not a valid track ID".to_string());
        }
        if trex.default_sample_description_index == 0
        {
            problems.push("default sample description index 0 is invalid; indexes start at 1".to_string());
        }
        Ok(trex)
    }
}

impl fmt::Display for TrackExtendsBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Track ID: {}", self.track_id)?;
        writeln!(f, "Default Sample Description Index: {}", self.default_sample_description_index)?;
        writeln!(f, "Default Sample Duration: {} units", self.default_sample_duration)?;
        writeln!(f, "Default Sample Size: {} bytes", self.default_sample_size)?;
        writeln!(f, "Default Sample Flags: {}", self.default_sample_flags)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    #[test]
    fn test_mehd_versions()
    {
        assert_eq!(MovieExtendsHeaderBox::parse(&[0, 0, 0, 0, 0, 0, 0x03, 0xE8], &mut Vec::new()).unwrap().fragment_duration, 1000);
        assert_eq!(MovieExtendsHeaderBox::parse(&[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0], &mut Vec::new()).unwrap().fragment_duration, 1 << 32);
        assert!(MovieExtendsHeaderBox::parse(&[1, 0, 0, 0, 0, 0, 0, 1], &mut Vec::new()).is_err());
        assert!(MovieExtendsHeaderBox::parse(&[2, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_trex_fields_and_problems()
    {
        let payload: Vec<u8> = [0u32, 1, 1, 1024, 0, 0x0101_0000].iter().flat_map(|value| value.to_be_bytes()).collect();
        let mut problems = Vec::new();
        let trex = TrackExtendsBox::parse(&payload, &mut problems).unwrap();
        assert_eq!((trex.track_id, trex.default_sample_duration, trex.default_sample_size), (1, 1024, 0));
        assert!(trex.default_sample_flags.is_non_sync());
        assert!(problems.is_empty());

        let zero: Vec<u8> = [0u32; 6].iter().flat_map(|value| value.to_be_bytes()).collect();
        TrackExtendsBox::parse(&zero, &mut problems).unwrap();
        assert_eq!(problems.len(), 2);
        assert!(TrackExtendsBox::parse(&payload[..23], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_payloads_error()
    {
        for len in 0..8
        {
            assert!(MovieExtendsHeaderBox::parse(&[0, 0, 0, 0, 0, 0, 0x03, 0xE8][..len], &mut Vec::new()).is_err(), "mehd length {}", len);
        }
        let trex: Vec<u8> = [0u32, 1, 1, 1024, 0, 0].iter().flat_map(|value| value.to_be_bytes()).collect();
        for len in 0..trex.len()
        {
            assert!(TrackExtendsBox::parse(&trex[..len], &mut Vec::new()).is_err(), "trex length {}", len);
        }
    }

    #[test]
    fn test_display_shows_fields()
    {
        let mehd = MovieExtendsHeaderBox::parse(&[0, 0, 0, 0, 0, 0, 0x03, 0xE8], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&mehd), "Version: 0\nFragment Duration: 1000 units (movie timescale)\n");
        let payload: Vec<u8> = [0u32, 1, 2, 1024, 300, 0x0101_0000].iter().flat_map(|value| value.to_be_bytes()).collect();
        let trex = TrackExtendsBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&trex),
            "Version: 0\nTrack ID: 1\nDefault Sample Description Index: 2\nDefault Sample Duration: 1024 units\nDefault Sample Size: 300 bytes\nDefault Sample \
             Flags: 0x01010000 (leading 0, depends on 1, depended on 0, redundancy 0, padding 0, non-sync, priority 0)\n"
        );
    }
}
