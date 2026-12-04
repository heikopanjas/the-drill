use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, SampleFlags, read_versioned_u64},
        table::{check_no_trailing_bytes, write_entries}
    },
    record::Record
};

/// Records a problem if flags outside `defined` are set
fn report_undefined_flags(box_type: &str, flags: u32, defined: u32, problems: &mut Vec<String>)
{
    if flags & !defined != 0
    {
        problems.push(format!("undefined {} flags 0x{:06X} are set", box_type, flags & !defined));
    }
}

/// Reads a 32-bit value only when `flag` is set in `flags`
fn read_if_flag(reader: &mut ByteReader, flags: u32, flag: u32) -> Result<Option<u32>>
{
    if flags & flag != 0
    {
        reader.u32().map(Some)
    }
    else
    {
        Ok(None)
    }
}

/// Reads a 32-bit field of a record only when `flag` is set in `flags`
fn record_field(record: &mut Record, flags: u32, flag: u32) -> Option<u32>
{
    (flags & flag != 0).then(|| record.u32())
}

/// Movie Fragment Header Box (mfhd)
#[derive(Debug, Clone)]
pub struct MovieFragmentHeaderBox
{
    pub version:         u8,
    pub sequence_number: u32
}

impl MovieFragmentHeaderBox
{
    /// Parse mfhd (Movie Fragment Header) box; sequence numbers start at 1, so 0 is recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "mfhd", &[0])?.version;
        let sequence_number = reader.u32()?;
        if sequence_number == 0
        {
            problems.push("sequence number 0 is invalid; fragments are numbered from 1".to_string());
        }
        Ok(MovieFragmentHeaderBox { version, sequence_number })
    }
}

impl fmt::Display for MovieFragmentHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Sequence Number: {}", self.sequence_number)
    }
}

/// tfhd flag: a 64-bit base data offset follows
const TFHD_BASE_DATA_OFFSET: u32 = 0x00_0001;
/// tfhd flag: a sample description index follows
const TFHD_SAMPLE_DESCRIPTION_INDEX: u32 = 0x00_0002;
/// tfhd flag: a default sample duration follows
const TFHD_DEFAULT_DURATION: u32 = 0x00_0008;
/// tfhd flag: a default sample size follows
const TFHD_DEFAULT_SIZE: u32 = 0x00_0010;
/// tfhd flag: default sample flags follow
const TFHD_DEFAULT_FLAGS: u32 = 0x00_0020;
/// tfhd flag: the fragment has no samples for this track's duration
const TFHD_DURATION_IS_EMPTY: u32 = 0x01_0000;
/// tfhd flag: offsets without a base data offset are relative to the enclosing `moof`
const TFHD_DEFAULT_BASE_IS_MOOF: u32 = 0x02_0000;

/// Track Fragment Header Box (tfhd): the track of a fragment and defaults that override `trex`
#[derive(Debug, Clone)]
pub struct TrackFragmentHeaderBox
{
    pub version:                  u8,
    pub flags:                    u32,
    pub track_id:                 u32,
    pub base_data_offset:         Option<u64>,
    pub sample_description_index: Option<u32>,
    pub default_sample_duration:  Option<u32>,
    pub default_sample_size:      Option<u32>,
    pub default_sample_flags:     Option<SampleFlags>
}

impl TrackFragmentHeaderBox
{
    /// Parse tfhd (Track Fragment Header) box; each optional field is present only when its flag is set
    ///
    /// Undefined flags and a zero track ID are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a field announced by the flags is missing, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "tfhd", &[0])?;
        let defined = TFHD_BASE_DATA_OFFSET |
            TFHD_SAMPLE_DESCRIPTION_INDEX |
            TFHD_DEFAULT_DURATION |
            TFHD_DEFAULT_SIZE |
            TFHD_DEFAULT_FLAGS |
            TFHD_DURATION_IS_EMPTY |
            TFHD_DEFAULT_BASE_IS_MOOF;
        report_undefined_flags("tfhd", flags, defined, problems);

