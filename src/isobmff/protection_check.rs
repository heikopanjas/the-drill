//! Decoding and consistency checks of Common Encryption sample information
//!
//! The records of a `senc` box can only be decoded with the per-sample IV size from the `tenc` box of their track, so
//! they are decoded after the walk. Afterwards the auxiliary information of each sample table and track fragment is
//! checked against its samples.

use std::collections::HashMap;

use crate::{
    Result,
    diagnostic::{DiagnosticKind, DissectReport, DissectSession, child_path},
    isobmff::{
        r#box::IsobmffBox,
        content::{IsobmffContent, SampleAuxInfoOffsetsBox, SampleAuxInfoSizesBox, SampleEncryptionBox, SampleSizeBox, TrackFragmentHeaderBox, TrackRunBox},
        dissector::IsobmffDissector
    },
    media_dissector::ReadSeek
};

/// tfhd flag: offsets without a base data offset are relative to the enclosing `moof`
const DEFAULT_BASE_IS_MOOF: u32 = 0x02_0000;

/// Decodes the `senc` records of every protected track in `boxes`, then checks the auxiliary information
///
/// # Errors
///
/// Returns an error only if reading the source fails
pub fn check_protection(boxes: &mut [IsobmffBox], source: &mut dyn ReadSeek, session: &mut DissectSession) -> Result<()>
{
    let tracks = TrackDefaults::collect(boxes);

    for top in boxes.iter_mut()
    {
        let path = top.box_type.to_string();
        if top.box_type == b"moov"
        {
            for trak in top.children.iter_mut().filter(|child| child.box_type == b"trak")
            {
                let iv_size = track_id(trak).and_then(|id| tracks.iv_sizes.get(&id).copied());
                decode_records(trak, &child_path(&path, "trak"), iv_size, source, session)?;
            }
        }
        else if top.box_type == b"moof"
        {
            for traf in top.children.iter_mut().filter(|child| child.box_type == b"traf")
            {
                let iv_size = header(traf).and_then(|tfhd| tracks.iv_sizes.get(&tfhd.track_id).copied());
                decode_records(traf, &child_path(&path, "traf"), iv_size, source, session)?;
            }
        }
    }

    for top in boxes.iter()
    {
        let path = top.box_type.to_string();
        if top.box_type == b"moov"
        {
            for stbl in top.children.iter().filter(|child| child.box_type == b"trak").flat_map(|trak| descendants(trak, b"stbl"))
            {
                let sizes = stbl.children.iter().find_map(|child| match &child.content
                {
                    | Some(IsobmffContent::SampleSize(stsz)) => Some(SampleSizes::of_table(stsz)),
                    | _ => None
                });
                // Offsets in a sample table are file offsets
                check_aux_info(stbl, &child_path(&path, "trak/mdia/minf/stbl"), Some(0), sizes, &mut session.report);
            }
        }
        else if top.box_type == b"moof"
        {
            for (traf, tfhd) in top.children.iter().filter(|child| child.box_type == b"traf").filter_map(|traf| header(traf).map(|tfhd| (traf, tfhd)))
            {
                let base = tfhd.base_data_offset.or(
                    if tfhd.flags & DEFAULT_BASE_IS_MOOF != 0
                    {
                        Some(top.offset)
                    }
                    else
                    {
                        None
                    }
                );
                let sizes = Some(SampleSizes::of_runs(traf, tfhd, tracks.default_sizes.get(&tfhd.track_id).copied()));
                check_aux_info(traf, &child_path(&path, "traf"), base, sizes, &mut session.report);
            }
        }
    }
    Ok(())
}

/// Per-track values from the movie that the protection checks need
#[derive(Default)]
struct TrackDefaults
{
    /// Per-sample IV size from the track's `tenc`
    iv_sizes:      HashMap<u32, u8>,
    /// Default sample size from the track's `trex`
    default_sizes: HashMap<u32, u32>
}

