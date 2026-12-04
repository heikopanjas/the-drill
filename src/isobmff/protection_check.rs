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
            runs.iter()
                .find_map(|trun| {
                    if local < u64::from(trun.sample_count)
                    {
                        Some(trun.size_of(local as usize, default))
                    }
                    else
                    {
                        local -= u64::from(trun.sample_count);
                        None
                    }
                })
                .flatten()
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
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        dissection::DissectedFormat,
        isobmff::{r#box::IsobmffBox, content::IsobmffContent},
        test_fixtures::{ftyp, full_box_payload, isobmff_box, read_with_failures, sample_protected_fragment, tkhd_fields, visual_sample_entry}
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

    /// Builds a `tenc` payload for protected samples with `iv_size`-byte IVs, or an 8-byte constant IV when `iv_size` is 0
    fn tenc(iv_size: u8) -> Vec<u8>
    {
        let constant_iv: &[u8] = if iv_size == 0
        {
            &[8, 0, 0, 0, 0, 0, 0, 0, 0]
        }
        else
        {
            &[]
        };
        full_box_payload(0, 0, &[&[0, 0, 1, iv_size][..], &[0x11; 16], constant_iv].concat())
    }

    /// Builds video track 1, protected by the `tenc` payload `tenc`, with `stbl` children after its `stsd`
    fn protected_trak(tenc: &[u8], stbl: &[u8]) -> Vec<u8>
    {
        let sinf = isobmff_box(b"sinf", &[isobmff_box(b"frma", b"avc1"), isobmff_box(b"schi", &isobmff_box(b"tenc", tenc))].concat());
        let stsd = isobmff_box(b"stsd", &full_box_payload(0, 0, &[&1u32.to_be_bytes()[..], &visual_sample_entry(b"encv", &sinf)].concat()));
        let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"vide", &[0; 12], b"\0"].concat()));
        let mdia = isobmff_box(b"mdia", &[hdlr, isobmff_box(b"minf", &isobmff_box(b"stbl", &[&stsd[..], stbl].concat()))].concat());
        isobmff_box(b"trak", &[isobmff_box(b"tkhd", &full_box_payload(0, 3, &tkhd_fields(1))), mdia].concat())
    }

    /// Builds a progressive file whose only track uses `iv_size`-byte IVs and has the `stbl` children `stbl`
    fn protected_movie(iv_size: u8, stbl: &[u8]) -> Vec<u8>
    {
        [ftyp(), isobmff_box(b"moov", &protected_trak(&tenc(iv_size), stbl))].concat()
    }

    /// Builds a `senc` box with `flags` and `records` for `count` samples
    fn senc(flags: u32, count: u32, records: &[u8]) -> Vec<u8>
    {
        isobmff_box(b"senc", &full_box_payload(0, flags, &[&count.to_be_bytes()[..], records].concat()))
    }

    /// Builds one `senc` record: an 8-byte IV and one subsample of 2 clear and `protected` bytes
    fn record(protected: u32) -> Vec<u8>
    {
        [&[0xAA; 8][..], &[0, 1, 0, 2], &protected.to_be_bytes()].concat()
    }

    /// Builds a box of `box_type` with a version 0 FullBox header and the 32-bit `fields`
    fn fields_box(box_type: &[u8; 4], flags: u32, fields: &[u32]) -> Vec<u8>
    {
        isobmff_box(box_type, &full_box_payload(0, flags, &fields.iter().flat_map(|field| field.to_be_bytes()).collect::<Vec<_>>()))
    }

    /// Returns the diagnostics of `bytes` that concern `senc`, `saiz` or `saio` boxes
    fn protection_messages(bytes: Vec<u8>) -> Vec<String>
    {
        messages(bytes).into_iter().filter(|message| ["/senc:", "/saiz:", "/saio:"].iter().any(|name| message.contains(name))).collect()
    }

    /// Returns the first `senc` content below `boxes`, depth first
    fn find_senc(boxes: &[IsobmffBox]) -> Option<&crate::isobmff::content::SampleEncryptionBox>
    {
        boxes.iter().find_map(|child| match &child.content
        {
            | Some(IsobmffContent::SampleEncryption(senc)) => Some(senc),
            | _ => find_senc(&child.children)
        })
    }

    #[test]
    fn test_movie_subsamples_are_checked_against_table_sizes()
    {
        let stbl = [fields_box(b"stsz", 0, &[0, 2, 10, 12]), senc(2, 2, &[record(8), record(8)].concat())].concat();
        let expected = ["moov/trak/mdia/minf/stbl/senc: subsamples of sample 2 cover 10 bytes, but the sample has 12"];
        assert_eq!(protection_messages(protected_movie(8, &stbl)), expected);
    }

    #[test]
    fn test_read_failures_while_decoding_movie_records_are_errors()
    {
        let stbl = [fields_box(b"stsz", 0, &[10, 2]), senc(2, 2, &[record(8), record(8)].concat())].concat();
        let dissection = read_with_failures(&protected_movie(8, &stbl), |source| dissect_source(source, &DissectOptions::ALL));
        let DissectedFormat::Isobmff(boxes) = &dissection.format
        else
        {
            panic!("ISOBMFF expected");
        };
        assert_eq!(find_senc(boxes).map(|senc| (senc.iv_size, senc.samples.len())), Some((Some(8), 2)));
    }

    #[test]
    fn test_movie_sample_count_mismatch_is_reported()
    {
        let stbl = [fields_box(b"stsz", 0, &[10, 3]), senc(2, 2, &[record(8), record(8)].concat())].concat();
        assert_eq!(protection_messages(protected_movie(8, &stbl)), ["moov/trak/mdia/minf/stbl/senc: senc lists 2 samples, but the track has 3"]);
    }

    #[test]
    fn test_saiz_sample_count_mismatch_is_reported()
    {
        let saiz = isobmff_box(b"saiz", &full_box_payload(0, 0, &[16, 0, 0, 0, 3]));
        let saio = fields_box(b"saio", 0, &[2, 0, 16]);
        let stbl = [fields_box(b"stsz", 0, &[10, 2]), senc(2, 2, &[record(8), record(8)].concat()), saiz, saio].concat();
        assert_eq!(protection_messages(protected_movie(8, &stbl)), ["moov/trak/mdia/minf/stbl/saiz: saiz covers 3 samples, but senc lists 2"]);
    }

    #[test]
    fn test_saiz_record_size_mismatch_is_reported()
    {
        // Without a sample size table only the auxiliary information is checked
        let saiz = isobmff_box(b"saiz", &full_box_payload(0, 0, &[16, 0, 0, 0, 2]));
        let stbl = [senc(0, 2, &[0xAA; 16]), saiz].concat();
        assert_eq!(protection_messages(protected_movie(8, &stbl)), ["moov/trak/mdia/minf/stbl/saiz: saiz declares 16 bytes for sample 1, but its senc record has 8"]);
    }

    #[test]
    fn test_movie_saio_offset_is_a_file_offset()
    {
        let stbl = |saio_offset: u32| {
            let saiz = isobmff_box(b"saiz", &full_box_payload(0, 0, &[8, 0, 0, 0, 2]));
            [fields_box(b"stsz", 0, &[10, 2]), senc(0, 2, &[0xAA; 16]), saiz, fields_box(b"saio", 0, &[1, saio_offset])].concat()
        };
        let probe = protected_movie(8, &stbl(0));
        let records = probe.windows(4).position(|window| window == b"senc").unwrap() + 12;
        assert!(protection_messages(protected_movie(8, &stbl(records as u32))).is_empty());
        let expected = format!("moov/trak/mdia/minf/stbl/saio: saio offset 0 points to 0x00000000, but the senc records start at 0x{:08X}", records);
        assert_eq!(protection_messages(probe), [expected]);
    }

    #[test]
    fn test_records_without_fields_are_checked_by_saiz()
    {
        let stbl = |sizes: [u8; 2]| [senc(0, 2, &[]), isobmff_box(b"saiz", &full_box_payload(0, 0, &[&[0, 0, 0, 0, 2][..], &sizes].concat()))].concat();
        assert!(protection_messages(protected_movie(0, &stbl([0, 0]))).is_empty());
        assert_eq!(protection_messages(protected_movie(0, &stbl([0, 3]))), [
            "moov/trak/mdia/minf/stbl/saiz: saiz declares 3 bytes for sample 2, but its senc record has 0"
        ]);
    }

    #[test]
    fn test_undecodable_records_are_reported()
    {
        let stbl = senc(2, 2, &record(8));
        assert_eq!(protection_messages(protected_movie(8, &stbl)), [
            "moov/trak/mdia/minf/stbl/senc: records with 8-byte IVs: 2 entries need 20 bytes, but only 16 remain"
        ]);
    }

    #[test]
    fn test_record_problems_are_reported_once()
    {
        let stbl = senc(0x12, 1, &[record(8), vec![0]].concat());
        assert_eq!(protection_messages(protected_movie(8, &stbl)), [
            "moov/trak/mdia/minf/stbl/senc: undefined senc flags 0x000010 are set", "moov/trak/mdia/minf/stbl/senc: 1 trailing bytes after the last entry"
        ]);
    }

    #[test]
    fn test_track_without_decoded_tenc_keeps_records()
    {
        let trak = protected_trak(&full_box_payload(0, 0, &[0, 0, 1]), &senc(2, 1, &record(8)));
        let dissection = dissect_source(&mut Cursor::new([ftyp(), isobmff_box(b"moov", &trak)].concat()), &DissectOptions::ALL).unwrap();
        let DissectedFormat::Isobmff(boxes) = &dissection.format
        else
        {
            panic!("ISOBMFF expected");
        };
        assert_eq!(find_senc(boxes).map(|senc| (senc.iv_size, senc.records_len)), Some((None, 16)));
    }

    #[test]
    fn test_fragment_sizes_span_runs_without_known_base()
    {
        // The trex is truncated, the tfdt precedes the tfhd, and without a base data offset the saio is not resolved
        let moov = isobmff_box(b"moov", &[protected_trak(&tenc(8), &[]), isobmff_box(b"mvex", &fields_box(b"trex", 0, &[1, 1]))].concat());
        let traf = [
            fields_box(b"tfdt", 0, &[0]),
            fields_box(b"tfhd", 0, &[1]),
            fields_box(b"trun", 0x200, &[1, 10]),
            fields_box(b"trun", 0x200, &[1, 12]),
            senc(2, 2, &[record(8), record(8)].concat()),
            fields_box(b"saio", 0, &[1, 0])
        ]
        .concat();
        let moof = isobmff_box(b"moof", &[fields_box(b"mfhd", 0, &[1]), isobmff_box(b"traf", &traf)].concat());
        assert_eq!(protection_messages([ftyp(), moov, moof].concat()), ["moof/traf/senc: subsamples of sample 2 cover 10 bytes, but the sample has 12"]);
    }
}