        let track_id = reader.u32()?;
        let base_data_offset = if flags & TFHD_BASE_DATA_OFFSET != 0
        {
            Some(reader.u64()?)
        }
        else
        {
            None
        };
        let tfhd = TrackFragmentHeaderBox {
            version,
            flags,
            track_id,
            base_data_offset,
            sample_description_index: read_if_flag(&mut reader, flags, TFHD_SAMPLE_DESCRIPTION_INDEX)?,
            default_sample_duration: read_if_flag(&mut reader, flags, TFHD_DEFAULT_DURATION)?,
            default_sample_size: read_if_flag(&mut reader, flags, TFHD_DEFAULT_SIZE)?,
            default_sample_flags: read_if_flag(&mut reader, flags, TFHD_DEFAULT_FLAGS)?.map(SampleFlags)
        };
        check_no_trailing_bytes(&reader, problems);
        if track_id == 0
        {
            problems.push("track_ID is 0, which is not a valid track ID".to_string());
        }
        Ok(tfhd)
    }
}

impl fmt::Display for TrackFragmentHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        let mut notes = Vec::new();
        if self.flags & TFHD_DURATION_IS_EMPTY != 0
        {
            notes.push("duration is empty");
        }
        if self.flags & TFHD_DEFAULT_BASE_IS_MOOF != 0
        {
            notes.push("default base is moof");
        }
        if notes.is_empty() == true
        {
            writeln!(f, "Flags: 0x{:06X}", self.flags)?;
        }
        else
        {
            writeln!(f, "Flags: 0x{:06X} ({})", self.flags, notes.join(", "))?;
        }
        writeln!(f, "Track ID: {}", self.track_id)?;
        if let Some(offset) = self.base_data_offset
        {
            writeln!(f, "Base Data Offset: 0x{:08X}", offset)?;
        }
        if let Some(index) = self.sample_description_index
        {
            writeln!(f, "Sample Description Index: {}", index)?;
        }
        if let Some(duration) = self.default_sample_duration
        {
            writeln!(f, "Default Sample Duration: {} units", duration)?;
        }
        if let Some(size) = self.default_sample_size
        {
            writeln!(f, "Default Sample Size: {} bytes", size)?;
        }
        if let Some(flags) = self.default_sample_flags
        {
            writeln!(f, "Default Sample Flags: {}", flags)?;
        }
        Ok(())
    }
}

/// Track Fragment Base Media Decode Time Box (tfdt)
#[derive(Debug, Clone)]
pub struct TrackFragmentDecodeTimeBox
{
    pub version:                u8,
    /// Decode time of the fragment's first sample, in media timescale units
    pub base_media_decode_time: u64
}

impl TrackFragmentDecodeTimeBox
{
    /// Parse tfdt (Track Fragment Base Media Decode Time) box; the time is 32 bits in version 0 and 64 bits in version 1
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "tfdt", &[0, 1])?.version;
        Ok(TrackFragmentDecodeTimeBox { version, base_media_decode_time: read_versioned_u64(&mut reader, version)? })
    }
}

impl fmt::Display for TrackFragmentDecodeTimeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Base Media Decode Time: {} units", self.base_media_decode_time)
    }
}

/// trun flag: a signed data offset follows the sample count
const TRUN_DATA_OFFSET: u32 = 0x00_0001;
/// trun flag: flags for the first sample follow, overriding the default flags for it
const TRUN_FIRST_SAMPLE_FLAGS: u32 = 0x00_0004;
/// trun flag: every sample record has a duration
const TRUN_SAMPLE_DURATION: u32 = 0x00_0100;
/// trun flag: every sample record has a size
const TRUN_SAMPLE_SIZE: u32 = 0x00_0200;
/// trun flag: every sample record has flags
const TRUN_SAMPLE_FLAGS: u32 = 0x00_0400;
/// trun flag: every sample record has a composition time offset
const TRUN_COMPOSITION_OFFSET: u32 = 0x00_0800;

/// One sample of a track run; absent fields come from the `tfhd` or `trex` defaults
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackRunSample
{
    pub duration:           Option<u32>,
    pub size:               Option<u32>,
    pub flags:              Option<SampleFlags>,
    /// Composition time offset: unsigned in version 0, signed in version 1
    pub composition_offset: Option<i64>
}