impl TrackDefaults
{
    /// Collects the IV sizes and default sample sizes of the tracks in the `moov` of `boxes`
    fn collect(boxes: &[IsobmffBox]) -> Self
    {
        let mut defaults = TrackDefaults::default();
        for moov in boxes.iter().filter(|top| top.box_type == b"moov")
        {
            for trak in moov.children.iter().filter(|child| child.box_type == b"trak")
            {
                let tenc = descendants(trak, b"tenc").find_map(|tenc| match &tenc.content
                {
                    | Some(IsobmffContent::TrackEncryption(tenc)) => Some(tenc.per_sample_iv_size),
                    | _ => None
                });
                if let (Some(id), Some(iv_size)) = (track_id(trak), tenc)
                {
                    defaults.iv_sizes.insert(id, iv_size);
                }
            }
            for trex in descendants(moov, b"trex")
            {
                if let Some(IsobmffContent::TrackExtends(trex)) = &trex.content
                {
                    defaults.default_sizes.insert(trex.track_id, trex.default_sample_size);
                }
            }
        }
        defaults
    }
}

/// Returns the boxes of type `box_type` below `parent`, depth first
fn descendants<'a>(parent: &'a IsobmffBox, box_type: &'a [u8; 4]) -> Box<dyn Iterator<Item = &'a IsobmffBox> + 'a>
{
    Box::new(parent.children.iter().flat_map(move |child| {
        let own = if child.box_type == box_type
        {
            Some(child)
        }
        else
        {
            None
        };
        own.into_iter().chain(descendants(child, box_type))
    }))
}

/// Returns the track ID from the `tkhd` of `trak`
fn track_id(trak: &IsobmffBox) -> Option<u32>
{
    trak.children.iter().find_map(|child| match &child.content
    {
        | Some(IsobmffContent::TrackHeader(tkhd)) => Some(tkhd.track_id),
        | _ => None
    })
}

/// Returns the decoded `tfhd` of `traf`
fn header(traf: &IsobmffBox) -> Option<&TrackFragmentHeaderBox>
{
    traf.children.iter().find_map(|child| match &child.content
    {
        | Some(IsobmffContent::TrackFragmentHeader(tfhd)) => Some(tfhd),
        | _ => None
    })
}

/// Returns the content of the first child of `container` that `select` accepts
fn find<'a, T>(container: &'a IsobmffBox, select: impl Fn(&'a IsobmffContent) -> Option<&'a T>) -> Option<(&'a IsobmffBox, &'a T)>
{
    container.children.iter().find_map(|child| child.content.as_ref().and_then(&select).map(|content| (child, content)))
}

/// Decodes the records of every `senc` below `container` with per-sample IVs of `iv_size` bytes
///
/// Without an IV size the records stay undecoded, which the `senc` display explains.
fn decode_records(container: &mut IsobmffBox, path: &str, iv_size: Option<u8>, source: &mut dyn ReadSeek, session: &mut DissectSession) -> Result<()>
{
    let Some(iv_size) = iv_size
    else
    {
        return Ok(());
    };
    for child in container.children.iter_mut()
    {
        let child_path = child_path(path, &child.box_type.to_string());
        if matches!(child.content, Some(IsobmffContent::SampleEncryption(_)))
        {
            let payload = IsobmffDissector::read_bytes(source, child.offset + child.header_size, child.data_size())?;
            let mut problems = Vec::new();
            match SampleEncryptionBox::parse_with_iv_size(&payload, iv_size, &mut problems)
            {
                | Ok(senc) => child.content = Some(IsobmffContent::SampleEncryption(senc)),
                | Err(error) => session.report.push_error(&child_path, child.offset, error.context(format!("records with {}-byte IVs", iv_size)))
            }
            // The header problems were reported when the header was decoded
            for problem in problems.into_iter().filter(|problem| problem.starts_with("undefined senc flags") == false)
            {
                session.report.push(DiagnosticKind::Malformed, &child_path, child.offset, problem);
            }
        }
        decode_records(child, &child_path, Some(iv_size), source, session)?;
    }
    Ok(())
}

/// Sample count and size lookup of a sample table or track fragment
///
/// Sizes are looked up on demand: a table that declares a shared size, or runs that use default sizes, may declare
/// billions of samples without storing a byte per sample.
struct SampleSizes<'a>
{
    count:   u64,
    /// Returns the size of the sample at an index, if it is known
    size_of: Box<dyn Fn(usize) -> Option<u64> + 'a>
}

