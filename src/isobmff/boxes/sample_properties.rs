use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, read_table, write_entries}
    }
};

/// Dependency flags of one sample, as `sdtp` and `trun` sample flags encode them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleDependency
{
    /// 0 unknown, 1 leading with dependency before the I-picture, 2 not leading, 3 leading without such dependency
    pub is_leading:     u8,
    /// 0 unknown, 1 depends on others (not an I-picture), 2 depends on no others (I-picture)
    pub depends_on:     u8,
    /// 0 unknown, 1 others depend on it, 2 disposable
    pub is_depended_on: u8,
    /// 0 unknown, 1 has redundant coding, 2 has none
    pub has_redundancy: u8
}

/// Independent and Disposable Samples Box (sdtp): one byte per sample; the count follows from the box size
#[derive(Debug, Clone)]
pub struct SampleDependencyBox
{
    pub version: u8,
    pub samples: Vec<SampleDependency>
}

impl SampleDependencyBox
{
    /// Parse sdtp (Independent and Disposable Samples) box
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "sdtp", &[0])?.version;
        let samples = reader
            .rest()
            .iter()
            .map(|&byte| SampleDependency { is_leading: byte >> 6, depends_on: (byte >> 4) & 3, is_depended_on: (byte >> 2) & 3, has_redundancy: byte & 3 })
            .collect();
        Ok(SampleDependencyBox { version, samples })
    }

    /// Returns the number of samples that depend on no others
    pub fn independent_count(&self) -> usize
    {
        self.samples.iter().filter(|sample| sample.depends_on == 2).count()
    }

    /// Returns the number of samples no others depend on
    pub fn disposable_count(&self) -> usize
    {
        self.samples.iter().filter(|sample| sample.is_depended_on == 2).count()
    }
}

impl fmt::Display for SampleDependencyBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Sample Count: {}", self.samples.len())?;
        writeln!(f, "Independent Samples: {}, Disposable Samples: {}", self.independent_count(), self.disposable_count())?;
        write_entries(f, &self.samples, |sample| {
            format!("leading {}, depends on {}, depended on {}, redundancy {}", sample.is_leading, sample.depends_on, sample.is_depended_on, sample.has_redundancy)
        })
    }
}

/// Degradation Priority Box (stdp): one 16-bit priority per sample; the count follows from the box size
#[derive(Debug, Clone)]
pub struct DegradationPriorityBox
{
    pub version:    u8,
    pub priorities: Vec<u16>
}

impl DegradationPriorityBox
{
    /// Parse stdp (Degradation Priority) box; an odd trailing byte is recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "stdp", &[0])?.version;
        let (pairs, rest) = reader.rest().as_chunks::<2>();
        if rest.is_empty() == false
        {
            problems.push("1 byte follows the last 16-bit priority".to_string());
        }
        Ok(DegradationPriorityBox { version, priorities: pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect() })
    }
}

impl fmt::Display for DegradationPriorityBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Sample Count: {}", self.priorities.len())?;
        write_entries(f, &self.priorities, |priority| format!("priority {}", priority))
    }
}

/// Padding Bits Box (padb): the number of padding bits at the end of each sample, packed in nibbles
#[derive(Debug, Clone)]
pub struct PaddingBitsBox
{
    pub version:      u8,
    pub padding_bits: Vec<u8>
}

impl PaddingBitsBox
{
    /// Parse padb (Padding Bits) box; set reserved bits and bytes after the table are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the packed table is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "padb", &[0])?.version;
        let sample_count = reader.u32()? as usize;
        let packed = reader.bytes(sample_count.div_ceil(2))?;
        check_no_trailing_bytes(&reader, problems);
        if packed.iter().any(|byte| byte & 0x88 != 0)
        {
            problems.push("reserved bits of the padding table are set".to_string());
        }
        let padding_bits = packed.iter().flat_map(|byte| [(byte >> 4) & 0x07, byte & 0x07]).take(sample_count).collect();
        Ok(PaddingBitsBox { version, padding_bits })
    }
}

impl fmt::Display for PaddingBitsBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Sample Count: {}", self.padding_bits.len())?;
        write_entries(f, &self.padding_bits, |bits| format!("{} padding bits", bits))
    }
}