/// Track Fragment Run Box (trun)
#[derive(Debug, Clone)]
pub struct TrackRunBox
{
    pub version:            u8,
    pub flags:              u32,
    /// Offset of the first sample's data from the base data offset
    pub data_offset:        Option<i32>,
    pub first_sample_flags: Option<SampleFlags>,
    pub sample_count:       u32,
    /// Per-sample records; empty when the flags announce no per-sample fields, because such records take no bytes and
    /// a count alone must not allocate one entry per sample
    pub samples:            Vec<TrackRunSample>
}

impl TrackRunBox
{
    /// Parse trun (Track Fragment Run) box; every sample record holds the fields its flags announce, in flag order
    ///
    /// Undefined flags, first-sample flags combined with per-sample flags (which the specification forbids) and bytes
    /// after the records are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared samples do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "trun", &[0, 1])?;
        let per_sample = [TRUN_SAMPLE_DURATION, TRUN_SAMPLE_SIZE, TRUN_SAMPLE_FLAGS, TRUN_COMPOSITION_OFFSET];
        report_undefined_flags("trun", flags, per_sample.iter().fold(TRUN_DATA_OFFSET | TRUN_FIRST_SAMPLE_FLAGS, |all, flag| all | flag), problems);

        let sample_count = reader.u32()?;
        let data_offset = read_if_flag(&mut reader, flags, TRUN_DATA_OFFSET)?.map(|offset| offset as i32);
        let first_sample_flags = read_if_flag(&mut reader, flags, TRUN_FIRST_SAMPLE_FLAGS)?.map(SampleFlags);
        let record_len = per_sample.iter().filter(|&&flag| flags & flag != 0).count() * 4;
        // Records without fields take no bytes: the count alone must not allocate one entry per sample
        let samples = if record_len == 0
        {
            Vec::new()
        }
        else
        {
            reader
                .records(sample_count, record_len)?
                .map(|mut record| TrackRunSample {
                    duration:           record_field(&mut record, flags, TRUN_SAMPLE_DURATION),
                    size:               record_field(&mut record, flags, TRUN_SAMPLE_SIZE),
                    flags:              record_field(&mut record, flags, TRUN_SAMPLE_FLAGS).map(SampleFlags),
                    composition_offset: record_field(&mut record, flags, TRUN_COMPOSITION_OFFSET).map(|offset| {
                        if version == 1
                        {
                            i64::from(offset as i32)
                        }
                        else
                        {
                            i64::from(offset)
                        }
                    })
                })
                .collect()
        };
        check_no_trailing_bytes(&reader, problems);
        if first_sample_flags.is_some() == true && flags & TRUN_SAMPLE_FLAGS != 0
        {
            problems.push("first-sample flags and per-sample flags must not both be present".to_string());
        }

        Ok(TrackRunBox { version, flags, data_offset, first_sample_flags, sample_count, samples })
    }

    /// Returns whether every sample record has a duration
    pub fn has_durations(&self) -> bool
    {
        self.flags & TRUN_SAMPLE_DURATION != 0
    }

    /// Returns whether every sample record has a size
    pub fn has_sizes(&self) -> bool
    {
        self.flags & TRUN_SAMPLE_SIZE != 0
    }

    /// Returns the sum of the per-sample durations, if the run has them
    pub fn total_duration(&self) -> Option<u64>
    {
        if self.has_durations() == true
        {
            self.samples.iter().map(|sample| sample.duration.map(u64::from)).sum()
        }
        else
        {
            None
        }
    }

    /// Returns the sum of the per-sample sizes, if the run has them
    pub fn total_size(&self) -> Option<u64>
    {
        if self.has_sizes() == true
        {
            self.samples.iter().map(|sample| sample.size.map(u64::from)).sum()
        }
        else
        {
            None
        }
    }

    /// Returns the size of sample `index`: its own size, or `default` when the records have no sizes
    pub fn size_of(&self, index: usize, default: Option<u32>) -> Option<u64>
    {
        if self.has_sizes() == true
        {
            self.samples.get(index).and_then(|sample| sample.size).map(u64::from)
        }
        else
        {
            default.map(u64::from)
        }
    }

    /// Returns the total size of the samples, using `default` when the records have no sizes
    pub fn data_len(&self, default: Option<u32>) -> Option<u64>
    {
        if self.has_sizes() == true
        {
            self.total_size()
        }
        else
        {
            default.map(|size| u64::from(size) * u64::from(self.sample_count))
        }
    }
}

