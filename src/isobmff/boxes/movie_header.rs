use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{Duration, FullBoxHeader, Matrix, check_timescale, read_versioned_u64}
};

/// Movie Header Box (mvhd)
#[derive(Debug, Clone)]
pub struct MovieHeaderBox
{
    pub version:           u8,
    pub creation_time:     u64,
    pub modification_time: u64,
    pub timescale:         u32,
    pub duration:          Duration,
    pub rate:              f64,
    pub volume:            f64,
    pub matrix:            Matrix,
    pub next_track_id:     u32
}

impl MovieHeaderBox
{
    /// Parse mvhd (Movie Header) box
    ///
    /// Version 0 requires the complete 100-byte payload and version 1 the complete 112-byte payload. A zero timescale or
    /// next track ID is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is shorter than its version's layout, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mvhd", &[0, 1])?.version;
        let creation_time = read_versioned_u64(&mut reader, version)?;
        let modification_time = read_versioned_u64(&mut reader, version)?;
        let timescale = reader.u32()?;
        let duration = Duration::read(&mut reader, version)?;
        let rate = f64::from(i32::from_be_bytes(reader.array()?)) / 65536.0;
        let volume = f64::from(reader.i16()?) / 256.0;
        reader.skip(2 + 8)?; // reserved
        let matrix = Matrix::read(&mut reader)?;
        reader.skip(24)?; // pre_defined
        let next_track_id = reader.u32()?;

        check_timescale(timescale, problems);
        if next_track_id == 0
        {
            problems.push("next_track_ID is 0, which is not a valid track ID".to_string());
        }

        Ok(MovieHeaderBox { version, creation_time, modification_time, timescale, duration, rate, volume, matrix, next_track_id })
    }
}

impl fmt::Display for MovieHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Creation Time: {} (Mac epoch)", self.creation_time)?;
        writeln!(f, "Modification Time: {} (Mac epoch)", self.modification_time)?;
        writeln!(f, "Timescale: {} units/second", self.timescale)?;
        writeln!(f, "Duration: {}", self.duration.describe(self.timescale))?;
        writeln!(f, "Preferred Rate: {:.2}", self.rate)?;
        writeln!(f, "Preferred Volume: {:.2}", self.volume)?;
        writeln!(f, "Matrix: {}", self.matrix)?;
        writeln!(f, "Next Track ID: {}", self.next_track_id)?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    /// Builds a complete mvhd payload with distinct values
    fn mvhd_payload(version: u8, timescale: u32, next_track_id: u32) -> Vec<u8>
    {
        let mut payload = vec![version, 0, 0, 0];
        let wide = |value: u64| {
            if version == 1
            {
                value.to_be_bytes().to_vec()
            }
            else
            {
                (value as u32).to_be_bytes().to_vec()
            }
        };
        payload.extend(wide(10));
        payload.extend(wide(20));
        payload.extend(timescale.to_be_bytes());
        payload.extend(wide(3000));
        payload.extend(0x0001_0000i32.to_be_bytes());
        payload.extend(0x0100i16.to_be_bytes());
        payload.extend([0; 10]);
        for value in Matrix::IDENTITY.0
        {
            payload.extend(value.to_be_bytes());
        }
        payload.extend([0; 24]);
        payload.extend(next_track_id.to_be_bytes());
        payload
    }

    #[test]
    fn test_parse_complete_layouts()
    {
        for (version, len) in [(0u8, 100usize), (1, 112)]
        {
            let payload = mvhd_payload(version, 1000, 2);
            assert_eq!(payload.len(), len);

            let mut problems = Vec::new();
            let mvhd = MovieHeaderBox::parse(&payload, &mut problems).unwrap();
            assert_eq!((mvhd.creation_time, mvhd.modification_time, mvhd.timescale), (10, 20, 1000));
            assert_eq!(mvhd.duration, Duration::Known(3000));
            assert_eq!((mvhd.rate, mvhd.volume, mvhd.next_track_id), (1.0, 1.0, 2));
            assert_eq!(mvhd.matrix, Matrix::IDENTITY);
            assert!(problems.is_empty());
        }
    }

    #[test]
    fn test_parse_every_truncated_length_errors()
    {
        // Review probe mvhd-short: 28 bytes used to decode with a NaN duration
        for version in [0u8, 1]
        {
            let payload = mvhd_payload(version, 1000, 2);
            for len in 0..payload.len()
            {
                assert!(MovieHeaderBox::parse(&payload[..len], &mut Vec::new()).is_err(), "version {} length {}", version, len);
            }
        }
    }

    #[test]
    fn test_parse_reports_zero_timescale_and_track_id()
    {
        let mut problems = Vec::new();
        let mvhd = MovieHeaderBox::parse(&mvhd_payload(0, 0, 0), &mut problems).unwrap();
        assert_eq!(problems.len(), 2);
        assert!(mvhd.to_string().contains("Duration: 3000 units\n"));
    }

    #[test]
    fn test_parse_unknown_version_is_unsupported()
    {
        let mut payload = mvhd_payload(1, 1000, 2);
        payload[0] = 2;
        assert!(MovieHeaderBox::parse(&payload, &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display()
    {
        let mvhd = MovieHeaderBox::parse(&mvhd_payload(0, 1000, 2), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&mvhd),
            "Version: 0\nCreation Time: 10 (Mac epoch)\nModification Time: 20 (Mac epoch)\nTimescale: 1000 units/second\nDuration: 3000 units (3.00 \
             seconds)\nPreferred Rate: 1.00\nPreferred Volume: 1.00\nMatrix: identity\nNext Track ID: 2\n"
        );
    }
}
