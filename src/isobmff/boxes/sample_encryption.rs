use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        fourcc::FourCc,
        table::{check_no_trailing_bytes, write_entries}
    }
};

/// senc flag: every sample record lists its clear and protected subsamples
const USE_SUBSAMPLE_ENCRYPTION: u32 = 0x00_0002;

/// One subsample: clear bytes followed by protected bytes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subsample
{
    pub clear_bytes:     u16,
    pub protected_bytes: u32
}

/// Encryption parameters of one sample
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedSample
{
    pub iv:         Vec<u8>,
    pub subsamples: Vec<Subsample>
}

impl EncryptedSample
{
    /// Returns the number of bytes the subsamples cover
    pub fn subsample_bytes(&self) -> u64
    {
        self.subsamples.iter().map(|subsample| u64::from(subsample.clear_bytes) + u64::from(subsample.protected_bytes)).sum()
    }

    /// Returns the size of this record in `senc`, which `saiz` must declare
    pub fn record_len(&self, with_subsamples: bool) -> u64
    {
        self.iv.len() as u64 +
            if with_subsamples == true
            {
                2 + 6 * self.subsamples.len() as u64
            }
            else
            {
                0
            }
    }
}

/// Sample Encryption Box (senc): the IV and subsample layout of each sample of a protected track
///
/// The IV size is not stored in the box; it comes from the track's `tenc`. The walker decodes the header, and the
/// records are decoded once the track is known.
#[derive(Debug, Clone)]
pub struct SampleEncryptionBox
{
    pub version:      u8,
    pub flags:        u32,
    pub sample_count: u32,
    /// Per-sample IV size the records were decoded with, once known
    pub iv_size:      Option<u8>,
    pub samples:      Vec<EncryptedSample>,
    /// Length of the undecoded records
    pub records_len:  usize
}

impl SampleEncryptionBox
{
    /// Parse the senc header: version, flags and sample count; the records stay undecoded
    ///
    /// Undefined flags are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the header is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        Self::read_header(data, problems).map(|(senc, _)| senc)
    }

    /// Reads the senc header and returns it with a reader positioned at the first record
    fn read_header<'a>(data: &'a [u8], problems: &mut Vec<String>) -> Result<(Self, ByteReader<'a>)>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "senc", &[0])?;
        let sample_count = reader.u32()?;
        if flags & !USE_SUBSAMPLE_ENCRYPTION != 0
        {
            problems.push(format!("undefined senc flags 0x{:06X} are set", flags & !USE_SUBSAMPLE_ENCRYPTION));
        }
        let senc = SampleEncryptionBox { version, flags, sample_count, iv_size: None, samples: Vec::new(), records_len: reader.remaining() };
        Ok((senc, reader))
    }

    /// Parse the whole senc box, decoding the records with per-sample IVs of `iv_size` bytes
    ///
    /// Undefined flags and bytes after the records are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the records do not fit in the payload, or an unsupported-version error
    pub fn parse_with_iv_size(data: &[u8], iv_size: u8, problems: &mut Vec<String>) -> Result<Self>
    {
        let (mut senc, mut reader) = Self::read_header(data, problems)?;
        let with_subsamples = senc.uses_subsamples();
        let min_record = u64::from(iv_size) +
            if with_subsamples == true
            {
                2
            }
            else
            {
                0
            };
        reader.check_records_fit(u64::from(senc.sample_count) * min_record, senc.sample_count)?;

        // Records without IV and subsamples take no bytes; they are not materialized, so a count alone allocates nothing
        let record_count = if min_record == 0
        {
            0
        }
        else
        {
            senc.sample_count
        };
        senc.samples = (0..record_count)
            .map(|_| {
                let iv = reader.bytes(usize::from(iv_size))?.to_vec();
                let subsamples = if with_subsamples == true
                {
                    let count = u16::from_be_bytes(reader.array()?);
                    reader.records(u32::from(count), 6)?.map(|mut record| Subsample { clear_bytes: record.u16(), protected_bytes: record.u32() }).collect()
                }
                else
                {
                    Vec::new()
                };
                Ok(EncryptedSample { iv, subsamples })
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        senc.iv_size = Some(iv_size);
        senc.records_len = 0;
        Ok(senc)
    }

    /// Returns whether the records list subsamples
    pub fn uses_subsamples(&self) -> bool
    {
        self.flags & USE_SUBSAMPLE_ENCRYPTION != 0
    }
}

impl fmt::Display for SampleEncryptionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Subsample Encryption: {}", self.uses_subsamples())?;
        writeln!(f, "Sample Count: {}", self.sample_count)?;
        let Some(iv_size) = self.iv_size
        else
        {
            return writeln!(f, "Records: {} bytes (not decoded: the IV size comes from a 'tenc' box that was not found for this track)", self.records_len);
        };
        writeln!(f, "Per-Sample IV Size: {} bytes", iv_size)?;
        if self.samples.is_empty() == true && self.sample_count > 0
        {
            return writeln!(f, "Records: none (no per-sample IVs and no subsamples)");
        }
        write_entries(f, &self.samples, |sample| {
            let iv: String = sample.iv.iter().map(|byte| format!("{:02X}", byte)).collect();
            let mut text = if iv.is_empty() == true
            {
                "no IV".to_string()
            }
            else
            {
                format!("IV {}", iv)
            };
            if self.uses_subsamples() == true
            {
                let ranges: Vec<String> = sample.subsamples.iter().map(|subsample| format!("{}+{}", subsample.clear_bytes, subsample.protected_bytes)).collect();
                text.push_str(&format!(", subsamples (clear+protected): {}", ranges.join(", ")));
            }
            text
        })
    }
}

