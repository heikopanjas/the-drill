//! Consistency checks across movie fragments and the boxes that describe them

use std::collections::HashMap;

use crate::{
    diagnostic::{DiagnosticKind, DissectReport, child_path},
    isobmff::{
        r#box::IsobmffBox,
        content::{IsobmffContent, SampleGroupDescriptionBox, TrackExtendsBox, TrackFragmentHeaderBox, TrackRunBox},
        track_check::SampleExtras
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
    let movie = boxes.iter().find(|isobmff_box| isobmff_box.box_type == b"moov").map(MovieDefaults::of);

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

            for (index, traf) in children(top, b"traf").enumerate()
            {
                check_track_fragment(top, traf, index == 0, &child_path(&path, "traf"), movie.as_ref(), file_len, report);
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

/// What the movie defines for the tracks its fragments extend
struct MovieDefaults<'a>
{
    track_extends: Vec<&'a TrackExtendsBox>,
    /// Sample group descriptions of each track's sample table, by track ID
    descriptions:  HashMap<u32, Vec<&'a SampleGroupDescriptionBox>>
}

impl<'a> MovieDefaults<'a>
{
    /// Collects the `trex` boxes and the sample group descriptions of every track of `moov`
    fn of(moov: &'a IsobmffBox) -> Self
    {
        let track_extends = children(moov, b"mvex")
            .flat_map(|mvex| mvex.children.iter())
            .filter_map(|child| match &child.content
            {
                | Some(IsobmffContent::TrackExtends(trex)) => Some(trex),
                | _ => None
            })
            .collect();
        let mut descriptions = HashMap::new();
        for trak in children(moov, b"trak")
        {
            let track_id = trak.children.iter().find_map(|child| match &child.content
            {
                | Some(IsobmffContent::TrackHeader(tkhd)) => Some(tkhd.track_id),
                | _ => None
            });
            let stbl = children(trak, b"mdia").flat_map(|mdia| children(mdia, b"minf")).flat_map(|minf| children(minf, b"stbl")).next();
            if let (Some(track_id), Some(stbl)) = (track_id, stbl)
            {
                let groups = stbl
                    .children
                    .iter()
                    .filter_map(|child| match &child.content
                    {
                        | Some(IsobmffContent::SampleGroupDescription(sgpd)) => Some(sgpd),
                        | _ => None
                    })
                    .collect();
                descriptions.insert(track_id, groups);
            }
        }
        MovieDefaults { track_extends, descriptions }
    }
}

/// Returns the children of `parent` with type `box_type`
fn children<'a>(parent: &'a IsobmffBox, box_type: &'a [u8; 4]) -> impl Iterator<Item = &'a IsobmffBox>
{
    parent.children.iter().filter(move |child| child.box_type == box_type)
}

/// Checks one `traf` of `moof`: its track against `trex`, default resolution for its runs, and the extent of its data
///
/// `is_first` tells whether `traf` is the first track fragment of `moof`, which decides its implicit base.
fn check_track_fragment(moof: &IsobmffBox, traf: &IsobmffBox, is_first: bool, path: &str, movie: Option<&MovieDefaults>, file_len: u64, report: &mut DissectReport)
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

    let track_defaults = movie.map(|movie| movie.track_extends.as_slice());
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
        let missing_duration = trun.sample_count > 0 && trun.has_durations() == false;
        let missing_size = trun.sample_count > 0 && trun.has_sizes() == false;

        if defaults_known == true && missing_duration == true && default_duration.is_none() == true
        {
            malformed("samples have no duration, and neither tfhd nor trex supplies a default".to_string());
        }
        if defaults_known == true && missing_size == true && default_size.is_none() == true
        {
            malformed("samples have no size, and neither tfhd nor trex supplies a default".to_string());
        }
        if let Some(end) = data_end(moof, is_first, tfhd, trun, default_size) &&
            end > file_len
        {
            malformed(format!("sample data ends at 0x{:08X}, beyond the end of the {}-byte file", end, file_len));
        }
    }

    // Per-sample tables and sample groups of the fragment cover the samples of its runs
    let mut extras = SampleExtras::default();
    for content in traf.children.iter().filter_map(|child| child.content.as_ref())
    {
        extras.collect(content);
    }
    let sample_count = traf
        .children
        .iter()
        .filter_map(|child| match &child.content
        {
            | Some(IsobmffContent::TrackRun(trun)) => Some(u64::from(trun.sample_count)),
            | _ => None
        })
        .sum();
    let global = movie.map(|movie| movie.descriptions.get(&tfhd.track_id).map_or(&[][..], Vec::as_slice));
    for problem in extras.problems(sample_count, global, true)
    {
        report.push(DiagnosticKind::Malformed, path, traf.offset, problem);
    }
}

/// Returns the file offset just past the sample data of `trun`, if its base and every sample size are known
///
/// The base is the explicit base data offset or the start of `moof`, which ISO/IEC 14496-12 also implies for the first
/// track fragment of a `moof`. The implicit base of a later track fragment, which continues after the previous track
/// fragment's data, is not resolved.
fn data_end(moof: &IsobmffBox, is_first: bool, tfhd: &TrackFragmentHeaderBox, trun: &TrackRunBox, default_size: Option<u32>) -> Option<u64>
{
    let base = match tfhd.base_data_offset
    {
        | Some(base) => base,
        | None if tfhd.flags & DEFAULT_BASE_IS_MOOF != 0 || is_first == true => moof.offset,
        | None => return None
    };
    let total = trun.data_len(default_size)?;
    base.checked_add_signed(i64::from(trun.data_offset.unwrap_or(0)))?.checked_add(total)
}

#[cfg(test)]
#[coverage(off)]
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
    fn test_fragment_groups_resolve_locally_or_through_the_track()
    {
        // A fragment with a local roll description (index 0x10001) and an sdtp entry per sample
        let fragment = |index: u32, sdtp_samples: usize| {
            let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[1])));
            let tfhd = isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &fields(&[1])));
            let trun = isobmff_box(b"trun", &full_box_payload(0, 0, &fields(&[2])));
            let sgpd = isobmff_box(b"sgpd", &full_box_payload(1, 0, &[&b"roll"[..], &[0, 0, 0, 2, 0, 0, 0, 1, 0xFF, 0xFF]].concat()));
            let sbgp = isobmff_box(b"sbgp", &full_box_payload(0, 0, &[&b"roll"[..], &fields(&[1, 2, index])].concat()));
            let sdtp = isobmff_box(b"sdtp", &full_box_payload(0, 0, &vec![0x10; sdtp_samples]));
            isobmff_box(b"moof", &[mfhd, isobmff_box(b"traf", &[tfhd, trun, sgpd, sbgp, sdtp].concat())].concat())
        };
        assert!(messages(&[fragment(0x1_0001, 2)]).is_empty(), "{:?}", messages(&[fragment(0x1_0001, 2)]));
        // Without a moov, indexes into the track's descriptions cannot be checked
        assert!(messages(&[fragment(1, 2)]).is_empty());
        assert_eq!(messages(&[fragment(0x1_0002, 3)]), [
            "moof/traf: sdtp describes 3 samples, but there are 2", "moof/traf: sbgp 'roll' refers to group description 65538, which does not exist"
        ]);
        // With a moov whose track has no roll descriptions, index 1 is reported
        assert_eq!(messages(&[moov(1024, 10), fragment(1, 2)]), ["moof/traf: sbgp 'roll' refers to group description 1, which does not exist"]);
    }

    #[test]
    fn test_mfro_size_must_match_mfra()
    {
        let mfro = |size: u32| isobmff_box(b"mfro", &full_box_payload(0, 0, &fields(&[size])));
        assert!(messages(&[isobmff_box(b"mfra", &mfro(24))]).is_empty());
        assert_eq!(messages(&[isobmff_box(b"mfra", &mfro(64))]), ["mfra/mfro: mfro declares an mfra size of 64 bytes, but the mfra box has 24"]);
    }

    /// Builds a `moof` with sequence number 1 and one `traf` holding `traf_children`
    fn moof_with(traf_children: &[Vec<u8>]) -> Vec<u8>
    {
        let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[1])));
        isobmff_box(b"moof", &[mfhd, isobmff_box(b"traf", &traf_children.concat())].concat())
    }

    #[test]
    fn test_undecoded_mfhd_has_no_sequence_number()
    {
        let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &[0, 0]));
        let moof = isobmff_box(b"moof", &mfhd);
        assert_eq!(messages(&[moof.clone(), moof]), [
            "moof/mfhd: 6-byte payload: Need 4 bytes at offset 4, only 2 remain", "moof/mfhd: 6-byte payload: Need 4 bytes at offset 4, only 2 remain"
        ]);
    }

    #[test]
    fn test_mfra_without_trailing_mfro_is_not_checked()
    {
        let tfra = isobmff_box(b"tfra", &full_box_payload(0, 0, &fields(&[1, 0, 0])));
        assert!(messages(&[isobmff_box(b"mfra", &tfra)]).is_empty());
        assert!(messages(&[isobmff_box(b"mfra", &[])]).is_empty());
    }

    #[test]
    fn test_traf_without_tfhd_is_skipped()
    {
        let trun = isobmff_box(b"trun", &full_box_payload(0, 0x1, &fields(&[2, 0x1000])));
        assert!(messages(&[moov(0, 0), moof_with(&[trun])]).is_empty());
    }

    #[test]
    fn test_empty_run_needs_no_defaults()
    {
        let tfhd = isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &fields(&[1])));
        let trun = isobmff_box(b"trun", &full_box_payload(0, 0, &fields(&[0])));
        assert!(messages(&[moov(0, 0), moof_with(&[tfhd, trun])]).is_empty());
    }

    #[test]
    fn test_sample_data_extent_follows_the_base_offset()
    {
        // Explicit base data offset 0x1000 plus 2 samples of 10 bytes lies beyond the file
        let explicit = isobmff_box(b"tfhd", &full_box_payload(0, 0x1, &[&fields(&[1])[..], &0x1000u64.to_be_bytes()].concat()));
        let trun = isobmff_box(b"trun", &full_box_payload(0, 0x1, &fields(&[2, 0])));
        let findings = messages(&[moov(1024, 10), moof_with(&[explicit, trun.clone()])]);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].starts_with("moof/traf/trun: sample data ends at 0x00001014, beyond the end of the"), "{:?}", findings);

        // The implicit base of the first track fragment is the start of its moof
        let implicit = isobmff_box(b"tfhd", &full_box_payload(0, 0, &fields(&[1])));
        let far = isobmff_box(b"trun", &full_box_payload(0, 0x1, &fields(&[2, 0x1000])));
        let movie = moov(1024, 10);
        let fragment = moof_with(&[implicit.clone(), far.clone()]);
        let moof_offset = ftyp().len() + movie.len();
        assert_eq!(messages(&[movie.clone(), fragment.clone()]), [format!(
            "moof/traf/trun: sample data ends at 0x{:08X}, beyond the end of the {}-byte file",
            moof_offset + 0x1000 + 20,
            moof_offset + fragment.len()
        )]);
        assert!(messages(&[movie.clone(), moof_with(&[implicit.clone(), trun.clone()])]).is_empty());

        // The implicit base of a later track fragment continues after the previous one's data and is not resolved
        let mfhd = isobmff_box(b"mfhd", &full_box_payload(0, 0, &fields(&[1])));
        let trafs = [isobmff_box(b"traf", &[implicit.clone(), trun].concat()), isobmff_box(b"traf", &[implicit, far].concat())];
        assert!(messages(&[movie, isobmff_box(b"moof", &[&[mfhd][..], &trafs].concat().concat())]).is_empty());

        // A data offset before the start of the file cannot be resolved either
        let zero_base = isobmff_box(b"tfhd", &full_box_payload(0, 0x1, &[&fields(&[1])[..], &0u64.to_be_bytes()].concat()));
        let before_start = isobmff_box(b"trun", &full_box_payload(0, 0x1, &fields(&[2, (-8i32) as u32])));
        assert!(messages(&[moov(1024, 10), moof_with(&[zero_base, before_start])]).is_empty());
    }
}
