//! Consistency checks across the sample table boxes of each track

use crate::{
    diagnostic::{DiagnosticKind, DissectReport, child_path},
    isobmff::{
        r#box::IsobmffBox,
        content::{ChunkOffsetBox, CompositionOffsetBox, IsobmffContent, SampleDescriptionBox, SampleSizeBox, SampleToChunkBox, SyncSampleBox, TimeToSampleBox}
    }
};

/// Checks the decoded sample tables of every `stbl` box in `boxes` against each other and against the file length
///
/// Each check runs only when the tables it needs were decoded; findings are reported as malformed at the `stbl` path.
pub fn check_tracks(boxes: &[IsobmffBox], file_len: u64, report: &mut DissectReport)
{
    visit(boxes, "", file_len, report);
}

/// Checks every `stbl` box among `boxes` and their descendants
fn visit(boxes: &[IsobmffBox], parent_path: &str, file_len: u64, report: &mut DissectReport)
{
    for isobmff_box in boxes
    {
        let path = child_path(parent_path, &isobmff_box.box_type.to_string());
        if isobmff_box.box_type == b"stbl"
        {
            SampleTables::of(isobmff_box).check(&path, isobmff_box.offset, file_len, report);
        }
        visit(&isobmff_box.children, &path, file_len, report);
    }
}

/// Decoded tables of one `stbl` box
#[derive(Default)]
struct SampleTables<'a>
{
    descriptions:  Option<&'a SampleDescriptionBox>,
    durations:     Option<&'a TimeToSampleBox>,
    composition:   Option<&'a CompositionOffsetBox>,
    chunks:        Option<&'a SampleToChunkBox>,
    sizes:         Option<&'a SampleSizeBox>,
    chunk_offsets: Option<&'a ChunkOffsetBox>,
    sync_samples:  Option<&'a SyncSampleBox>
}

impl<'a> SampleTables<'a>
{
    /// Collects the decoded tables among the children of `stbl`
    fn of(stbl: &'a IsobmffBox) -> Self
    {
        let mut tables = SampleTables::default();
        for child in &stbl.children
        {
            match &child.content
            {
                | Some(IsobmffContent::SampleDescription(table)) => tables.descriptions = Some(table),
                | Some(IsobmffContent::TimeToSample(table)) => tables.durations = Some(table),
                | Some(IsobmffContent::CompositionOffset(table)) => tables.composition = Some(table),
                | Some(IsobmffContent::SampleToChunk(table)) => tables.chunks = Some(table),
                | Some(IsobmffContent::SampleSize(table)) => tables.sizes = Some(table),
                | Some(IsobmffContent::ChunkOffset(table)) => tables.chunk_offsets = Some(table),
                | Some(IsobmffContent::SyncSample(table)) => tables.sync_samples = Some(table),
                | _ =>
                {}
            }
        }
        tables
    }

    /// Reports every inconsistency between the tables at `path`
    fn check(&self, path: &str, offset: u64, file_len: u64, report: &mut DissectReport)
    {
        let mut malformed = |message: String| report.push(DiagnosticKind::Malformed, path, offset, message);

        if let Some(sizes) = self.sizes
        {
            let sample_count = u64::from(sizes.sample_count);
            if let Some(durations) = self.durations &&
                durations.total_samples() != sample_count
            {
                malformed(format!("stts covers {} samples, but the sample size table declares {}", durations.total_samples(), sample_count));
            }
            if let Some(composition) = self.composition &&
                composition.total_samples() != sample_count
            {
                malformed(format!("ctts covers {} samples, but the sample size table declares {}", composition.total_samples(), sample_count));
            }
            if let Some(sync_samples) = self.sync_samples &&
                let Some(&number) = sync_samples.sample_numbers.iter().find(|&&number| u64::from(number) > sample_count)
            {
                malformed(format!("stss lists sample {}, but the track has only {} samples", number, sample_count));
            }
            if let (Some(chunks), Some(chunk_offsets)) = (self.chunks, self.chunk_offsets)
            {
                let chunk_count = chunk_offsets.offsets.len() as u64;
                if let Some(entry) = chunks.entries.iter().find(|entry| u64::from(entry.first_chunk) > chunk_count)
                {
                    malformed(format!("stsc refers to chunk {}, but only {} chunk offsets exist", entry.first_chunk, chunk_count));
                }
                else if chunks.samples_in_chunks(chunk_count) != sample_count
                {
                    let assigned = chunks.samples_in_chunks(chunk_count);
                    malformed(format!("stsc assigns {} samples to {} chunks, but the sample size table declares {}", assigned, chunk_count, sample_count));
                }
            }
        }

        if let Some(chunk_offsets) = self.chunk_offsets &&
            let Some(&chunk_offset) = chunk_offsets.offsets.iter().find(|&&chunk_offset| chunk_offset >= file_len)
        {
            malformed(format!("chunk offset 0x{:08X} lies beyond the end of the {}-byte file", chunk_offset, file_len));
        }
        if let (Some(chunks), Some(descriptions)) = (self.chunks, self.descriptions) &&
            let Some(entry) = chunks.entries.iter().find(|entry| entry.sample_description_index > descriptions.entry_count)
        {
            malformed(format!("stsc refers to sample description {}, but stsd holds {}", entry.sample_description_index, descriptions.entry_count));
        }
    }
}

#[cfg(test)]
mod tests
{
    use std::io::Cursor;

    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        test_fixtures::{ftyp, full_box_payload, isobmff_box, visual_sample_entry}
    };

