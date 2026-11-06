//! Consistency checks across movie fragments and the boxes that describe them

use crate::{
    diagnostic::{DiagnosticKind, DissectReport, child_path},
    isobmff::{
        r#box::IsobmffBox,
        content::{IsobmffContent, TrackExtendsBox, TrackFragmentHeaderBox, TrackRunBox}
    }
};

/// tfhd flag: offsets without a base data offset are relative to the enclosing `moof`
const DEFAULT_BASE_IS_MOOF: u32 = 0x02_0000;

/// Checks the top-level movie fragments in `boxes` against the movie's `trex` defaults, each other and the file length
///
/// Sample durations and sizes a `trun` leaves out must come from its `tfhd` or, when the file has a `moov`, from the
/// track's `trex`; a media segment without `moov` cannot be checked against `trex`. Fragment sequence numbers must
/// increase, the `mfro` size must match its `mfra`, and sample data must lie within the file. Findings are reported as
/// malformed at the path of the box concerned.
pub fn check_fragments(boxes: &[IsobmffBox], file_len: u64, report: &mut DissectReport)
{
    let moov = boxes.iter().find(|isobmff_box| isobmff_box.box_type == b"moov");
    let track_defaults: Option<Vec<&TrackExtendsBox>> = moov.map(|moov| {
        children(moov, b"mvex")
            .flat_map(|mvex| mvex.children.iter())
            .filter_map(|child| match &child.content
            {
                | Some(IsobmffContent::TrackExtends(trex)) => Some(trex),
                | _ => None
            })
            .collect()
    });

    let mut previous_sequence: Option<u32> = None;
    for top in boxes
    {
        let path = top.box_type.to_string();
        if top.box_type == b"moof"
        {
            let sequence = children(top, b"mfhd").find_map(|mfhd| match &mfhd.content
            {
                | Some(IsobmffContent::MovieFragmentHeader(header)) => Some(header.sequence_number),
                | _ => None
            });
            if let (Some(previous), Some(sequence)) = (previous_sequence, sequence) &&
                sequence <= previous
            {
                let message = format!("sequence number {} does not increase after {}", sequence, previous);
                report.push(DiagnosticKind::Malformed, &child_path(&path, "mfhd"), top.offset, message);
            }
            previous_sequence = sequence.or(previous_sequence);

            for traf in children(top, b"traf")
            {
                check_track_fragment(top, traf, &child_path(&path, "traf"), track_defaults.as_deref(), file_len, report);
            }
        }
        else if top.box_type == b"mfra" &&
            let Some(IsobmffContent::MovieFragmentRandomAccessOffset(mfro)) = top.children.last().and_then(|last| last.content.as_ref()) &&
            u64::from(mfro.mfra_size) != top.size
        {
            let message = format!("mfro declares an mfra size of {} bytes, but the mfra box has {}", mfro.mfra_size, top.size);
            report.push(DiagnosticKind::Malformed, &child_path(&path, "mfro"), top.offset, message);
        }
    }
}

/// Returns the children of `parent` with type `box_type`
fn children<'a>(parent: &'a IsobmffBox, box_type: &'a [u8; 4]) -> impl Iterator<Item = &'a IsobmffBox>
{
    parent.children.iter().filter(move |child| child.box_type == box_type)
}

/// Checks one `traf` of `moof`: its track against `trex`, default resolution for its runs, and the extent of its data
fn check_track_fragment(moof: &IsobmffBox, traf: &IsobmffBox, path: &str, track_defaults: Option<&[&TrackExtendsBox]>, file_len: u64, report: &mut DissectReport)
{
    let Some(tfhd) = traf.children.iter().find_map(|child| match &child.content
    {
        | Some(IsobmffContent::TrackFragmentHeader(tfhd)) => Some(tfhd),
        | _ => None
    })
    else
    {
        return;
    };

    let trex = track_defaults.and_then(|defaults| defaults.iter().find(|trex| trex.track_id == tfhd.track_id).copied());
    if let Some(defaults) = track_defaults &&
        trex.is_none() == true
    {
        let message = format!("track {} has no trex defaults in the movie ({} trex boxes)", tfhd.track_id, defaults.len());
        report.push(DiagnosticKind::Malformed, &child_path(path, "tfhd"), traf.offset, message);
    }

    let runs = traf.children.iter().filter_map(|child| match &child.content
    {
        | Some(IsobmffContent::TrackRun(trun)) => Some((child.offset, trun)),
        | _ => None
    });
    for (offset, trun) in runs
    {
        let mut malformed = |message: String| report.push(DiagnosticKind::Malformed, &child_path(path, "trun"), offset, message);
        let defaults_known = track_defaults.is_some() == true;
        let default_duration = tfhd.default_sample_duration.or(trex.map(|trex| trex.default_sample_duration));
        let default_size = tfhd.default_sample_size.or(trex.map(|trex| trex.default_sample_size));
        let missing_duration = trun.samples.first().is_some_and(|sample| sample.duration.is_none());
        let missing_size = trun.samples.first().is_some_and(|sample| sample.size.is_none());

        if defaults_known == true && missing_duration == true && default_duration.is_none() == true
        {
            malformed("samples have no duration, and neither tfhd nor trex supplies a default".to_string());
        }
        if defaults_known == true && missing_size == true && default_size.is_none() == true
        {
            malformed("samples have no size, and neither tfhd nor trex supplies a default".to_string());
        }
        if let Some(end) = data_end(moof, tfhd, trun, default_size) &&
            end > file_len
        {
            malformed(format!("sample data ends at 0x{:08X}, beyond the end of the {}-byte file", end, file_len));
        }
    }
}

