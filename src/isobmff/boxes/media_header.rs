use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{Duration, FullBoxHeader, check_timescale, decode_language, read_versioned_u64}
};

/// Media Header Box (mdhd)
#[derive(Debug, Clone)]
pub struct MediaHeaderBox
{
    pub version:           u8,
    pub creation_time:     u64,
    pub modification_time: u64,
    pub timescale:         u32,
    pub duration:          Duration,
    pub language:          String
}

impl MediaHeaderBox
{
    /// Parse mdhd (Media Header) box
    ///
    /// Version 0 requires the complete 24-byte payload and version 1 the complete 36-byte payload. A zero timescale or
    /// invalid language code is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is shorter than its version's layout, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mdhd", &[0, 1])?.version;
        let creation_time = read_versioned_u64(&mut reader, version)?;
        let modification_time = read_versioned_u64(&mut reader, version)?;
        let timescale = reader.u32()?;
        let duration = Duration::read(&mut reader, version)?;
        let packed_language = u16::from_be_bytes(reader.array()?);
        reader.skip(2)?; // pre_defined (QuickTime: quality)

        check_timescale(timescale, problems);
        let language = decode_language(packed_language, problems);

        Ok(MediaHeaderBox { version, creation_time, modification_time, timescale, duration, language })
    }
}

impl fmt::Display for MediaHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Creation Time: {} (Mac epoch)", self.creation_time)?;
        writeln!(f, "Modification Time: {} (Mac epoch)", self.modification_time)?;
        writeln!(f, "Timescale: {} units/second", self.timescale)?;
        writeln!(f, "Duration: {}", self.duration.describe(self.timescale))?;
        writeln!(f, "Language: {}", self.language)?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    /// Builds a complete mdhd payload
    fn mdhd_payload(version: u8, timescale: u32, duration_all_ones: bool, language: u16) -> Vec<u8>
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
        payload.extend(wide(1));
        payload.extend(wide(2));
        payload.extend(timescale.to_be_bytes());
        payload.extend(
            if duration_all_ones == true
            {
                vec![
                    0xFF;
                    if version == 1
                    {
                        8
                    }
                    else
                    {
                        4
                    }
                ]
            }
            else
            {
                wide(48000)
            }
        );
        payload.extend(language.to_be_bytes());
        payload.extend([0, 0]);
        payload
    }

    #[test]
    fn test_parse_complete_layouts()
    {
        for (version, len) in [(0u8, 24usize), (1, 36)]
        {
            let payload = mdhd_payload(version, 48000, false, 0x15C7);
            assert_eq!(payload.len(), len);

            let mut problems = Vec::new();
            let mdhd = MediaHeaderBox::parse(&payload, &mut problems).unwrap();
            assert_eq!((mdhd.creation_time, mdhd.modification_time, mdhd.timescale), (1, 2, 48000));
            assert_eq!(mdhd.duration, Duration::Known(48000));
            assert_eq!(mdhd.language, "eng");
            assert!(problems.is_empty());

            for short in 0..len
            {
                assert!(MediaHeaderBox::parse(&payload[..short], &mut Vec::new()).is_err(), "version {} length {}", version, short);
            }
        }
    }

    #[test]
    fn test_parse_unknown_duration_and_invalid_fields()
    {
        let mut problems = Vec::new();
        let mdhd = MediaHeaderBox::parse(&mdhd_payload(0, 0, true, 0x7C00), &mut problems).unwrap();
        assert_eq!(mdhd.duration, Duration::Unknown);
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn test_parse_unknown_version_is_unsupported()
    {
        let mut payload = mdhd_payload(0, 1, false, 0x55C4);
        payload[0] = 3;
        assert!(MediaHeaderBox::parse(&payload, &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display()
    {
        let mdhd = MediaHeaderBox::parse(&mdhd_payload(1, 48000, false, 0x15C7), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&mdhd),
            "Version: 1\nCreation Time: 1 (Mac epoch)\nModification Time: 2 (Mac epoch)\nTimescale: 48000 units/second\nDuration: 48000 units (1.00 \
             seconds)\nLanguage: eng\n"
        );
    }
}