impl fmt::Display for TrackRunBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Sample Count: {}", self.sample_count)?;
        if self.samples.is_empty() == true && self.sample_count > 0
        {
            writeln!(f, "Per-Sample Fields: none; every sample uses the defaults")?;
        }
        if let Some(offset) = self.data_offset
        {
            writeln!(f, "Data Offset: {}", offset)?;
        }
        if let Some(flags) = self.first_sample_flags
        {
            writeln!(f, "First Sample Flags: {}", flags)?;
        }
        if let Some(duration) = self.total_duration()
        {
            writeln!(f, "Total Duration: {} units", duration)?;
        }
        if let Some(size) = self.total_size()
        {
            writeln!(f, "Total Size: {} bytes", size)?;
        }
        write_entries(f, &self.samples, |sample| {
            let mut fields = Vec::new();
            if let Some(duration) = sample.duration
            {
                fields.push(format!("duration {}", duration));
            }
            if let Some(size) = sample.size
            {
                fields.push(format!("size {}", size));
            }
            if let Some(flags) = sample.flags
            {
                fields.push(format!("flags 0x{:08X}", flags.0));
            }
            if let Some(offset) = sample.composition_offset
            {
                fields.push(format!("composition offset {}", offset));
            }
            // Records exist only when the flags announce at least one field
            fields.join(", ")
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a FullBox payload from version, flags and 32-bit fields
    fn payload(version: u8, flags: u32, fields: &[u32]) -> Vec<u8>
    {
        [vec![version], flags.to_be_bytes()[1..].to_vec(), fields.iter().flat_map(|value| value.to_be_bytes()).collect()].concat()
    }

    #[test]
    fn test_mfhd_sequence_number()
    {
        let mut problems = Vec::new();
        assert_eq!(MovieFragmentHeaderBox::parse(&payload(0, 0, &[7]), &mut problems).unwrap().sequence_number, 7);
        MovieFragmentHeaderBox::parse(&payload(0, 0, &[0]), &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn test_tfhd_optional_fields_follow_flags()
    {
        let mut problems = Vec::new();
        let minimal = TrackFragmentHeaderBox::parse(&payload(0, TFHD_DEFAULT_BASE_IS_MOOF, &[1]), &mut problems).unwrap();
        assert_eq!((minimal.track_id, minimal.base_data_offset, minimal.default_sample_duration), (1, None, None));

        let flags = TFHD_BASE_DATA_OFFSET | TFHD_SAMPLE_DESCRIPTION_INDEX | TFHD_DEFAULT_DURATION | TFHD_DEFAULT_SIZE | TFHD_DEFAULT_FLAGS;
        let full = TrackFragmentHeaderBox::parse(&payload(0, flags, &[2, 0, 0x1000, 1, 512, 300, 0x0101_0000]), &mut problems).unwrap();
        assert_eq!(
            (full.base_data_offset, full.sample_description_index, full.default_sample_duration, full.default_sample_size),
            (Some(0x1000), Some(1), Some(512), Some(300))
        );
        assert!(full.default_sample_flags.unwrap().is_non_sync());
        assert!(problems.is_empty());

        assert!(TrackFragmentHeaderBox::parse(&payload(0, TFHD_DEFAULT_SIZE, &[1]), &mut Vec::new()).is_err());
        TrackFragmentHeaderBox::parse(&payload(0, 0x80, &[1]), &mut problems).unwrap();
        assert_eq!(problems, ["undefined tfhd flags 0x000080 are set"]);
    }

    #[test]
    fn test_tfdt_versions()
    {
        assert_eq!(TrackFragmentDecodeTimeBox::parse(&payload(0, 0, &[90000]), &mut Vec::new()).unwrap().base_media_decode_time, 90000);
        assert_eq!(TrackFragmentDecodeTimeBox::parse(&payload(1, 0, &[1, 0]), &mut Vec::new()).unwrap().base_media_decode_time, 1 << 32);
    }

    #[test]
    fn test_trun_records_and_signed_offsets()
    {
        let flags = TRUN_DATA_OFFSET | TRUN_SAMPLE_DURATION | TRUN_SAMPLE_SIZE | TRUN_COMPOSITION_OFFSET;
        let fields = [2, (-8i32) as u32, 512, 100, (-512i32) as u32, 512, 200, 1024];
        let mut problems = Vec::new();

        let v1 = TrackRunBox::parse(&payload(1, flags, &fields), &mut problems).unwrap();
        assert_eq!(v1.data_offset, Some(-8));
        assert_eq!(v1.samples[0], TrackRunSample {
            duration:           Some(512),
            size:               Some(100),
            flags:              None,
            composition_offset: Some(-512)
        });
        assert_eq!((v1.total_duration(), v1.total_size()), (Some(1024), Some(300)));

        let v0 = TrackRunBox::parse(&payload(0, flags, &fields), &mut problems).unwrap();
        assert_eq!(v0.samples[0].composition_offset, Some(i64::from(u32::MAX - 511)));
        assert!(problems.is_empty());
    }

    #[test]
    fn test_trun_counts_and_conflicting_flags()
    {
        assert!(TrackRunBox::parse(&payload(0, TRUN_SAMPLE_SIZE, &[3, 1, 2]), &mut Vec::new()).is_err());
        assert!(TrackRunBox::parse(&payload(0, TRUN_SAMPLE_SIZE, &[u32::MAX]), &mut Vec::new()).is_err());

        let mut problems = Vec::new();
        let no_records = TrackRunBox::parse(&payload(0, 0, &[1000]), &mut problems).unwrap();
        assert_eq!((no_records.sample_count, no_records.samples.len(), no_records.total_duration()), (1000, 0, None));
        // A count without per-sample fields allocates nothing, however large it is
        let huge = TrackRunBox::parse(&payload(0, 0, &[u32::MAX]), &mut problems).unwrap();
        assert_eq!((huge.sample_count, huge.samples.len(), huge.data_len(Some(2))), (u32::MAX, 0, Some(2 * u64::from(u32::MAX))));

        TrackRunBox::parse(&payload(0, TRUN_FIRST_SAMPLE_FLAGS | TRUN_SAMPLE_FLAGS, &[1, 0, 0]), &mut problems).unwrap();
        assert_eq!(problems, ["first-sample flags and per-sample flags must not both be present"]);
    }

    #[test]
    fn test_truncated_fixed_fields_error()
    {
        // Each decoder with a payload whose every field is present
        type Decode = fn(&[u8], &mut Vec<String>) -> Result<()>;
        let cases: [(Decode, Vec<u8>); 4] = [
            (|data, problems| MovieFragmentHeaderBox::parse(data, problems).map(drop), payload(0, 0, &[1])),
            (
                |data, problems| TrackFragmentHeaderBox::parse(data, problems).map(drop),
                payload(0, TFHD_BASE_DATA_OFFSET | TFHD_SAMPLE_DESCRIPTION_INDEX | TFHD_DEFAULT_DURATION | TFHD_DEFAULT_SIZE | TFHD_DEFAULT_FLAGS, &[
                    1, 0, 2, 3, 4, 5, 6
                ])
            ),
            (|data, problems| TrackFragmentDecodeTimeBox::parse(data, problems).map(drop), payload(1, 0, &[1, 0])),
            (
                |data, problems| TrackRunBox::parse(data, problems).map(drop),
                payload(0, TRUN_DATA_OFFSET | TRUN_FIRST_SAMPLE_FLAGS | TRUN_SAMPLE_SIZE, &[1, 8, 0, 100])
            )
        ];
        for (parse, payload) in cases
        {
            assert!(parse(&payload, &mut Vec::new()).is_ok());
            for len in 0..payload.len()
            {
                assert!(parse(&payload[..len], &mut Vec::new()).is_err(), "{:?} length {}", payload, len);
            }
        }
    }

    #[test]
    fn test_mfhd_and_tfdt_display()
    {
        let mfhd = MovieFragmentHeaderBox::parse(&payload(0, 0, &[7]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&mfhd), "Version: 0\nSequence Number: 7\n");
        let tfdt = TrackFragmentDecodeTimeBox::parse(&payload(1, 0, &[1, 0]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&tfdt), "Version: 1\nBase Media Decode Time: 4294967296 units\n");
    }

    #[test]
    fn test_tfhd_zero_track_id_is_reported()
    {
        let mut problems = Vec::new();
        TrackFragmentHeaderBox::parse(&payload(0, 0, &[0]), &mut problems).unwrap();
        assert_eq!(problems, ["track_ID is 0, which is not a valid track ID"]);
    }

    #[test]
    fn test_tfhd_display_shows_flags_and_present_fields()
    {
        let minimal = TrackFragmentHeaderBox::parse(&payload(0, 0, &[1]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&minimal), "Version: 0\nFlags: 0x000000\nTrack ID: 1\n");

        let flags = TFHD_BASE_DATA_OFFSET |
            TFHD_SAMPLE_DESCRIPTION_INDEX |
            TFHD_DEFAULT_DURATION |
            TFHD_DEFAULT_SIZE |
            TFHD_DEFAULT_FLAGS |
            TFHD_DURATION_IS_EMPTY |
            TFHD_DEFAULT_BASE_IS_MOOF;
        let full = TrackFragmentHeaderBox::parse(&payload(0, flags, &[2, 0, 0x1000, 1, 512, 300, 0x0101_0000]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&full),
            "Version: 0\nFlags: 0x03003B (duration is empty, default base is moof)\nTrack ID: 2\nBase Data Offset: 0x00001000\nSample Description Index: 1\nDefault \
             Sample Duration: 512 units\nDefault Sample Size: 300 bytes\nDefault Sample Flags: 0x01010000 (leading 0, depends on 1, depended on 0, redundancy 0, \
             padding 0, non-sync, priority 0)\n"
        );
        let empty = TrackFragmentHeaderBox::parse(&payload(0, TFHD_DURATION_IS_EMPTY, &[3]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&empty), "Version: 0\nFlags: 0x010000 (duration is empty)\nTrack ID: 3\n");
    }

    #[test]
    fn test_trun_sizes_per_sample_or_default()
    {
        let sized = TrackRunBox::parse(&payload(0, TRUN_SAMPLE_SIZE, &[2, 100, 200]), &mut Vec::new()).unwrap();
        assert_eq!((sized.size_of(1, Some(7)), sized.size_of(2, Some(7)), sized.data_len(Some(7))), (Some(200), None, Some(300)));
        let unsized_run = TrackRunBox::parse(&payload(0, TRUN_SAMPLE_DURATION, &[2, 10, 20]), &mut Vec::new()).unwrap();
        assert_eq!((unsized_run.size_of(1, Some(7)), unsized_run.data_len(Some(7)), unsized_run.total_size()), (Some(7), Some(14), None));
    }

    #[test]
    fn test_trun_display_shows_totals_and_records()
    {
        let flags = TRUN_DATA_OFFSET | TRUN_SAMPLE_DURATION | TRUN_SAMPLE_SIZE | TRUN_COMPOSITION_OFFSET;
        let run = TrackRunBox::parse(&payload(1, flags, &[1, (-8i32) as u32, 512, 100, (-512i32) as u32]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&run),
            "Version: 1\nSample Count: 1\nData Offset: -8\nTotal Duration: 512 units\nTotal Size: 100 bytes\n  [1] duration 512, size 100, composition offset -512\n"
        );

        let flagged = TrackRunBox::parse(&payload(0, TRUN_FIRST_SAMPLE_FLAGS | TRUN_SAMPLE_FLAGS, &[1, 0x0200_0000, 0x0101_0000]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&flagged),
            "Version: 0\nSample Count: 1\nFirst Sample Flags: 0x02000000 (leading 0, depends on 2, depended on 0, redundancy 0, padding 0, sync, priority 0)\n  [1] \
             flags 0x01010000\n"
        );

        let defaults = TrackRunBox::parse(&payload(0, 0, &[3]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&defaults), "Version: 0\nSample Count: 3\nPer-Sample Fields: none; every sample uses the defaults\n");
        let empty = TrackRunBox::parse(&payload(0, 0, &[0]), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&empty), "Version: 0\nSample Count: 0\n");
    }
}