/// Reads the auxiliary information type and parameter that flag 0x000001 announces
fn read_aux_info_type(reader: &mut ByteReader, flags: u32) -> Result<Option<(FourCc, u32)>>
{
    if flags & 1 != 0
    {
        Ok(Some((FourCc(reader.array()?), reader.u32()?)))
    }
    else
    {
        Ok(None)
    }
}

/// Writes the auxiliary information type line, if the box names one
fn write_aux_info_type(f: &mut fmt::Formatter<'_>, aux_info: Option<&(FourCc, u32)>) -> fmt::Result
{
    match aux_info
    {
        | Some((aux_type, parameter)) => writeln!(f, "Aux Info Type: '{}', parameter {}", aux_type, parameter),
        | None => Ok(())
    }
}

/// Sample Auxiliary Information Sizes Box (saiz)
#[derive(Debug, Clone)]
pub struct SampleAuxInfoSizesBox
{
    pub version:      u8,
    pub aux_info:     Option<(FourCc, u32)>,
    /// Size shared by all samples; 0 when every sample has its own size
    pub default_size: u8,
    pub sample_count: u32,
    pub sizes:        Vec<u8>
}

impl SampleAuxInfoSizesBox
{
    /// Parse saiz (Sample Auxiliary Information Sizes) box; per-sample sizes follow only when the default size is 0
    ///
    /// Bytes after the sizes are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the sizes do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "saiz", &[0])?;
        let aux_info = read_aux_info_type(&mut reader, flags)?;
        let default_size = reader.u8()?;
        let sample_count = reader.u32()?;
        let sizes = if default_size == 0
        {
            reader.table(u64::from(sample_count), sample_count)?.to_vec()
        }
        else
        {
            Vec::new()
        };
        check_no_trailing_bytes(&reader, problems);
        Ok(SampleAuxInfoSizesBox { version, aux_info, default_size, sample_count, sizes })
    }

    /// Returns the declared size of sample `index`
    pub fn size_of(&self, index: usize) -> Option<u8>
    {
        if self.default_size != 0
        {
            Some(self.default_size)
        }
        else
        {
            self.sizes.get(index).copied()
        }
    }
}

impl fmt::Display for SampleAuxInfoSizesBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        write_aux_info_type(f, self.aux_info.as_ref())?;
        writeln!(f, "Sample Count: {}", self.sample_count)?;
        if self.default_size != 0
        {
            writeln!(f, "Default Sample Info Size: {} bytes", self.default_size)
        }
        else
        {
            write_entries(f, &self.sizes, |size| format!("{} bytes", size))
        }
    }
}

/// Sample Auxiliary Information Offsets Box (saio)
#[derive(Debug, Clone)]
pub struct SampleAuxInfoOffsetsBox
{
    pub version:  u8,
    pub aux_info: Option<(FourCc, u32)>,
    /// Offsets of the information; in a track fragment relative to its base data offset, otherwise in the file
    pub offsets:  Vec<u64>
}

impl SampleAuxInfoOffsetsBox
{
    /// Parse saio (Sample Auxiliary Information Offsets) box; offsets are 32 bits wide in version 0 and 64 in version 1
    ///
    /// Bytes after the offsets are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the offsets do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "saio", &[0, 1])?;
        let aux_info = read_aux_info_type(&mut reader, flags)?;
        let count = reader.u32()?;
        let width = if version == 1
        {
            8
        }
        else
        {
            4
        };
        let offsets = reader.records(count, width)?.map(|mut record| record.versioned_u64(version)).collect();
        check_no_trailing_bytes(&reader, problems);
        Ok(SampleAuxInfoOffsetsBox { version, aux_info, offsets })
    }
}

