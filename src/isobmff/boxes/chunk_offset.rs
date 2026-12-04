use std::fmt;

use crate::{
    Result,
    isobmff::table::{check_no_trailing_bytes, read_table, write_entries}
};

/// Chunk Offset Box: `stco` with 32-bit or `co64` with 64-bit file offsets
#[derive(Debug, Clone)]
pub struct ChunkOffsetBox
{
    pub version:     u8,
    /// Width of each offset field: 32 for `stco`, 64 for `co64`
    pub offset_bits: u8,
    pub offsets:     Vec<u64>
}

impl ChunkOffsetBox
{
    /// Parse stco (32-bit Chunk Offset) box
    ///
    /// # Errors
    ///
    /// Returns an error if the declared offsets do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        Self::parse_with_width(data, 32, problems)
    }

    /// Parse co64 (64-bit Chunk Offset) box
    ///
    /// # Errors
    ///
    /// Returns an error if the declared offsets do not fit in the payload, or an unsupported-version error
    pub fn parse_64(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        Self::parse_with_width(data, 64, problems)
    }

    /// Reads a chunk offset table with `offset_bits`-wide offsets; bytes after the table are recorded in `problems`
    fn parse_with_width(data: &[u8], offset_bits: u8, problems: &mut Vec<String>) -> Result<Self>
    {
        let (box_type, record_len): (&str, fn(u8) -> usize) = if offset_bits == 64
        {
            ("co64", |_| 8)
        }
        else
        {
            ("stco", |_| 4)
        };
        let (header, records, reader) = read_table(data, box_type, &[0], record_len)?;
        let offsets = records
            .map(|mut record| {
                if offset_bits == 64
                {
                    record.u64()
                }
                else
                {
                    u64::from(record.u32())
                }
            })
            .collect();
        check_no_trailing_bytes(&reader, problems);
        Ok(ChunkOffsetBox { version: header.version, offset_bits, offsets })
    }
}

impl fmt::Display for ChunkOffsetBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} chunk offsets ({}-bit)", self.offsets.len(), self.offset_bits)?;
        write_entries(f, &self.offsets, |offset| format!("0x{:08X}", offset))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_stco_and_co64_offsets()
    {
        let mut problems = Vec::new();
        let stco = ChunkOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 8, 0, 0, 1, 0], &mut problems).unwrap();
        assert_eq!(stco.offsets, [8, 256]);
        let co64 = ChunkOffsetBox::parse_64(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(co64.offsets, [1 << 32]);
        assert!(problems.is_empty());

        assert!(ChunkOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 8], &mut Vec::new()).is_err());
        assert!(ChunkOffsetBox::parse_64(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_display_lists_offsets_with_width()
    {
        let stco = ChunkOffsetBox::parse(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 8, 0, 0, 1, 0], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&stco), "Version: 0\nEntry Count: 2 chunk offsets (32-bit)\n  [1] 0x00000008\n  [2] 0x00000100\n");
    }
}