/// Shadow Sync Sample Box (stsh): sync samples that can replace non-sync samples when seeking
#[derive(Debug, Clone)]
pub struct ShadowSyncSampleBox
{
    pub version: u8,
    /// Pairs of a shadowed sample number and the sync sample that can replace it
    pub entries: Vec<(u32, u32)>
}

impl ShadowSyncSampleBox
{
    /// Parse stsh (Shadow Sync Sample) box; bytes after the entries are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "stsh", &[0], |_| 8)?;
        let entries = records.map(|mut record| (record.u32(), record.u32())).collect();
        check_no_trailing_bytes(&reader, problems);
        Ok(ShadowSyncSampleBox { version: header.version, entries })
    }
}

impl fmt::Display for ShadowSyncSampleBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {}", self.entries.len())?;
        write_entries(f, &self.entries, |(shadowed, sync)| format!("sample {} can be replaced by sync sample {}", shadowed, sync))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_sdtp_and_stdp()
    {
        let mut problems = Vec::new();
        let sdtp = SampleDependencyBox::parse(&[0, 0, 0, 0, 0b1010_0000, 0b0001_1000, 0b0001_0100], &mut problems).unwrap();
        assert_eq!(sdtp.samples[0], SampleDependency { is_leading: 2, depends_on: 2, is_depended_on: 0, has_redundancy: 0 });
        assert_eq!((sdtp.samples.len(), sdtp.independent_count(), sdtp.disposable_count()), (3, 1, 1));

        assert_eq!(DegradationPriorityBox::parse(&[0, 0, 0, 0, 0, 1, 0, 2], &mut problems).unwrap().priorities, [1, 2]);
        assert!(problems.is_empty());
        DegradationPriorityBox::parse(&[0, 0, 0, 0, 0, 1, 0], &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn test_padb_and_stsh()
    {
        let mut problems = Vec::new();
        assert_eq!(PaddingBitsBox::parse(&[0, 0, 0, 0, 0, 0, 0, 3, 0x12, 0x70], &mut problems).unwrap().padding_bits, [1, 2, 7]);
        assert!(problems.is_empty());
        PaddingBitsBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0x80], &mut problems).unwrap();
        assert_eq!(problems, ["reserved bits of the padding table are set"]);
        assert!(PaddingBitsBox::parse(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0], &mut Vec::new()).is_err());

        let stsh = ShadowSyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 1], &mut Vec::new()).unwrap();
        assert_eq!(stsh.entries, [(5, 1)]);
        assert!(ShadowSyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 5, 0, 0, 0, 1], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_headers_error()
    {
        for len in 0..4
        {
            assert!(SampleDependencyBox::parse(&[0; 4][..len], &mut Vec::new()).is_err(), "sdtp length {}", len);
            assert!(DegradationPriorityBox::parse(&[0; 4][..len], &mut Vec::new()).is_err(), "stdp length {}", len);
        }
        let padb = [0, 0, 0, 0, 0, 0, 0, 1, 0x10];
        for len in 0..padb.len()
        {
            assert!(PaddingBitsBox::parse(&padb[..len], &mut Vec::new()).is_err(), "padb length {}", len);
        }
    }

    #[test]
    fn test_sdtp_display_counts_and_lists_samples()
    {
        let sdtp = SampleDependencyBox::parse(&[0, 0, 0, 0, 0b1010_0000, 0b0001_1001], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&sdtp),
            "Version: 0\nSample Count: 2\nIndependent Samples: 1, Disposable Samples: 1\n  [1] leading 2, depends on 2, depended on 0, redundancy 0\n  [2] leading \
             0, depends on 1, depended on 2, redundancy 1\n"
        );
    }

    #[test]
    fn test_stdp_padb_and_stsh_display()
    {
        let stdp = DegradationPriorityBox::parse(&[0, 0, 0, 0, 0, 1, 0, 2], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&stdp), "Version: 0\nSample Count: 2\n  [1] priority 1\n  [2] priority 2\n");
        let padb = PaddingBitsBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0x30], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&padb), "Version: 0\nSample Count: 1\n  [1] 3 padding bits\n");
        let stsh = ShadowSyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 1], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&stsh), "Version: 0\nEntry Count: 1\n  [1] sample 5 can be replaced by sync sample 1\n");
    }
}