impl fmt::Display for SampleAuxInfoOffsetsBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        write_aux_info_type(f, self.aux_info.as_ref())?;
        writeln!(f, "Entry Count: {}", self.offsets.len())?;
        write_entries(f, &self.offsets, |offset| format!("0x{:08X}", offset))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a senc payload with subsample flag `flags` and `records` for `count` samples
    fn senc(flags: u8, count: u32, records: &[u8]) -> Vec<u8>
    {
        [&[0, 0, 0, flags][..], &count.to_be_bytes(), records].concat()
    }

    #[test]
    fn test_senc_header_then_records()
    {
        let records = [&[1, 2, 3, 4, 5, 6, 7, 8][..], &[0, 2], &[0, 5, 0, 0, 0, 100], &[0, 3, 0, 0, 0, 0], &[9; 8], &[0, 0]].concat();
        let mut problems = Vec::new();
        let header = SampleEncryptionBox::parse(&senc(2, 2, &records), &mut problems).unwrap();
        assert_eq!((header.sample_count, header.iv_size, header.records_len), (2, None, 32));
        assert!(header.to_string().contains("not decoded"));

        let full = SampleEncryptionBox::parse_with_iv_size(&senc(2, 2, &records), 8, &mut problems).unwrap();
        assert_eq!(full.samples[0].subsamples, [Subsample { clear_bytes: 5, protected_bytes: 100 }, Subsample { clear_bytes: 3, protected_bytes: 0 }]);
        assert_eq!((full.samples[0].subsample_bytes(), full.samples[0].record_len(true), full.samples[1].record_len(true)), (108, 22, 10));
        assert!(problems.is_empty());

        assert!(SampleEncryptionBox::parse_with_iv_size(&senc(2, 2, &records[..31]), 8, &mut Vec::new()).is_err());
        assert!(SampleEncryptionBox::parse_with_iv_size(&senc(0, u32::MAX, &[]), 16, &mut Vec::new()).is_err());
        let empty = SampleEncryptionBox::parse_with_iv_size(&senc(0, u32::MAX, &[]), 0, &mut problems).unwrap();
        assert_eq!((empty.sample_count, empty.samples.len()), (u32::MAX, 0));
        let ivs_only = SampleEncryptionBox::parse_with_iv_size(&senc(0, 2, &[1; 16]), 8, &mut problems).unwrap();
        assert_eq!(ivs_only.samples[1].iv, [1; 8]);
        SampleEncryptionBox::parse(&senc(5, 0, &[]), &mut problems).unwrap();
        assert_eq!(problems, ["undefined senc flags 0x000005 are set"]);
    }

    #[test]
    fn test_saiz_and_saio()
    {
        let mut problems = Vec::new();
        let shared = SampleAuxInfoSizesBox::parse(&[0, 0, 0, 0, 16, 0, 0, 0, 3], &mut problems).unwrap();
        assert_eq!((shared.size_of(2), shared.size_of(9)), (Some(16), Some(16)));
        let typed = SampleAuxInfoSizesBox::parse(&[&[0, 0, 0, 1][..], b"cenc", &[0, 0, 0, 0], &[0, 0, 0, 0, 2, 22, 10]].concat(), &mut problems).unwrap();
        assert_eq!((typed.aux_info.map(|(aux, _)| aux), typed.size_of(1), typed.size_of(2)), (Some(FourCc(*b"cenc")), Some(10), None));
        assert!(SampleAuxInfoSizesBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 3, 1], &mut Vec::new()).is_err());

        let v0 = SampleAuxInfoOffsetsBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0x50], &mut problems).unwrap();
        assert_eq!(v0.offsets, [0x50]);
        let v1 = SampleAuxInfoOffsetsBox::parse(&[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(v1.offsets, [1 << 32]);
        assert!(problems.is_empty());
        assert!(SampleAuxInfoOffsetsBox::parse(&[1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_record_len_counts_subsamples_only_when_listed()
    {
        let sample = EncryptedSample { iv: vec![0; 8], subsamples: vec![Subsample { clear_bytes: 1, protected_bytes: 2 }] };
        assert_eq!((sample.record_len(true), sample.record_len(false), sample.subsample_bytes()), (16, 8, 3));
    }

    #[test]
    fn test_senc_truncated_header_is_error()
    {
        let payload = senc(2, 1, &[]);
        for len in 0..payload.len()
        {
            assert!(SampleEncryptionBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
            assert!(SampleEncryptionBox::parse_with_iv_size(&payload[..len], 0, &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_senc_records_overrunning_the_payload_are_errors()
    {
        // The second record's IV, subsample count or subsamples run past the payload
        let first = [&[1; 8][..], &[0, 1], &[0, 1, 0, 0, 0, 2]].concat();
        let cases = [
            (&[2; 7][..], "Need 8 bytes at offset 24, only 7 remain"),
            (&[2; 9], "Need 2 bytes at offset 32, only 1 remain"),
            (&[2; 10], "514 entries need 3084 bytes, but only 0 remain")
        ];
        for (rest, message) in cases
        {
            let error = SampleEncryptionBox::parse_with_iv_size(&senc(2, 2, &[&first[..], rest].concat()), 8, &mut Vec::new()).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
        let error = SampleEncryptionBox::parse_with_iv_size(&senc(2, 1, &[&[1; 8][..], &[0, 2], &[0; 6]].concat()), 8, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "2 entries need 12 bytes, but only 6 remain");
    }

    #[test]
    fn test_senc_display_without_tenc()
    {
        let header = SampleEncryptionBox::parse(&senc(2, 3, &[0; 5]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&header),
            "Version: 0\nSubsample Encryption: true\nSample Count: 3\nRecords: 5 bytes (not decoded: the IV size comes from a 'tenc' box that was not found for this \
             track)\n"
        );
    }

    #[test]
    fn test_senc_display_with_ivs_and_subsamples()
    {
        let records = [&[0xAB; 8][..], &[0, 2], &[0, 5, 0, 0, 0, 100], &[0, 3, 0, 0, 0, 0]].concat();
        let full = SampleEncryptionBox::parse_with_iv_size(&senc(2, 1, &records), 8, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&full),
            "Version: 0\nSubsample Encryption: true\nSample Count: 1\nPer-Sample IV Size: 8 bytes\n\x20 [1] IV ABABABABABABABAB, subsamples (clear+protected): \
             5+100, 3+0\n"
        );
    }

    #[test]
    fn test_senc_display_without_ivs()
    {
        let subsamples_only = SampleEncryptionBox::parse_with_iv_size(&senc(2, 1, &[0, 1, 0, 4, 0, 0, 0, 12]), 0, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&subsamples_only),
            "Version: 0\nSubsample Encryption: true\nSample Count: 1\nPer-Sample IV Size: 0 bytes\n  [1] no IV, subsamples (clear+protected): 4+12\n"
        );
        let no_records = SampleEncryptionBox::parse_with_iv_size(&senc(0, 2, &[]), 0, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&no_records),
            "Version: 0\nSubsample Encryption: false\nSample Count: 2\nPer-Sample IV Size: 0 bytes\nRecords: none (no per-sample IVs and no subsamples)\n"
        );
        let no_samples = SampleEncryptionBox::parse_with_iv_size(&senc(0, 0, &[]), 0, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&no_samples), "Version: 0\nSubsample Encryption: false\nSample Count: 0\nPer-Sample IV Size: 0 bytes\n");
    }

    #[test]
    fn test_senc_display_ivs_only()
    {
        let mut problems = Vec::new();
        let ivs_only = SampleEncryptionBox::parse_with_iv_size(&senc(0, 1, &[1, 2, 3, 4, 5, 6, 7, 8, 9]), 8, &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry"]);
        assert_eq!(
            display_with_failures(&ivs_only),
            "Version: 0\nSubsample Encryption: false\nSample Count: 1\nPer-Sample IV Size: 8 bytes\n  [1] IV 0102030405060708\n"
        );
    }

    #[test]
    fn test_saiz_truncated_fields_are_errors()
    {
        let payload = [&[0, 0, 0, 1][..], b"cenc", &[0, 0, 0, 0], &[0, 0, 0, 0, 2, 22, 10]].concat();
        for len in 0..payload.len()
        {
            assert!(SampleAuxInfoSizesBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_saiz_display()
    {
        let typed = SampleAuxInfoSizesBox::parse(&[&[0, 0, 0, 1][..], b"cenc", &[0, 0, 0, 7], &[0, 0, 0, 0, 2, 22, 10]].concat(), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&typed), "Version: 0\nAux Info Type: 'cenc', parameter 7\nSample Count: 2\n  [1] 22 bytes\n  [2] 10 bytes\n");
        let shared = SampleAuxInfoSizesBox::parse(&[0, 0, 0, 0, 16, 0, 0, 0, 3], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&shared), "Version: 0\nSample Count: 3\nDefault Sample Info Size: 16 bytes\n");
    }

    #[test]
    fn test_saio_truncated_fields_are_errors()
    {
        let payload = [&[1, 0, 0, 1][..], b"cenc", &[0, 0, 0, 0], &[0, 0, 0, 1], &[0, 0, 0, 0, 0, 0, 0, 0x50]].concat();
        for len in 0..payload.len()
        {
            assert!(SampleAuxInfoOffsetsBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_saio_display()
    {
        let mut problems = Vec::new();
        let saio = SampleAuxInfoOffsetsBox::parse(&[&[0, 0, 0, 1][..], b"cbcs", &[0, 0, 0, 1], &[0, 0, 0, 1, 0, 0, 0, 0x50, 0]].concat(), &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry"]);
        assert_eq!(display_with_failures(&saio), "Version: 0\nAux Info Type: 'cbcs', parameter 1\nEntry Count: 1\n  [1] 0x00000050\n");
    }
}
