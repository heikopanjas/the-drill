use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{fields::FullBoxHeader, table::check_no_trailing_bytes}
};

/// ALAC Specific Box (alac inside an `alac` sample entry): Apple's ALACSpecificConfig
#[derive(Debug, Clone)]
pub struct AlacSpecificBox
{
    pub version:            u8,
    pub frame_length:       u32,
    pub compatible_version: u8,
    pub bit_depth:          u8,
    /// Rice coding tuning parameters
    pub rice_parameters:    (u8, u8, u8),
    pub channels:           u8,
    pub max_run:            u16,
    pub max_frame_bytes:    u32,
    pub avg_bit_rate:       u32,
    pub sample_rate:        u32
}

impl AlacSpecificBox
{
    /// Parse the ALAC configuration; a compatible version other than 0 and bytes after the fields are recorded in
    /// `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 24 bytes after the FullBox header are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "alac", &[0])?.version;
        let frame_length = reader.u32()?;
        let [compatible_version, bit_depth, pb, mb, kb, channels] = reader.array()?;
        let alac = AlacSpecificBox {
            version,
            frame_length,
            compatible_version,
            bit_depth,
            rice_parameters: (pb, mb, kb),
            channels,
            max_run: u16::from_be_bytes(reader.array()?),
            max_frame_bytes: reader.u32()?,
            avg_bit_rate: reader.u32()?,
            sample_rate: reader.u32()?
        };
        check_no_trailing_bytes(&reader, problems);
        if compatible_version != 0
        {
            problems.push(format!("compatible version {} is unknown; ALAC decoders support version 0", compatible_version));
        }
        Ok(alac)
    }
}

impl fmt::Display for AlacSpecificBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Frame Length: {} samples", self.frame_length)?;
        writeln!(f, "Compatible Version: {}", self.compatible_version)?;
        writeln!(f, "Bit Depth: {}", self.bit_depth)?;
        writeln!(f, "Rice Parameters: pb {}, mb {}, kb {}", self.rice_parameters.0, self.rice_parameters.1, self.rice_parameters.2)?;
        writeln!(f, "Channels: {}", self.channels)?;
        writeln!(f, "Max Run: {}, Max Frame Bytes: {}", self.max_run, self.max_frame_bytes)?;
        writeln!(f, "Average Bit Rate: {} bits/s", self.avg_bit_rate)?;
        writeln!(f, "Sample Rate: {} Hz", self.sample_rate)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// ALAC configuration: 4096-sample frames, 16 bits, stereo, 1 Mbit/s, 44.1 kHz
    fn payload() -> Vec<u8>
    {
        [&[0, 0, 0, 0, 0, 0, 0x10, 0, 0, 16, 40, 10, 14, 2, 0, 255][..], &[0; 4], &[0, 0x0F, 0x42, 0x40], &[0, 0, 0xAC, 0x44]].concat()
    }

    #[test]
    fn test_fields_and_problems()
    {
        let payload = payload();
        let mut problems = Vec::new();
        let alac = AlacSpecificBox::parse(&payload, &mut problems).unwrap();
        assert_eq!((alac.frame_length, alac.bit_depth, alac.channels, alac.max_run, alac.avg_bit_rate, alac.sample_rate), (4096, 16, 2, 255, 1_000_000, 44100));
        assert!(problems.is_empty());
        assert!(AlacSpecificBox::parse(&payload[..27], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_payload_is_an_error()
    {
        let payload = payload();
        for len in 0..payload.len()
        {
            let error = AlacSpecificBox::parse(&payload[..len], &mut Vec::new()).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_unknown_compatible_version_and_trailing_bytes_are_problems()
    {
        let mut payload = payload();
        payload[8] = 1;
        payload.push(0);
        let mut problems = Vec::new();
        AlacSpecificBox::parse(&payload, &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry", "compatible version 1 is unknown; ALAC decoders support version 0"]);
    }

    #[test]
    fn test_display_lists_every_field()
    {
        let alac = AlacSpecificBox::parse(&payload(), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&alac),
            "Version: 0\nFrame Length: 4096 samples\nCompatible Version: 0\nBit Depth: 16\nRice Parameters: pb 40, mb 10, kb 14\nChannels: 2\nMax Run: 255, Max \
             Frame Bytes: 0\nAverage Bit Rate: 1000000 bits/s\nSample Rate: 44100 Hz\n"
        );
    }
}