impl<'a> SampleSizes<'a>
{
    /// Returns the sizes of a sample size table
    fn of_table(stsz: &'a SampleSizeBox) -> Self
    {
        let size_of: Box<dyn Fn(usize) -> Option<u64> + 'a> = if stsz.sample_size != 0
        {
            Box::new(move |_| Some(u64::from(stsz.sample_size)))
        }
        else
        {
            Box::new(move |index| stsz.entry_sizes.get(index).map(|&size| u64::from(size)))
        };
        SampleSizes { count: u64::from(stsz.sample_count), size_of }
    }

    /// Returns the sizes of the samples of the runs of `traf`, with the `tfhd` or `trex` default for runs without sizes
    fn of_runs(traf: &'a IsobmffBox, tfhd: &'a TrackFragmentHeaderBox, trex_default: Option<u32>) -> Self
    {
        let runs: Vec<&TrackRunBox> = traf
            .children
            .iter()
            .filter_map(|child| match &child.content
            {
                | Some(IsobmffContent::TrackRun(trun)) => Some(trun),
                | _ => None
            })
            .collect();
        let count = runs.iter().map(|trun| u64::from(trun.sample_count)).sum();
        let default = tfhd.default_sample_size.or(trex_default);
        let size_of = move |index: usize| {
            let mut local = index as u64;
            for trun in &runs
            {
                if local < u64::from(trun.sample_count)
                {
                    return trun.size_of(local as usize, default);
                }
                local -= u64::from(trun.sample_count);
            }
            None
        };
        SampleSizes { count, size_of: Box::new(size_of) }
    }
}

/// Checks the `senc`, `saiz` and `saio` children of `container` against each other and against `sizes`
///
/// `base` is the offset that `saio` offsets are relative to, if it is known.
fn check_aux_info(container: &IsobmffBox, path: &str, base: Option<u64>, sizes: Option<SampleSizes>, report: &mut DissectReport)
{
    let Some((senc_box, senc)) = find(container, |content| match content
    {
        | IsobmffContent::SampleEncryption(senc) if senc.iv_size.is_some() == true => Some(senc),
        | _ => None
    })
    else
    {
        return;
    };
    let senc_path = child_path(path, "senc");

    if let Some(sizes) = sizes
    {
        if sizes.count != u64::from(senc.sample_count)
        {
            let message = format!("senc lists {} samples, but the track has {}", senc.sample_count, sizes.count);
            report.push(DiagnosticKind::Malformed, &senc_path, senc_box.offset, message);
        }
        else if senc.uses_subsamples() == true &&
            let Some((index, sample, size)) = senc
                .samples
                .iter()
                .enumerate()
                .filter_map(|(index, sample)| (sizes.size_of)(index).map(|size| (index, sample, size)))
                .find(|(_, sample, size)| sample.subsample_bytes() != *size)
        {
            let message = format!("subsamples of sample {} cover {} bytes, but the sample has {}", index + 1, sample.subsample_bytes(), size);
            report.push(DiagnosticKind::Malformed, &senc_path, senc_box.offset, message);
        }
    }

    if let Some((saiz_box, saiz)) = find(container, |content| match content
    {
        | IsobmffContent::SampleAuxInfoSizes(saiz) => Some(saiz),
        | _ => None
    })
    {
        check_sizes(saiz, senc, &child_path(path, "saiz"), saiz_box.offset, report);
    }

    if let Some((saio_box, saio)) = find(container, |content| match content
    {
        | IsobmffContent::SampleAuxInfoOffsets(saio) => Some(saio),
        | _ => None
    }) && let (Some(base), [offset]) = (base, saio.offsets.as_slice())
    {
        check_offset(saio, base + offset, senc_box, &child_path(path, "saio"), saio_box.offset, report);
    }
}

/// Checks that `saiz` declares the size of every `senc` record
fn check_sizes(saiz: &SampleAuxInfoSizesBox, senc: &SampleEncryptionBox, path: &str, offset: u64, report: &mut DissectReport)
{
    if saiz.sample_count != senc.sample_count
    {
        let message = format!("saiz covers {} samples, but senc lists {}", saiz.sample_count, senc.sample_count);
        report.push(DiagnosticKind::Malformed, path, offset, message);
        return;
    }
    // Records without fields are not materialized; each of them is 0 bytes long
    let mismatch = if senc.samples.is_empty() == true
    {
        (0..saiz.sample_count as usize).find(|&index| saiz.size_of(index) != Some(0)).map(|index| (index, saiz.size_of(index).map_or(0, u64::from), 0))
    }
    else
    {
        senc.samples
            .iter()
            .enumerate()
            .map(|(index, sample)| (index, saiz.size_of(index).map_or(0, u64::from), sample.record_len(senc.uses_subsamples())))
            .find(|(_, declared, actual)| declared != actual)
    };
    if let Some((index, declared, actual)) = mismatch
    {
        let message = format!("saiz declares {} bytes for sample {}, but its senc record has {}", declared, index + 1, actual);
        report.push(DiagnosticKind::Malformed, path, offset, message);
    }
}

/// Checks that the single `saio` offset, resolved to `target`, points at the first `senc` record
fn check_offset(saio: &SampleAuxInfoOffsetsBox, target: u64, senc_box: &IsobmffBox, path: &str, offset: u64, report: &mut DissectReport)
{
    // Records follow the FullBox header and the sample count
    let records = senc_box.offset + senc_box.header_size + 8;
    if target != records
    {
        let message = format!("saio offset {} points to 0x{:08X}, but the senc records start at 0x{:08X}", saio.offsets[0], target, records);
        report.push(DiagnosticKind::Malformed, path, offset, message);
    }
}

#[cfg(test)]
mod tests
{
    use std::io::Cursor;

    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        isobmff::content::IsobmffContent,
        test_fixtures::{ftyp, full_box_payload, isobmff_box, sample_protected_fragment}
    };