    /// Builds a table box payload: FullBox header, entry count and 32-bit fields
    fn table(box_type: &[u8; 4], version: u8, count: u32, fields: &[u32]) -> Vec<u8>
    {
        let body: Vec<u8> = [count].iter().chain(fields).flat_map(|value| value.to_be_bytes()).collect();
        isobmff_box(box_type, &full_box_payload(version, 0, &body))
    }

    /// Builds a consistent table set: one sample description, 4 samples in 2 chunks of 2, each 10 bytes
    fn consistent_tables() -> Vec<Vec<u8>>
    {
        let stsd_entries = [&1u32.to_be_bytes()[..], &visual_sample_entry(b"avc1", &[])].concat();
        vec![
            isobmff_box(b"stsd", &full_box_payload(0, 0, &stsd_entries)),
            table(b"stts", 0, 1, &[4, 1000]),
            table(b"stsc", 0, 1, &[1, 2, 1]),
            isobmff_box(b"stsz", &full_box_payload(0, 0, &[0, 0, 0, 10, 0, 0, 0, 4])),
            table(b"stco", 0, 2, &[0, 8]),
            table(b"stss", 0, 1, &[1]),
        ]
    }

    /// Dissects an `stbl` holding `tables` and returns the diagnostic messages
    fn messages(tables: &[Vec<u8>]) -> Vec<String>
    {
        let bytes = [ftyp(), isobmff_box(b"stbl", &tables.concat())].concat();
        let dissection = dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL).unwrap();
        dissection.report.diagnostics().iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
    }

    /// Returns `consistent_tables` with the table at `index` replaced
    fn with(index: usize, replacement: Vec<u8>) -> Vec<Vec<u8>>
    {
        let mut tables = consistent_tables();
        tables[index] = replacement;
        tables
    }

    #[test]
    fn test_consistent_tables_have_no_findings()
    {
        assert!(messages(&consistent_tables()).is_empty(), "{:?}", messages(&consistent_tables()));
    }

    #[test]
    fn test_sample_count_mismatches_are_reported()
    {
        assert_eq!(messages(&with(1, table(b"stts", 0, 1, &[5, 1000]))), ["stbl: stts covers 5 samples, but the sample size table declares 4"]);

        let mut tables = consistent_tables();
        tables.push(table(b"ctts", 0, 1, &[3, 0]));
        assert_eq!(messages(&tables), ["stbl: ctts covers 3 samples, but the sample size table declares 4"]);

        assert_eq!(messages(&with(5, table(b"stss", 0, 1, &[9]))), ["stbl: stss lists sample 9, but the track has only 4 samples"]);
    }

    #[test]
    fn test_chunk_mapping_mismatches_are_reported()
    {
        assert_eq!(messages(&with(2, table(b"stsc", 0, 1, &[1, 3, 1]))), ["stbl: stsc assigns 6 samples to 2 chunks, but the sample size table declares 4"]);
        assert_eq!(messages(&with(2, table(b"stsc", 0, 2, &[1, 2, 1, 5, 2, 1]))), ["stbl: stsc refers to chunk 5, but only 2 chunk offsets exist"]);
        assert_eq!(messages(&with(2, table(b"stsc", 0, 1, &[1, 2, 2]))), ["stbl: stsc refers to sample description 2, but stsd holds 1"]);
    }

    #[test]
    fn test_chunk_offset_beyond_file_is_reported()
    {
        let findings = messages(&with(4, table(b"stco", 0, 2, &[0, 0x10_0000])));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].starts_with("stbl: chunk offset 0x00100000 lies beyond the end of the"), "{:?}", findings);
    }
}
