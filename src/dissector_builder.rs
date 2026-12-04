use std::io::SeekFrom;

use crate::{
    Result,
    cli::FormatOverride,
    id3v2::{Id3v23Dissector, Id3v24Dissector},
    isobmff::IsobmffDissector,
    media_dissector::{DetectableDissector, MediaDissector, ReadSeek},
    mpeg_audio_dissector::MpegAudioDissector,
    unknown_dissector::UnknownDissector
};

/// Format dissectors in order of detection preference; tagged and structured formats come before the MPEG sync check
const DISSECTORS: [&dyn DetectableDissector; 4] = [&Id3v23Dissector, &Id3v24Dissector, &IsobmffDissector, &MpegAudioDissector];

/// Builder for creating the appropriate dissector based on file content
pub struct DissectorBuilder;

impl DissectorBuilder
{
    /// Returns the dissector for `format`, or detects it from the content of `source`
    ///
    /// Falls back to the unknown-format dissector when no format matches, including sources too short for any format.
    /// The source is rewound to its start.
    ///
    /// # Errors
    ///
    /// Returns an error if seeking or reading the source fails
    pub fn build_for_file(&self, source: &mut dyn ReadSeek, format: Option<FormatOverride>) -> Result<&'static dyn MediaDissector>
    {
        let dissector: &'static dyn MediaDissector = match format
        {
            | Some(FormatOverride::Id3v23) => &Id3v23Dissector,
            | Some(FormatOverride::Id3v24) => &Id3v24Dissector,
            | Some(FormatOverride::Isobmff) => &IsobmffDissector,
            | None => Self::detect(source)?
        };
        source.seek(SeekFrom::Start(0))?;
        Ok(dissector)
    }

    /// Returns the first dissector whose format `source` holds, or the unknown-format dissector
    fn detect(source: &mut dyn ReadSeek) -> Result<&'static dyn MediaDissector>
    {
        for dissector in DISSECTORS
        {
            source.seek(SeekFrom::Start(0))?;
            if dissector.can_handle(source)? == true
            {
                return Ok(dissector);
            }
        }
        Ok(&UnknownDissector)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;
    use crate::test_fixtures::{ftyp, id3_frame, id3_tag, isobmff_box, raw_box_header, sample_id3_tag, sample_isobmff_file};

    /// Returns the media type detected for `bytes`
    fn detect(bytes: &[u8]) -> &'static str
    {
        DissectorBuilder.build_for_file(&mut Cursor::new(bytes), None).unwrap().media_type()
    }

    #[test]
    fn test_samples_are_detected()
    {
        assert_eq!(detect(&sample_isobmff_file()), "ISOBMFF");
        assert_eq!(detect(&sample_id3_tag(3)), "ID3v2.3");
        assert_eq!(detect(&sample_id3_tag(4)), "ID3v2.4");
    }

    #[test]
    fn test_ten_byte_empty_tag_is_detected()
    {
        // Review probe id3-tenbytes: previously failed with UnexpectedEof before detection
        assert_eq!(detect(&id3_tag(4, 0, &[])), "ID3v2.4");
        assert_eq!(detect(&id3_tag(3, 0, &[])), "ID3v2.3");
    }

    #[test]
    fn test_any_ftyp_brand_is_detected()
    {
        // Review probe unknown-brand: avif was Unknown because of a brand allowlist
        assert_eq!(detect(&isobmff_box(b"ftyp", b"avif\0\0\0\0mif1")), "ISOBMFF");
    }

    #[test]
    fn test_ftyp_after_skippable_boxes_is_detected()
    {
        // Review probe leading-free
        assert_eq!(detect(&[isobmff_box(b"free", &[]), ftyp()].concat()), "ISOBMFF");
        assert_eq!(detect(&[isobmff_box(b"wide", &[]), isobmff_box(b"mdat", &[0; 64]), isobmff_box(b"moov", &[])].concat()), "ISOBMFF");
    }

    #[test]
    fn test_extended_size_ftyp_is_detected()
    {
        let bytes = [raw_box_header(1, b"ftyp", Some(28)), b"isom\0\0\0\0isom".to_vec()].concat();
        assert_eq!(detect(&bytes), "ISOBMFF");
    }

    #[test]
    fn test_fragment_segment_is_detected()
    {
        let segment = [isobmff_box(b"styp", b"msdh\0\0\0\0msdh"), isobmff_box(b"moof", &isobmff_box(b"mfhd", &[0; 8]))].concat();
        assert_eq!(detect(&segment), "ISOBMFF");
        assert_eq!(detect(&isobmff_box(b"moof", &[])), "ISOBMFF");
    }

    #[test]
    fn test_mpeg_audio_without_tag_is_not_id3()
    {
        assert_eq!(detect(&[0xFF, 0xFB, 0x90, 0x64, 0, 0]), "MPEG audio");
    }

    #[test]
    fn test_unrelated_data_is_unknown()
    {
        for bytes in [
            &b""[..],
            b"ID3",
            b"ftyp",
            &[0, 0, 0, 8, b'f', b't', b'y'],
            &isobmff_box(b"abcd", &[0; 8]),
            &[isobmff_box(b"free", &[]), isobmff_box(b"zzzz", &[]), ftyp()].concat(),
            &isobmff_box(b"free", &[]).repeat(5),
            &raw_box_header(100, b"ftyp", None),
            b"ID3\x02\x00\x00\x00\x00\x00\x00",
            b"plain text, not media"
        ]
        {
            assert_eq!(detect(bytes), "Unknown", "{:02X?}", bytes);
        }
    }

    #[test]
    fn test_format_override_skips_detection()
    {
        let bytes = id3_tag(4, 0, &id3_frame(4, b"TIT2", b"\x03t"));
        let dissector = DissectorBuilder.build_for_file(&mut Cursor::new(&bytes), Some(FormatOverride::Isobmff)).unwrap();
        assert_eq!(dissector.media_type(), "ISOBMFF");
        let dissector = DissectorBuilder.build_for_file(&mut Cursor::new(&bytes), Some(FormatOverride::Id3v23)).unwrap();
        assert_eq!(dissector.name(), "ID3v2.3 Dissector");
        let dissector = DissectorBuilder.build_for_file(&mut Cursor::new(&bytes), Some(FormatOverride::Id3v24)).unwrap();
        assert_eq!(dissector.name(), "ID3v2.4 Dissector");
    }
}
