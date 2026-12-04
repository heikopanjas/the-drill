use std::fmt;

use crate::{
    Result,
    isobmff::table::{check_no_trailing_bytes, read_table, write_entries},
    record::Records
};

/// Run of consecutive samples that share one value: a duration in `stts`, a composition offset in `ctts`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleRun
{
    pub sample_count: u32,
    pub value:        i64
}

/// Returns the number of samples covered by `runs`
fn total_samples(runs: &[SampleRun]) -> u64
{
    runs.iter().map(|run| u64::from(run.sample_count)).sum()
}

/// Reads runs of a 32-bit sample count and a 32-bit value, which is signed when `signed` is true
fn read_runs(records: Records, signed: bool) -> Vec<SampleRun>
{
    records
        .map(|mut record| {
            let sample_count = record.u32();
            let raw = record.u32();
            let value = if signed == true
            {
                i64::from(raw as i32)
            }
            else
            {
                i64::from(raw)
            };
            SampleRun { sample_count, value }
        })
        .collect()
}

/// Time-to-Sample Box (stts): sample durations as runs
#[derive(Debug, Clone)]
pub struct TimeToSampleBox
{
    pub version: u8,
    pub entries: Vec<SampleRun>
}

impl TimeToSampleBox
{
    /// Parse stts (Time-to-Sample) box
    ///
    /// Bytes after the declared entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "stts", &[0], |_| 8)?;
        let entries = read_runs(records, false);
        check_no_trailing_bytes(&reader, problems);
        Ok(TimeToSampleBox { version: header.version, entries })
    }

    /// Returns the number of samples the table covers
    pub fn total_samples(&self) -> u64
    {
        total_samples(&self.entries)
    }

    /// Returns the sum of all sample durations in media timescale units
    pub fn total_duration(&self) -> u128
    {
        self.entries.iter().map(|run| u128::from(run.sample_count) * run.value as u128).sum()
    }
}

impl fmt::Display for TimeToSampleBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} time-to-sample entries", self.entries.len())?;
        writeln!(f, "Total Samples: {}", self.total_samples())?;
        writeln!(f, "Total Duration: {} units", self.total_duration())?;
        write_entries(f, &self.entries, |run| format!("{} samples x {} units", run.sample_count, run.value))
    }
}

/// Composition Time-to-Sample Box (ctts): composition offsets as runs, unsigned in version 0 and signed in version 1
#[derive(Debug, Clone)]
pub struct CompositionOffsetBox
{
    pub version: u8,
    pub entries: Vec<SampleRun>
}

impl CompositionOffsetBox
{
    /// Parse ctts (Composition Time-to-Sample) box
    ///
    /// Bytes after the declared entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "ctts", &[0, 1], |_| 8)?;
        let entries = read_runs(records, header.version == 1);
        check_no_trailing_bytes(&reader, problems);
        Ok(CompositionOffsetBox { version: header.version, entries })
    }

    /// Returns the number of samples the table covers
    pub fn total_samples(&self) -> u64
    {
        total_samples(&self.entries)
    }
}

impl fmt::Display for CompositionOffsetBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(
            f,
            "Version: {} ({} offsets)",
            self.version,
            if self.version == 1
            {
                "signed"
            }
            else
            {
                "unsigned"
            }
        )?;
        writeln!(f, "Entry Count: {} composition offset entries", self.entries.len())?;
        writeln!(f, "Total Samples: {}", self.total_samples())?;
        write_entries(f, &self.entries, |run| format!("{} samples with offset {} units", run.sample_count, run.value))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    /// Builds a table payload with the given version and (count, value) runs
    fn runs_payload(version: u8, runs: &[(u32, u32)]) -> Vec<u8>
    {
        let mut payload = vec![version, 0, 0, 0];
        payload.extend((runs.len() as u32).to_be_bytes());
        for &(count, value) in runs
        {
            payload.extend(count.to_be_bytes());
            payload.extend(value.to_be_bytes());
        }
        payload
    }

    #[test]
    fn test_stts_decodes_runs_and_totals()
    {
        let mut problems = Vec::new();
        let stts = TimeToSampleBox::parse(&runs_payload(0, &[(100, 1000), (1, 500)]), &mut problems).unwrap();
        assert_eq!(stts.entries, [SampleRun { sample_count: 100, value: 1000 }, SampleRun { sample_count: 1, value: 500 }]);
        assert_eq!((stts.total_samples(), stts.total_duration()), (101, 100_500));
        assert!(problems.is_empty());
    }

    #[test]
    fn test_stts_missing_records_error()
    {
        // Review probe stts-truncated: 123 declared entries without records used to succeed
        let mut payload = vec![0, 0, 0, 0];
        payload.extend(123u32.to_be_bytes());
        assert!(TimeToSampleBox::parse(&payload, &mut Vec::new()).is_err());

        let complete = runs_payload(0, &[(1, 1), (2, 2)]);
        for len in 0..complete.len()
        {
            assert!(TimeToSampleBox::parse(&complete[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
    }

    #[test]
    fn test_stts_trailing_bytes_and_version()
    {
        let mut problems = Vec::new();
        let mut payload = runs_payload(0, &[(1, 1)]);
        payload.push(0);
        TimeToSampleBox::parse(&payload, &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
        assert!(TimeToSampleBox::parse(&runs_payload(1, &[]), &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_ctts_offsets_are_signed_only_in_version_1()
    {
        let negative = (-2i32) as u32;
        let v0 = CompositionOffsetBox::parse(&runs_payload(0, &[(3, negative)]), &mut Vec::new()).unwrap();
        let v1 = CompositionOffsetBox::parse(&runs_payload(1, &[(3, negative)]), &mut Vec::new()).unwrap();
        assert_eq!(v0.entries[0].value, i64::from(u32::MAX - 1));
        assert_eq!(v1.entries[0].value, -2);
        assert_eq!(v1.total_samples(), 3);
        assert!(CompositionOffsetBox::parse(&runs_payload(2, &[]), &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_stts_display_shows_totals_and_runs()
    {
        let stts = TimeToSampleBox::parse(&runs_payload(0, &[(100, 1000), (1, 500)]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&stts),
            "Version: 0\nEntry Count: 2 time-to-sample entries\nTotal Samples: 101\nTotal Duration: 100500 units\n  [1] 100 samples x 1000 units\n  [2] 1 samples x \
             500 units\n"
        );
    }

    #[test]
    fn test_ctts_display_names_the_offset_signedness()
    {
        let v0 = CompositionOffsetBox::parse(&runs_payload(0, &[(3, 7)]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&v0),
            "Version: 0 (unsigned offsets)\nEntry Count: 1 composition offset entries\nTotal Samples: 3\n  [1] 3 samples with offset 7 units\n"
        );
        let v1 = CompositionOffsetBox::parse(&runs_payload(1, &[(3, (-2i32) as u32)]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&v1),
            "Version: 1 (signed offsets)\nEntry Count: 1 composition offset entries\nTotal Samples: 3\n  [1] 3 samples with offset -2 units\n"
        );
    }
}