    /// Dissects `bytes` and returns the diagnostic messages
    fn messages(bytes: Vec<u8>) -> Vec<String>
    {
        let dissection = dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL).unwrap();
        dissection.report.diagnostics().iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
    }

    #[test]
    fn test_consistent_fragment_has_no_findings()
    {
        assert!(messages(sample_protected_fragment(10, 0)).is_empty(), "{:?}", messages(sample_protected_fragment(10, 0)));
    }

    #[test]
    fn test_records_are_decoded_with_the_track_iv_size()
    {
        let dissection = dissect_source(&mut Cursor::new(sample_protected_fragment(10, 0)), &DissectOptions::ALL).unwrap();
        let crate::dissection::DissectedFormat::Isobmff(boxes) = &dissection.format
        else
        {
            panic!("ISOBMFF expected");
        };
        let senc = boxes.iter().find(|b| b.box_type == b"moof").and_then(|moof| moof.children[1].children.iter().find(|b| b.box_type == b"senc")).unwrap();
        let Some(IsobmffContent::SampleEncryption(senc)) = &senc.content
        else
        {
            panic!("senc content expected");
        };
        assert_eq!((senc.iv_size, senc.samples.len(), senc.samples[0].iv.len()), (Some(8), 2, 8));
    }

    #[test]
    fn test_inconsistent_aux_info_is_reported()
    {
        assert_eq!(messages(sample_protected_fragment(12, 0)), ["moof/traf/senc: subsamples of sample 1 cover 12 bytes, but the sample has 10"]);
        let shifted = messages(sample_protected_fragment(10, 4));
        assert_eq!(shifted.len(), 1);
        assert!(shifted[0].starts_with("moof/traf/saio: saio offset ") && shifted[0].contains(", but the senc records start at 0x"), "{:?}", shifted);
    }

    #[test]
    fn test_media_segment_without_tenc_keeps_records()
    {
        let senc = isobmff_box(b"senc", &full_box_payload(0, 0, &[0, 0, 0, 1, 1, 2, 3, 4, 5, 6, 7, 8]));
        let tfhd = isobmff_box(b"tfhd", &full_box_payload(0, 0x02_0000, &[0, 0, 0, 1]));
        let bytes = [ftyp(), isobmff_box(b"moof", &isobmff_box(b"traf", &[tfhd, senc].concat()))].concat();
        assert!(messages(bytes).is_empty());
    }
}
