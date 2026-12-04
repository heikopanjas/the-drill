use std::fmt;

use crate::{
    Result,
    isobmff::table::{check_no_trailing_bytes, read_table, write_entries}
};

/// One sample-to-chunk entry: from `first_chunk` on, every chunk holds `samples_per_chunk` samples
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleToChunkEntry
{
    pub first_chunk:              u32,
    pub samples_per_chunk:        u32,
    pub sample_description_index: u32
}

/// Sample-to-Chunk Box (stsc)
#[derive(Debug, Clone)]
pub struct SampleToChunkBox
{
    pub version: u8,
    pub entries: Vec<SampleToChunkEntry>
}

impl SampleToChunkBox
{
    /// Parse stsc (Sample-to-Chunk) box
    ///
    /// The first entry must start at chunk 1, first chunks must increase, and sample description indexes start at 1;
    /// violations and bytes after the entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "stsc", &[0], |_| 12)?;
        let entries: Vec<SampleToChunkEntry> = records
            .map(|mut record| SampleToChunkEntry {
                first_chunk:              record.u32(),
                samples_per_chunk:        record.u32(),
                sample_description_index: record.u32()
            })
            .collect();
        check_no_trailing_bytes(&reader, problems);

        if entries.first().is_some_and(|entry| entry.first_chunk != 1)
        {
            problems.push(format!("the first entry starts at chunk {} instead of 1", entries[0].first_chunk));
        }
        if let Some(index) = entries.windows(2).position(|pair| pair[1].first_chunk <= pair[0].first_chunk)
        {
            problems.push(format!("first chunks do not increase at entry {}", index + 2));
        }
        if entries.iter().any(|entry| entry.sample_description_index == 0)
        {
            problems.push("sample description index 0 is invalid; indexes start at 1".to_string());
        }

        Ok(SampleToChunkBox { version: header.version, entries })
    }

    /// Returns the number of samples the table assigns to `chunk_count` chunks
    pub fn samples_in_chunks(&self, chunk_count: u64) -> u64
    {
        self.entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                // Each entry applies until the next entry's first chunk, the last one until the final chunk
                let end = self.entries.get(index + 1).map_or(chunk_count + 1, |next| u64::from(next.first_chunk));
                end.saturating_sub(u64::from(entry.first_chunk)) * u64::from(entry.samples_per_chunk)
            })
            .sum()
    }
}

impl fmt::Display for SampleToChunkBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} sample-to-chunk entries", self.entries.len())?;
        write_entries(f, &self.entries, |entry| {
            format!("from chunk {}: {} samples per chunk, description {}", entry.first_chunk, entry.samples_per_chunk, entry.sample_description_index)
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds an stsc payload from (first chunk, samples per chunk, description index) entries
    fn stsc_payload(entries: &[(u32, u32, u32)]) -> Vec<u8>
    {
        let mut payload = vec![0, 0, 0, 0];
        payload.extend((entries.len() as u32).to_be_bytes());
        for &(first, samples, index) in entries
        {
            payload.extend([first.to_be_bytes(), samples.to_be_bytes(), index.to_be_bytes()].concat());
        }
        payload
    }

    #[test]
    fn test_decodes_entries_and_counts_samples()
    {
        let mut problems = Vec::new();
        let stsc = SampleToChunkBox::parse(&stsc_payload(&[(1, 10, 1), (3, 5, 1)]), &mut problems).unwrap();
        assert!(problems.is_empty());
        // Chunks 1-2 hold 10 samples each, chunks 3-4 hold 5 each
        assert_eq!(stsc.samples_in_chunks(4), 30);
        assert_eq!(stsc.samples_in_chunks(2), 20);
    }

    #[test]
    fn test_reports_invalid_ordering_and_indexes()
    {
        let mut problems = Vec::new();
        SampleToChunkBox::parse(&stsc_payload(&[(2, 1, 0), (2, 1, 1)]), &mut problems).unwrap();
        assert_eq!(problems.len(), 3);
    }

    #[test]
    fn test_truncated_entries_error()
    {
        let payload = stsc_payload(&[(1, 1, 1)]);
        for len in 0..payload.len()
        {
            assert!(SampleToChunkBox::parse(&payload[..len], &mut Vec::new()).is_err());
        }
    }

    #[test]
    fn test_display_lists_entries()
    {
        let stsc = SampleToChunkBox::parse(&stsc_payload(&[(1, 10, 1)]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&stsc), "Version: 0\nEntry Count: 1 sample-to-chunk entries\n  [1] from chunk 1: 10 samples per chunk, description 1\n");
    }
}
