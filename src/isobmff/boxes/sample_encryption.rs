use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        fourcc::FourCc,
        table::{check_no_trailing_bytes, check_records_fit, write_entries}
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
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "senc", &[0])?;
        let sample_count = reader.u32()?;
        if flags & !USE_SUBSAMPLE_ENCRYPTION != 0
        {
            problems.push(format!("undefined senc flags 0x{:06X} are set", flags & !USE_SUBSAMPLE_ENCRYPTION));
        }
        Ok(SampleEncryptionBox { version, flags, sample_count, iv_size: None, samples: Vec::new(), records_len: reader.remaining() })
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
        let mut senc = Self::parse(data, problems)?;
        let mut reader = ByteReader::new(data);
        reader.skip(8)?;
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
        check_records_fit(&reader, u64::from(senc.sample_count) * min_record, senc.sample_count)?;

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
                    check_records_fit(&reader, u64::from(count) * 6, u32::from(count))?;
                    (0..count)
                        .map(|_| Ok(Subsample { clear_bytes: u16::from_be_bytes(reader.array()?), protected_bytes: reader.u32()? }))
                        .collect::<Result<Vec<_>>>()?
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
            check_records_fit(&reader, u64::from(sample_count), sample_count)?;
            reader.bytes(sample_count as usize)?.to_vec()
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
        check_records_fit(&reader, u64::from(count) * width, count)?;
        let offsets = (0..count)
            .map(|_| {
                if version == 1
                {
                    reader.u64()
                }
                else
                {
                    reader.u32().map(u64::from)
                }
            })
            .collect::<Result<Vec<_>>>()?;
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
mod tests
{
    use super::*;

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
}
