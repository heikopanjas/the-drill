//! Consistency checks across the sample table boxes of each track

use crate::{
    diagnostic::{DiagnosticKind, DissectReport, child_path},
    isobmff::{
        r#box::IsobmffBox,
        boxes::sample_group::FRAGMENT_LOCAL_INDEX_BASE,
        content::{
            ChunkOffsetBox, CompositionOffsetBox, DegradationPriorityBox, IsobmffContent, PaddingBitsBox, SampleDependencyBox, SampleDescriptionBox,
            SampleGroupDescriptionBox, SampleSizeBox, SampleToChunkBox, SampleToGroupBox, ShadowSyncSampleBox, SubsampleInfoBox, SyncSampleBox, TimeToSampleBox
        }
    }
};

/// Checks the decoded sample tables of every `stbl` box in `boxes` against each other and against the file length
///
/// Each check runs only when the tables it needs were decoded; findings are reported as malformed at the `stbl` path.
pub fn check_tracks(boxes: &[IsobmffBox], file_len: u64, report: &mut DissectReport)
{
    visit(boxes, "", file_len, report);
}

/// Checks that the track references of every track in the `moov` boxes of `boxes` name existing tracks
///
/// Findings are reported as malformed at the path of the reference box.
pub fn check_track_references(boxes: &[IsobmffBox], report: &mut DissectReport)
{
    for moov in boxes.iter().filter(|top| top.box_type == b"moov")
    {
        let traks: Vec<&IsobmffBox> = moov.children.iter().filter(|child| child.box_type == b"trak").collect();
        let track_ids: Vec<u32> = traks
            .iter()
            .filter_map(|trak| {
                trak.children.iter().find_map(|child| match &child.content
                {
                    | Some(IsobmffContent::TrackHeader(tkhd)) => Some(tkhd.track_id),
                    | _ => None
                })
            })
            .collect();
        let references = traks.iter().flat_map(|trak| trak.children.iter().filter(|child| child.box_type == b"tref")).flat_map(|tref| tref.children.iter());
        for reference in references
        {
            if let Some(IsobmffContent::TrackReference(tref)) = &reference.content &&
                let Some(missing) = tref.track_ids.iter().find(|id| track_ids.contains(id) == false)
            {
                let path = format!("moov/trak/tref/{}", reference.box_type);
                report.push(DiagnosticKind::Malformed, &path, reference.offset, format!("'{}' refers to track {}, which does not exist", reference.box_type, missing));
            }
        }
    }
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
    sync_samples:  Option<&'a SyncSampleBox>,
    /// Per-sample tables, sample groups and subsample information
    extras:        SampleExtras<'a>
}

/// Tables beyond the core sample tables, shared by sample tables and track fragments
#[derive(Default)]
pub struct SampleExtras<'a>
{
    pub dependencies: Option<&'a SampleDependencyBox>,
    pub priorities:   Option<&'a DegradationPriorityBox>,
    pub padding:      Option<&'a PaddingBitsBox>,
    pub shadow_syncs: Option<&'a ShadowSyncSampleBox>,
    pub subsamples:   Option<&'a SubsampleInfoBox>,
    pub groups:       Vec<&'a SampleToGroupBox>,
    pub descriptions: Vec<&'a SampleGroupDescriptionBox>
}

