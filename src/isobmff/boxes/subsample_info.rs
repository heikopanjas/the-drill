use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, write_entries}
    }
};

/// One subsample of a sample
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subsample
{
    pub size:                      u32,
    pub priority:                  u8,
    pub discardable:               bool,
    pub codec_specific_parameters: u32
}

/// Subsamples of one sample, located by its distance from the previous entry's sample
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubsampleEntry
{
    pub sample_delta: u32,
    pub subsamples:   Vec<Subsample>
}

/// Sub-Sample Information Box (subs)
#[derive(Debug, Clone)]
pub struct SubsampleInfoBox
{
    pub version: u8,
    /// Codec-specific meaning of the subsamples
    pub flags:   u32,
    pub entries: Vec<SubsampleEntry>
}

impl SubsampleInfoBox
{
    /// Parse subs (Sub-Sample Information) box; subsample sizes are 16 bits wide in version 0 and 32 bits in version 1
    ///
    /// Bytes after the entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "subs", &[0, 1])?;
        let count = reader.u32()?;
        reader.check_records_fit(u64::from(count) * 6, count)?;
        let subsample_len = if version == 1
        {
            10
        }
        else
        {
            8
        };
        let entries = (0..count)
            .map(|_| {
                let sample_delta = reader.u32()?;
                let subsample_count = u16::from_be_bytes(reader.array()?);
                let subsamples = reader
                    .records(u32::from(subsample_count), subsample_len)?
                    .map(|mut record| Subsample {
                        size:                      if version == 1
                        {
                            record.u32()
                        }
                        else
                        {
                            u32::from(record.u16())
                        },
                        priority:                  record.u8(),
                        discardable:               record.u8() != 0,
                        codec_specific_parameters: record.u32()
                    })
                    .collect();
                Ok(SubsampleEntry { sample_delta, subsamples })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        Ok(SubsampleInfoBox { version, flags, entries })
    }

    /// Returns the highest sample number an entry refers to
    pub fn last_sample(&self) -> u64
    {
        self.entries.iter().map(|entry| u64::from(entry.sample_delta)).sum()
    }
}

impl fmt::Display for SubsampleInfoBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Flags: 0x{:06X}", self.flags)?;
        writeln!(f, "Entry Count: {}", self.entries.len())?;
        write_entries(f, &self.entries, |entry| {
            let sizes: Vec<String> = entry.subsamples.iter().map(|subsample| subsample.size.to_string()).collect();
            format!("sample +{}: {} subsamples ({} bytes)", entry.sample_delta, entry.subsamples.len(), sizes.join(", "))
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_versions_and_bounds()
    {
        let mut problems = Vec::new();
        let v0 = SubsampleInfoBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 10, 2, 1, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(v0.entries[0].subsamples[0], Subsample {
            size:                      10,
            priority:                  2,
            discardable:               true,
            codec_specific_parameters: 0
        });
        let v1 = SubsampleInfoBox::parse(&[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!((v1.entries[0].subsamples[0].size, v1.last_sample()), (65536, 3));
        assert!(problems.is_empty());

        assert!(SubsampleInfoBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 0, 10, 2, 1, 0, 0, 0, 0], &mut Vec::new()).is_err());
        assert!(SubsampleInfoBox::parse(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_payload_errors()
    {
        // Two entries: the second one's fields follow the first one's subsample
        let payload = [&[0, 0, 0, 0, 0, 0, 0, 2][..], &[0, 0, 0, 1, 0, 1, 0, 10, 2, 1, 0, 0, 0, 0], &[0, 0, 0, 1, 0, 0]].concat();
        assert_eq!(SubsampleInfoBox::parse(&payload, &mut Vec::new()).unwrap().entries.len(), 2);
        for len in 0..payload.len()
        {
            assert!(SubsampleInfoBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
    }

    #[test]
    fn test_display_lists_subsample_sizes()
    {
        let subs = SubsampleInfoBox::parse(&[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2, 0, 2, 0, 10, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&subs), "Version: 0\nFlags: 0x000001\nEntry Count: 1\n  [1] sample +2: 2 subsamples (10, 20 bytes)\n");
    }
}