/// Returns the file offset just past the sample data of `trun`, if its base and every sample size are known
///
/// Only explicit base data offsets and moof-relative bases are resolved; the implicit base that continues after the
/// previous track fragment's data is not.
fn data_end(moof: &IsobmffBox, tfhd: &TrackFragmentHeaderBox, trun: &TrackRunBox, default_size: Option<u32>) -> Option<u64>
{
    let base = match tfhd.base_data_offset
    {
        | Some(base) => base,
        | None if tfhd.flags & DEFAULT_BASE_IS_MOOF != 0 => moof.offset,
        | None => return None
    };
    let total: u64 = trun.samples.iter().map(|sample| sample.size.or(default_size).map(u64::from)).sum::<Option<u64>>()?;
    base.checked_add_signed(i64::from(trun.data_offset.unwrap_or(0)))?.checked_add(total)
}

#[cfg(test)]
mod tests
{
    use std::io::Cursor;

    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        test_fixtures::{ftyp, full_box_payload, isobmff_box}
    };

    /// Encodes 32-bit fields
    fn fields(values: &[u32]) -> Vec<u8>
    {
        values.iter().flat_map(|value| value.to_be_bytes()).collect()
    }

    /// Builds a `moov` whose `mvex` holds a `trex` for track 1 with the given default duration and size
    fn moov(duration: u32, size: u32) -> Vec<u8>
    {
        let trex = isobmff_box(b"trex", &full_box_payload(0, 0, &fields(&[1, 1, duration, size, 0])));
        isobmff_box(b"moov", &isobmff_box(b"mvex", &trex))
    }

    /// Builds a `moof` with sequence number `sequence` and one `traf` for `track_id`, whose `trun` holds two samples
    /// without per-sample fields and points `data_offset` bytes past the `moof` start
    fn moof(sequence: u32, track_id: u32, data_offset: u32) -> Vec<u8>
    {
        let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[sequence])));
        let tfhd = isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &fields(&[track_id])));
        let trun = isobmff_box(b"trun", &full_box_payload(0, 0x1, &fields(&[2, data_offset])));
        isobmff_box(b"moof", &[mfhd, isobmff_box(b"traf", &[tfhd, trun].concat())].concat())
    }

    /// Dissects `boxes` after an `ftyp` and returns the diagnostic messages
    fn messages(boxes: &[Vec<u8>]) -> Vec<String>
    {
        let bytes = [&[ftyp()][..], boxes].concat().concat();
        let dissection = dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL).unwrap();
        dissection.report.diagnostics().iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
    }

    #[test]
    fn test_defaults_resolve_through_trex()
    {
        let mdat = isobmff_box(b"mdat", &[0; 20]);
        assert!(messages(&[moov(1024, 10), moof(1, 1, 0), mdat.clone()]).is_empty(), "{:?}", messages(&[moov(1024, 10), moof(1, 1, 0), mdat.clone()]));
        // A media segment without moov cannot be resolved, so missing defaults are not reported
        assert!(messages(&[moof(1, 1, 0), mdat]).is_empty());
    }

    #[test]
    fn test_missing_defaults_and_unknown_tracks_are_reported()
    {
        assert_eq!(messages(&[moov(0, 10), moof(1, 1, 0)]).len(), 0);
        let unknown = messages(&[moov(1024, 10), moof(1, 2, 0)]);
        assert_eq!(unknown[0], "moof/traf/tfhd: track 2 has no trex defaults in the movie (1 trex boxes)");
        assert_eq!(unknown[1..], [
            "moof/traf/trun: samples have no duration, and neither tfhd nor trex supplies a default",
            "moof/traf/trun: samples have no size, and neither tfhd nor trex supplies a default"
        ]);
    }

    #[test]
    fn test_sequence_numbers_must_increase()
    {
        assert_eq!(messages(&[moof(2, 1, 0), moof(2, 1, 0)]), ["moof/mfhd: sequence number 2 does not increase after 2"]);
        assert!(messages(&[moof(1, 1, 0), moof(3, 1, 0)]).is_empty());
    }

    #[test]
    fn test_sample_data_beyond_file_is_reported()
    {
        let findings = messages(&[moov(1024, 10), moof(1, 1, 0x1000)]);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].starts_with("moof/traf/trun: sample data ends at"), "{:?}", findings);
    }

    #[test]
    fn test_mfro_size_must_match_mfra()
    {
        let mfro = |size: u32| isobmff_box(b"mfro", &full_box_payload(0, 0, &fields(&[size])));
        assert!(messages(&[isobmff_box(b"mfra", &mfro(24))]).is_empty());
        assert_eq!(messages(&[isobmff_box(b"mfra", &mfro(64))]), ["mfra/mfro: mfro declares an mfra size of 64 bytes, but the mfra box has 24"]);
    }
}