impl<'a> SampleExtras<'a>
{
    /// Records `content` if it is one of the extra tables
    pub fn collect(&mut self, content: &'a IsobmffContent)
    {
        match content
        {
            | IsobmffContent::SampleDependency(table) => self.dependencies = Some(table),
            | IsobmffContent::DegradationPriority(table) => self.priorities = Some(table),
            | IsobmffContent::PaddingBits(table) => self.padding = Some(table),
            | IsobmffContent::ShadowSyncSample(table) => self.shadow_syncs = Some(table),
            | IsobmffContent::SubsampleInfo(table) => self.subsamples = Some(table),
            | IsobmffContent::SampleToGroup(table) => self.groups.push(table),
            | IsobmffContent::SampleGroupDescription(table) => self.descriptions.push(table),
            | _ =>
            {}
        }
    }

    /// Returns the problems of these tables for `sample_count` samples
    ///
    /// Group indexes up to 0x10000 refer to `global` descriptions (the sample table's own in `stbl`, the track's in a
    /// fragment), and are not checked when those are unknown; a track fragment (`fragment`) refers to its own
    /// descriptions with indexes above 0x10000.
    pub fn problems(&self, sample_count: u64, global: Option<&[&SampleGroupDescriptionBox]>, fragment: bool) -> Vec<String>
    {
        let mut problems = Vec::new();
        let counted = [
            ("sdtp", self.dependencies.map(|table| table.samples.len())),
            ("stdp", self.priorities.map(|table| table.priorities.len())),
            ("padb", self.padding.map(|table| table.padding_bits.len()))
        ];
        for (name, count) in counted.into_iter().filter_map(|(name, count)| count.map(|count| (name, count as u64)))
        {
            if count != sample_count
            {
                problems.push(format!("{} describes {} samples, but there are {}", name, count, sample_count));
            }
        }
        if let Some(stsh) = self.shadow_syncs &&
            let Some(&(shadowed, sync)) = stsh.entries.iter().find(|(shadowed, sync)| u64::from(*shadowed) > sample_count || u64::from(*sync) > sample_count)
        {
            problems.push(format!("stsh pairs samples {} and {}, but there are only {} samples", shadowed, sync, sample_count));
        }
        if let Some(subs) = self.subsamples &&
            subs.last_sample() > sample_count
        {
            problems.push(format!("subs refers to sample {}, but there are only {} samples", subs.last_sample(), sample_count));
        }
        for sbgp in &self.groups
        {
            if sbgp.total_samples() > sample_count
            {
                problems.push(format!("sbgp '{}' covers {} samples, but there are only {}", sbgp.grouping_type, sbgp.total_samples(), sample_count));
            }
            let count_of = |descriptions: &[&SampleGroupDescriptionBox]| {
                descriptions.iter().find(|sgpd| sgpd.grouping_type == sbgp.grouping_type).map_or(0, |sgpd| sgpd.entry_count)
            };
            let (local, global) = (count_of(&self.descriptions), global.map(count_of));
            let invalid = sbgp.runs.iter().map(|run| run.group_description_index).find(|&index| match index
            {
                | 0 => false,
                | index if index > FRAGMENT_LOCAL_INDEX_BASE => fragment == false || index - FRAGMENT_LOCAL_INDEX_BASE > local,
                | index => global.is_some_and(|global| index > global)
            });
            if let Some(index) = invalid
            {
                problems.push(format!("sbgp '{}' refers to group description {}, which does not exist", sbgp.grouping_type, index));
            }
        }
        problems
    }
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
                | Some(content) => tables.extras.collect(content),
                | None =>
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
            for problem in self.extras.problems(sample_count, Some(&self.extras.descriptions), false)
            {
                malformed(problem);
            }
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
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        isobmff::fourcc::FourCc,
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

        // Children without decoded content, such as free space, are not tables
        let mut tables = consistent_tables();
        tables.push(isobmff_box(b"free", &[0; 4]));
        assert!(messages(&tables).is_empty(), "{:?}", messages(&tables));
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
    fn test_sample_groups_and_per_sample_tables_are_checked()
    {
        let sgpd = isobmff_box(b"sgpd", &full_box_payload(1, 0, &[&b"roll"[..], &[0, 0, 0, 2, 0, 0, 0, 1, 0xFF, 0xFF]].concat()));
        let sbgp = |count: u8, index: u8| isobmff_box(b"sbgp", &full_box_payload(0, 0, &[&b"roll"[..], &[0, 0, 0, 1, 0, 0, 0, count, 0, 0, 0, index]].concat()));
        let sdtp = |samples: usize| isobmff_box(b"sdtp", &full_box_payload(0, 0, &vec![0x10; samples]));

        let mut tables = consistent_tables();
        tables.extend([sgpd.clone(), sbgp(4, 1), sdtp(4)]);
        assert!(messages(&tables).is_empty(), "{:?}", messages(&tables));

        let mut tables = consistent_tables();
        tables.extend([sgpd, sbgp(5, 2), sdtp(3)]);
        assert_eq!(messages(&tables), [
            "stbl: sdtp describes 3 samples, but there are 4", "stbl: sbgp 'roll' covers 5 samples, but there are only 4",
            "stbl: sbgp 'roll' refers to group description 2, which does not exist"
        ]);
    }

    #[test]
    fn test_track_references_must_name_existing_tracks()
    {
        let trak = |id: u32, references: &[u8]| {
            let tkhd = isobmff_box(b"tkhd", &full_box_payload(0, 3, &crate::test_fixtures::tkhd_fields(id)));
            isobmff_box(b"trak", &[tkhd, references.to_vec()].concat())
        };
        let tref = |target: u32| isobmff_box(b"tref", &isobmff_box(b"chap", &target.to_be_bytes()));
        let file = |target: u32| [ftyp(), isobmff_box(b"moov", &[trak(1, &tref(target)), trak(2, &[])].concat())].concat();
        let messages = |bytes: Vec<u8>| -> Vec<String> {
            let dissection = dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL).unwrap();
            dissection.report.diagnostics().iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
        };
        assert!(messages(file(2)).is_empty(), "{:?}", messages(file(2)));
        assert_eq!(messages(file(7)), ["moov/trak/tref/chap: 'chap' refers to track 7, which does not exist"]);
    }

