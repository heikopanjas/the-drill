use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, check_timescale, read_versioned_u64},
        table::{check_no_trailing_bytes, write_entries}
    }
};

/// One reference of a segment index: a subsegment of media, or another segment index
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentReference
{
    /// True if the reference points to another `sidx` box
    pub references_index:    bool,
    pub referenced_size:     u32,
    pub subsegment_duration: u32,
    pub starts_with_sap:     bool,
    pub sap_type:            u8,
    pub sap_delta_time:      u32
}

/// Segment Index Box (sidx)
#[derive(Debug, Clone)]
pub struct SegmentIndexBox
{
    pub version:                    u8,
    pub reference_id:               u32,
    pub timescale:                  u32,
    pub earliest_presentation_time: u64,
    /// Distance from the end of this box to the first referenced byte
    pub first_offset:               u64,
    pub references:                 Vec<SegmentReference>
}

impl SegmentIndexBox
{
    /// Parse sidx (Segment Index) box; times and the first offset are 32 bits in version 0 and 64 bits in version 1
    ///
    /// A zero timescale and bytes after the references are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared references do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "sidx", &[0, 1])?.version;
        let reference_id = reader.u32()?;
        let timescale = reader.u32()?;
        let earliest_presentation_time = read_versioned_u64(&mut reader, version)?;
        let first_offset = read_versioned_u64(&mut reader, version)?;
        reader.skip(2)?; // reserved
        let count = u16::from_be_bytes(reader.array()?);
        let references = reader
            .records(u32::from(count), 12)?
            .map(|mut record| {
                let size_field = record.u32();
                let subsegment_duration = record.u32();
                let sap_field = record.u32();
                SegmentReference {
                    references_index: size_field & 0x8000_0000 != 0,
                    referenced_size: size_field & 0x7FFF_FFFF,
                    subsegment_duration,
                    starts_with_sap: sap_field & 0x8000_0000 != 0,
                    sap_type: ((sap_field >> 28) & 0x7) as u8,
                    sap_delta_time: sap_field & 0x0FFF_FFFF
                }
            })
            .collect();
        check_no_trailing_bytes(&reader, problems);
        check_timescale(timescale, problems);

        Ok(SegmentIndexBox { version, reference_id, timescale, earliest_presentation_time, first_offset, references })
    }
}

impl fmt::Display for SegmentIndexBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Reference ID: {}", self.reference_id)?;
        writeln!(f, "Timescale: {} units/second", self.timescale)?;
        writeln!(f, "Earliest Presentation Time: {} units", self.earliest_presentation_time)?;
        writeln!(f, "First Offset: {}", self.first_offset)?;
        writeln!(f, "Reference Count: {}", self.references.len())?;
        write_entries(f, &self.references, |reference| {
            let target = if reference.references_index == true
            {
                "index"
            }
            else
            {
                "media"
            };
            let sap = if reference.starts_with_sap == true
            {
                format!("starts with SAP type {}", reference.sap_type)
            }
            else
            {
                "no SAP at start".to_string()
            };
            format!("{} {} bytes, duration {}, {}, SAP delta {}", target, reference.referenced_size, reference.subsegment_duration, sap, reference.sap_delta_time)
        })
    }
}

/// One byte range of a subsegment, assigned to a level
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubsegmentRange
{
    pub level: u8,
    pub size:  u32
}

/// Subsegment Index Box (ssix): the byte ranges of each subsegment
#[derive(Debug, Clone)]
pub struct SubsegmentIndexBox
{
    pub version:     u8,
    pub subsegments: Vec<Vec<SubsegmentRange>>
}

impl SubsegmentIndexBox
{
    /// Parse ssix (Subsegment Index) box: a range count and 4-byte ranges per subsegment
    ///
    /// # Errors
    ///
    /// Returns an error if the declared subsegments or ranges do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "ssix", &[0])?.version;
        let count = reader.u32()?;
        // Every subsegment has at least its 4-byte range count
        reader.check_records_fit(u64::from(count) * 4, count)?;

        let subsegments = (0..count)
            .map(|_| {
                let range_count = reader.u32()?;
                // Each range packs an 8-bit level and a 24-bit size
                let ranges = reader.records(range_count, 4)?.map(|mut record| {
                    let field = record.u32();
                    SubsegmentRange { level: (field >> 24) as u8, size: field & 0x00FF_FFFF }
                });
                Ok(ranges.collect())
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);

        Ok(SubsegmentIndexBox { version, subsegments })
    }
}

