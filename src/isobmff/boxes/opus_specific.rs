use std::fmt;

use crate::{Result, byte_reader::ByteReader, diagnostic::Unsupported, isobmff::table::check_no_trailing_bytes};

/// Channel mapping of a multichannel Opus stream
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpusChannelMapping
{
    pub stream_count:  u8,
    pub coupled_count: u8,
    pub mapping:       Vec<u8>
}

/// Opus Specific Box (dOps)
#[derive(Debug, Clone)]
pub struct OpusSpecificBox
{
    pub version:                u8,
    pub output_channel_count:   u8,
    pub pre_skip:               u16,
    pub input_sample_rate:      u32,
    /// Output gain in Q7.8 decibels
    pub output_gain:            i16,
    pub channel_mapping_family: u8,
    pub channel_mapping:        Option<OpusChannelMapping>
}

impl OpusSpecificBox
{
    /// Parse dOps (Opus Specific) box; unlike the Ogg header, its fields are big-endian
    ///
    /// A zero channel count, more than two channels in mapping family 0, more coupled than total streams and bytes
    /// after the fields are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fields or the channel mapping are truncated, or an [`Unsupported`] error for versions
    /// other than 0
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = reader.u8()?;
        if version != 0
        {
            return Err(Unsupported(format!("dOps version {} is not supported", version)).into());
        }
        let output_channel_count = reader.u8()?;
        let pre_skip = u16::from_be_bytes(reader.array()?);
        let input_sample_rate = reader.u32()?;
        let output_gain = reader.i16()?;
        let channel_mapping_family = reader.u8()?;
        let channel_mapping = if channel_mapping_family != 0
        {
            let stream_count = reader.u8()?;
            let coupled_count = reader.u8()?;
            if coupled_count > stream_count
            {
                problems.push(format!("{} coupled streams exceed the {} streams", coupled_count, stream_count));
            }
            Some(OpusChannelMapping { stream_count, coupled_count, mapping: reader.bytes(usize::from(output_channel_count))?.to_vec() })
        }
        else
        {
            None
        };
        check_no_trailing_bytes(&reader, problems);
        if output_channel_count == 0
        {
            problems.push("output channel count 0 is invalid".to_string());
        }
        if channel_mapping_family == 0 && output_channel_count > 2
        {
            problems.push(format!("channel mapping family 0 allows at most 2 channels, not {}", output_channel_count));
        }

        Ok(OpusSpecificBox { version, output_channel_count, pre_skip, input_sample_rate, output_gain, channel_mapping_family, channel_mapping })
    }
}

impl fmt::Display for OpusSpecificBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Output Channels: {}", self.output_channel_count)?;
        writeln!(f, "Pre-Skip: {} samples", self.pre_skip)?;
        writeln!(f, "Input Sample Rate: {} Hz", self.input_sample_rate)?;
        writeln!(f, "Output Gain: {:.2} dB", f64::from(self.output_gain) / 256.0)?;
        writeln!(f, "Channel Mapping Family: {}", self.channel_mapping_family)?;
        if let Some(mapping) = &self.channel_mapping
        {
            writeln!(f, "Streams: {} ({} coupled), mapping {:?}", mapping.stream_count, mapping.coupled_count, mapping.mapping)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// dOps payload: 6 channels, mapping family 1 with 4 streams, 2 of them coupled
    const SURROUND: [u8; 19] = [0, 6, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 1, 4, 2, 0, 4, 1, 2, 3, 5];

    #[test]
    fn test_stereo_and_multichannel()
    {
        let mut problems = Vec::new();
        let stereo = OpusSpecificBox::parse(&[0, 2, 0x01, 0x38, 0, 0, 0xBB, 0x80, 0xFF, 0x00, 0], &mut problems).unwrap();
        assert_eq!((stereo.output_channel_count, stereo.pre_skip, stereo.input_sample_rate), (2, 312, 48000));
        assert!(stereo.to_string().contains("Output Gain: -1.00 dB"), "{}", stereo);
        assert!(problems.is_empty());

        let surround = OpusSpecificBox::parse(&[0, 6, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 1, 4, 2, 0, 4, 1, 2, 3, 5], &mut problems).unwrap();
        assert_eq!(surround.channel_mapping, Some(OpusChannelMapping { stream_count: 4, coupled_count: 2, mapping: vec![0, 4, 1, 2, 3, 5] }));
        assert!(problems.is_empty());

        OpusSpecificBox::parse(&[0, 6, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(problems, ["channel mapping family 0 allows at most 2 channels, not 6"]);
        assert!(OpusSpecificBox::parse(&[0, 6, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 1, 4, 2, 0], &mut Vec::new()).is_err());
        assert!(OpusSpecificBox::parse(&[1; 11], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_truncated_payload_is_an_error()
    {
        for len in 0..SURROUND.len()
        {
            let error = OpusSpecificBox::parse(&SURROUND[..len], &mut Vec::new()).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_display_lists_the_channel_mapping()
    {
        let surround = OpusSpecificBox::parse(&SURROUND, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&surround),
            "Version: 0\nOutput Channels: 6\nPre-Skip: 0 samples\nInput Sample Rate: 48000 Hz\nOutput Gain: 0.00 dB\nChannel Mapping Family: 1\nStreams: 4 (2 \
             coupled), mapping [0, 4, 1, 2, 3, 5]\n"
        );
    }

    #[test]
    fn test_invalid_counts_are_problems()
    {
        let mut problems = Vec::new();
        let opus = OpusSpecificBox::parse(&[0, 0, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 1, 1, 2, 0xAA], &mut problems).unwrap();
        assert_eq!(opus.channel_mapping, Some(OpusChannelMapping { stream_count: 1, coupled_count: 2, mapping: Vec::new() }));
        assert_eq!(problems, ["2 coupled streams exceed the 1 streams", "1 trailing bytes after the last entry", "output channel count 0 is invalid"]);
    }
}