    #[test]
    fn test_chunk_offset_beyond_file_is_reported()
    {
        let findings = messages(&with(4, table(b"stco", 0, 2, &[0, 0x10_0000])));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].starts_with("stbl: chunk offset 0x00100000 lies beyond the end of the"), "{:?}", findings);
    }

    /// Returns `consistent_tables` followed by `extras`, without the `stts` when `with_durations` is false
    fn tables_with(with_durations: bool, extras: &[Vec<u8>]) -> Vec<Vec<u8>>
    {
        let mut tables = consistent_tables();
        if with_durations == false
        {
            tables.remove(1);
        }
        tables.extend_from_slice(extras);
        tables
    }

    /// Builds an `stdp` with `samples` priorities
    fn stdp(samples: usize) -> Vec<u8>
    {
        isobmff_box(b"stdp", &full_box_payload(0, 0, &vec![0; samples * 2]))
    }

    /// Builds a `padb` for `samples` samples
    fn padb(samples: u32) -> Vec<u8>
    {
        isobmff_box(b"padb", &full_box_payload(0, 0, &[&samples.to_be_bytes()[..], &vec![0; samples.div_ceil(2) as usize]].concat()))
    }

    /// Builds a version 0 `subs` with one entry for sample `sample_delta` and no subsamples
    fn subs(sample_delta: u32) -> Vec<u8>
    {
        isobmff_box(b"subs", &full_box_payload(0, 0, &[&[0, 0, 0, 1][..], &sample_delta.to_be_bytes(), &[0, 0]].concat()))
    }

    /// Builds an `sbgp` of type `roll` with one run of `count` samples in group `index`
    fn sbgp(count: u32, index: u32) -> Vec<u8>
    {
        isobmff_box(b"sbgp", &full_box_payload(0, 0, &[&b"roll"[..], &1u32.to_be_bytes(), &count.to_be_bytes(), &index.to_be_bytes()].concat()))
    }

    #[test]
    fn test_extra_tables_within_the_samples_have_no_findings()
    {
        let ctts = table(b"ctts", 0, 1, &[4, 0]);
        let tables = tables_with(true, &[ctts, stdp(4), padb(4), table(b"stsh", 0, 1, &[2, 1]), subs(4), sbgp(4, 0)]);
        assert!(messages(&tables).is_empty(), "{:?}", messages(&tables));
    }

    #[test]
    fn test_extra_tables_beyond_the_samples_are_reported()
    {
        let tables = tables_with(false, &[stdp(3), padb(5), table(b"stsh", 0, 2, &[2, 1, 3, 9]), subs(5), sbgp(4, 0x1_0001)]);
        assert_eq!(messages(&tables), [
            "stbl: stdp describes 3 samples, but there are 4", "stbl: padb describes 5 samples, but there are 4",
            "stbl: stsh pairs samples 3 and 9, but there are only 4 samples", "stbl: subs refers to sample 5, but there are only 4 samples",
            "stbl: sbgp 'roll' refers to group description 65537, which does not exist"
        ]);
        assert_eq!(messages(&tables_with(true, &[table(b"stsh", 0, 1, &[9, 1])])), ["stbl: stsh pairs samples 9 and 1, but there are only 4 samples"]);
    }

    #[test]
    fn test_undecoded_track_references_are_not_checked()
    {
        let mut tref = IsobmffBox::new(0, FourCc(*b"tref"), None, 16, 8);
        tref.children.push(IsobmffBox::new(8, FourCc(*b"chap"), None, 8, 8));
        let mut trak = IsobmffBox::new(0, FourCc(*b"trak"), None, 24, 8);
        trak.children.push(tref);
        let mut moov = IsobmffBox::new(0, FourCc(*b"moov"), None, 32, 8);
        moov.children.push(trak);

        let mut report = DissectReport::default();
        check_track_references(&[moov], &mut report);
        assert!(report.diagnostics().is_empty());
    }
}
