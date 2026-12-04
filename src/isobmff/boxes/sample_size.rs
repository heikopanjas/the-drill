use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, write_entries}
    }
};

/// Sample Size Box (stsz) or Compact Sample Size Box (stz2)
#[derive(Debug, Clone)]
pub struct SampleSizeBox
{
    pub version:      u8,
    /// Size shared by all samples; 0 when every sample has its own size
    pub sample_size:  u32,
    pub sample_count: u32,
    /// Bits per entry of a compact `stz2` table: 4, 8 or 16
    pub field_size:   Option<u8>,
    /// Per-sample sizes; empty when all samples share `sample_size`
    pub entry_sizes:  Vec<u32>
}

impl SampleSizeBox
{
    /// Parse stsz (Sample Size) box
    ///
    /// A table of per-sample sizes follows only when the shared sample size is 0; bytes after the last field are
    /// recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fixed fields or the declared sizes are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "stsz", &[0])?.version;
        let sample_size = reader.u32()?;
        let sample_count = reader.u32()?;

        let entry_sizes = if sample_size == 0
        {
            reader.records(sample_count, 4)?.map(|mut record| record.u32()).collect()
        }
        else
        {
            Vec::new()
        };
        check_no_trailing_bytes(&reader, problems);

        Ok(SampleSizeBox { version, sample_size, sample_count, field_size: None, entry_sizes })
    }

    /// Parse stz2 (Compact Sample Size) box
    ///
    /// Sizes are packed in 4, 8 or 16-bit fields, two 4-bit fields per byte with the first in the high nibble; bytes after
    /// the table, including the padding nibble of an odd 4-bit table if non-zero, are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the field size is not 4, 8 or 16, the table is truncated, or an unsupported-version error
    pub fn parse_compact(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "stz2", &[0])?.version;
        reader.skip(3)?; // reserved
        let field_size = reader.u8()?;
        let sample_count = reader.u32()?;

        if matches!(field_size, 4 | 8 | 16) == false
        {
            return Err(anyhow!("stz2 field size {} is not 4, 8 or 16", field_size));
        }
        let table_len = (u64::from(sample_count) * u64::from(field_size)).div_ceil(8);
        let table = reader.table(table_len, sample_count)?;

        let entry_sizes: Vec<u32> = match field_size
        {
            | 4 => table.iter().flat_map(|&byte| [u32::from(byte >> 4), u32::from(byte & 0x0F)]).take(sample_count as usize).collect(),
            | 8 => table.iter().map(|&byte| u32::from(byte)).collect(),
            | _ => table.as_chunks::<2>().0.iter().map(|&pair| u32::from(u16::from_be_bytes(pair))).collect()
        };
        if field_size == 4 && sample_count % 2 == 1 && table.last().is_some_and(|&byte| byte & 0x0F != 0)
        {
            problems.push("the padding nibble after the last 4-bit size is not zero".to_string());
        }
        check_no_trailing_bytes(&reader, problems);

        Ok(SampleSizeBox { version, sample_size: 0, sample_count, field_size: Some(field_size), entry_sizes })
    }

    /// Returns the total size of all samples in bytes
    pub fn total_bytes(&self) -> u64
    {
        if self.sample_size != 0
        {
            u64::from(self.sample_size) * u64::from(self.sample_count)
        }
        else
        {
            self.entry_sizes.iter().map(|&size| u64::from(size)).sum()
        }
    }
}

impl fmt::Display for SampleSizeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        if let Some(field_size) = self.field_size
        {
            writeln!(f, "Field Size: {} bits (compact)", field_size)?;
        }
        if self.sample_size == 0
        {
            writeln!(f, "Sample Size: Variable")?;
            writeln!(f, "Sample Count: {} (with individual sizes)", self.sample_count)?;
        }
        else
        {
            writeln!(f, "Sample Size: {} bytes (constant)", self.sample_size)?;
            writeln!(f, "Sample Count: {}", self.sample_count)?;
        }
        writeln!(f, "Total Size: {} bytes", self.total_bytes())?;
        write_entries(f, &self.entry_sizes, |size| format!("{} bytes", size))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_stsz_constant_and_variable()
    {
        let mut problems = Vec::new();
        let constant = SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 3], &mut problems).unwrap();
        assert_eq!((constant.total_bytes(), constant.entry_sizes.len()), (12, 0));

        let variable = SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 5, 0, 0, 0, 7], &mut problems).unwrap();
        assert_eq!((variable.entry_sizes.clone(), variable.total_bytes()), (vec![5, 7], 12));
        assert!(problems.is_empty());

        // A constant size with a table present leaves trailing bytes
        SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 4], &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn test_stsz_huge_count_errors_without_allocation()
    {
        assert!(SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_stz2_field_sizes()
    {
        let mut problems = Vec::new();
        let header = |field_size: u8, count: u32| [&[0, 0, 0, 0, 0, 0, 0, field_size][..], &count.to_be_bytes()].concat();

        let four = SampleSizeBox::parse_compact(&[header(4, 3), vec![0x12, 0x30]].concat(), &mut problems).unwrap();
        assert_eq!(four.entry_sizes, [1, 2, 3]);
        let eight = SampleSizeBox::parse_compact(&[header(8, 2), vec![9, 10]].concat(), &mut problems).unwrap();
        assert_eq!(eight.entry_sizes, [9, 10]);
        let sixteen = SampleSizeBox::parse_compact(&[header(16, 1), vec![0x01, 0x00]].concat(), &mut problems).unwrap();
        assert_eq!((sixteen.entry_sizes.clone(), sixteen.total_bytes()), (vec![256], 256));
        assert!(problems.is_empty());

        SampleSizeBox::parse_compact(&[header(4, 1), vec![0x1F]].concat(), &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
        assert!(SampleSizeBox::parse_compact(&header(12, 0), &mut Vec::new()).is_err());
        assert!(SampleSizeBox::parse_compact(&[header(16, 2), vec![0; 3]].concat(), &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_fixed_fields_error()
    {
        let stsz = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 5];
        for len in 0..stsz.len()
        {
            assert!(SampleSizeBox::parse(&stsz[..len], &mut Vec::new()).is_err(), "stsz length {}", len);
        }
        let stz2 = [0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 1, 5];
        for len in 0..stz2.len()
        {
            assert!(SampleSizeBox::parse_compact(&stz2[..len], &mut Vec::new()).is_err(), "stz2 length {}", len);
        }
    }

    #[test]
    fn test_even_4_bit_table_has_no_padding_nibble()
    {
        let mut problems = Vec::new();
        let four = SampleSizeBox::parse_compact(&[0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 2, 0x12], &mut problems).unwrap();
        assert_eq!(four.entry_sizes, [1, 2]);
        assert!(problems.is_empty());
    }

    #[test]
    fn test_display_constant_size()
    {
        let constant = SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 3], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&constant), "Version: 0\nSample Size: 4 bytes (constant)\nSample Count: 3\nTotal Size: 12 bytes\n");
    }

    #[test]
    fn test_display_variable_and_compact_sizes()
    {
        let variable = SampleSizeBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 5, 0, 0, 0, 7], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&variable),
            "Version: 0\nSample Size: Variable\nSample Count: 2 (with individual sizes)\nTotal Size: 12 bytes\n  [1] 5 bytes\n  [2] 7 bytes\n"
        );
        let compact = SampleSizeBox::parse_compact(&[0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 1, 9], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&compact),
            "Version: 0\nField Size: 8 bits (compact)\nSample Size: Variable\nSample Count: 1 (with individual sizes)\nTotal Size: 9 bytes\n  [1] 9 bytes\n"
        );
    }
}