impl fmt::Display for SubsegmentIndexBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Subsegment Count: {}", self.subsegments.len())?;
        write_entries(f, &self.subsegments, |ranges| {
            let ranges: Vec<String> = ranges.iter().map(|range| format!("level {}: {} bytes", range.level, range.size)).collect();
            ranges.join(", ")
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a version 0 sidx payload with reference ID 1, timescale 1000, time 5, first offset 7 and the given references
    fn sidx_v0(references: &[[u32; 3]]) -> Vec<u8>
    {
        let mut payload = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0x03, 0xE8, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0];
        payload.extend((references.len() as u16).to_be_bytes());
        payload.extend(references.iter().flatten().flat_map(|value| value.to_be_bytes()));
        payload
    }

    #[test]
    fn test_sidx_references_and_versions()
    {
        let reference: Vec<u8> = [0x0000_1000u32, 90000, 0x9000_0000].iter().flat_map(|value| value.to_be_bytes()).collect();
        let v0 = [&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0x5F, 0x90, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1][..], &reference].concat();
        let mut problems = Vec::new();
        let sidx = SegmentIndexBox::parse(&v0, &mut problems).unwrap();
        assert_eq!((sidx.timescale, sidx.references.len()), (24464, 1));
        assert_eq!(sidx.references[0], SegmentReference {
            references_index:    false,
            referenced_size:     0x1000,
            subsegment_duration: 90000,
            starts_with_sap:     true,
            sap_type:            1,
            sap_delta_time:      0
        });
        assert!(problems.is_empty());

        let v1_header = [&[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1][..], &[0; 16], &[0, 0, 0, 2]].concat();
        assert!(SegmentIndexBox::parse(&[v1_header.clone(), reference.clone()].concat(), &mut Vec::new()).is_err());
        assert_eq!(SegmentIndexBox::parse(&[v1_header, reference.clone(), reference].concat(), &mut Vec::new()).unwrap().references.len(), 2);
    }

    #[test]
    fn test_ssix_ranges()
    {
        let payload = [&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2][..], &[0, 0, 0, 10, 1, 0, 0, 20]].concat();
        let ssix = SubsegmentIndexBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(ssix.subsegments, [vec![SubsegmentRange { level: 0, size: 10 }, SubsegmentRange { level: 1, size: 20 }]]);
        assert!(SubsegmentIndexBox::parse(&payload[..payload.len() - 1], &mut Vec::new()).is_err());
        assert!(SubsegmentIndexBox::parse(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_sidx_truncated_payload_errors()
    {
        let payload = sidx_v0(&[[1, 2, 3]]);
        for len in 0..payload.len()
        {
            assert!(SegmentIndexBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        assert_eq!(SegmentIndexBox::parse(&payload[..30], &mut Vec::new()).unwrap_err().to_string(), "1 entries need 12 bytes, but only 6 remain");
    }

    #[test]
    fn test_sidx_display_describes_references()
    {
        let sidx = SegmentIndexBox::parse(&sidx_v0(&[[0x8000_0040, 90, 0x0000_0003], [0x0000_1000, 30, 0xA000_0002]]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&sidx),
            "Version: 0\nReference ID: 1\nTimescale: 1000 units/second\nEarliest Presentation Time: 5 units\nFirst Offset: 7\nReference Count: 2\n  [1] index 64 \
             bytes, duration 90, no SAP at start, SAP delta 3\n  [2] media 4096 bytes, duration 30, starts with SAP type 2, SAP delta 2\n"
        );
    }

    #[test]
    fn test_ssix_truncated_payload_errors()
    {
        let payload = [&[0, 0, 0, 0, 0, 0, 0, 2][..], &[0, 0, 0, 1, 3, 0, 1, 0], &[0, 0, 0, 0]].concat();
        assert_eq!(SubsegmentIndexBox::parse(&payload, &mut Vec::new()).unwrap().subsegments, [vec![SubsegmentRange { level: 3, size: 256 }], vec![]]);
        for len in 0..payload.len()
        {
            assert!(SubsegmentIndexBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
    }

    #[test]
    fn test_ssix_display_lists_ranges_per_subsegment()
    {
        let payload = [&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2][..], &[0, 0, 0, 10, 1, 0, 0, 20]].concat();
        let ssix = SubsegmentIndexBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&ssix), "Version: 0\nSubsegment Count: 1\n  [1] level 0: 10 bytes, level 1: 20 bytes\n");
    }
}
