use std::fmt;

use crate::{
    Result,
    isobmff::table::{check_no_trailing_bytes, read_table, write_entries}
};

/// Sync Sample Box (stss): numbers of the random access samples, starting at 1
#[derive(Debug, Clone)]
pub struct SyncSampleBox
{
    pub version:        u8,
    pub sample_numbers: Vec<u32>
}

impl SyncSampleBox
{
    /// Parse stss (Sync Sample) box
    ///
    /// Sample numbers must start at 1 and strictly increase; violations and bytes after the table are recorded in
    /// `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "stss", &[0], |_| 4)?;
        let sample_numbers: Vec<u32> = records.map(|mut record| record.u32()).collect();
        check_no_trailing_bytes(&reader, problems);

        if sample_numbers.contains(&0) == true
        {
            problems.push("sample number 0 is invalid; samples are numbered from 1".to_string());
        }
        if sample_numbers.windows(2).any(|pair| pair[1] <= pair[0])
        {
            problems.push("sync sample numbers do not strictly increase".to_string());
        }

        Ok(SyncSampleBox { version: header.version, sample_numbers })
    }
}

impl fmt::Display for SyncSampleBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} sync samples", self.sample_numbers.len())?;
        write_entries(f, &self.sample_numbers, |number| format!("sample {}", number))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_sync_samples_and_ordering()
    {
        let mut problems = Vec::new();
        let stss = SyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 30], &mut problems).unwrap();
        assert_eq!(stss.sample_numbers, [1, 30]);
        assert!(problems.is_empty());

        SyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 5, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(problems.len(), 2);
        assert!(SyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_display_lists_sample_numbers()
    {
        let stss = SyncSampleBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 30], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&stss), "Version: 0\nEntry Count: 2 sync samples\n  [1] sample 1\n  [2] sample 30\n");
    }
}
