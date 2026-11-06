//! Reading and display shared by ISOBMFF table boxes: a FullBox header, an entry count and fixed-size records

use std::fmt;

use anyhow::anyhow;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader};

/// Number of table entries shown before the remainder is summarized
pub const SHOWN_ENTRIES: usize = 10;

/// Reads the FullBox header and 32-bit entry count of a table box
///
/// `record_len` gives the size of one record for a version. The records are checked to fit in the payload before
/// anything is allocated, so a corrupt count cannot cause a large allocation. Returns the header, the entry count and a
/// reader positioned at the first record.
///
/// # Errors
///
/// Returns an error if the header or count is truncated, the version is not in `versions`, or the records do not fit
pub fn read_table_header<'a>(data: &'a [u8], box_type: &str, versions: &[u8], record_len: fn(u8) -> usize) -> Result<(FullBoxHeader, u32, ByteReader<'a>)>
{
    let mut reader = ByteReader::new(data);
    let header = FullBoxHeader::read(&mut reader, box_type, versions)?;
    let count = reader.u32()?;
    check_records_fit(&reader, u64::from(count) * record_len(header.version) as u64, count)?;
    Ok((header, count, reader))
}

/// Checks that `needed` bytes for `count` entries remain in `reader`
///
/// # Errors
///
/// Returns an error if fewer than `needed` bytes remain
pub fn check_records_fit(reader: &ByteReader, needed: u64, count: u32) -> Result<()>
{
    if needed > reader.remaining() as u64
    {
        return Err(anyhow!("{} entries need {} bytes, but only {} remain", count, needed, reader.remaining()));
    }
    Ok(())
}

/// Records a problem if bytes remain after the last record
pub fn check_no_trailing_bytes(reader: &ByteReader, problems: &mut Vec<String>)
{
    if reader.remaining() > 0
    {
        problems.push(format!("{} trailing bytes after the last entry", reader.remaining()));
    }
}

/// Writes the first [`SHOWN_ENTRIES`] entries of a table, one per line, followed by how many were not shown
pub fn write_entries<T>(f: &mut fmt::Formatter<'_>, entries: &[T], format_entry: impl Fn(&T) -> String) -> fmt::Result
{
    for (index, entry) in entries.iter().take(SHOWN_ENTRIES).enumerate()
    {
        writeln!(f, "  [{}] {}", index + 1, format_entry(entry))?;
    }
    if entries.len() > SHOWN_ENTRIES
    {
        writeln!(f, "  ... {} more", entries.len() - SHOWN_ENTRIES)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_read_table_header_checks_records_before_allocation()
    {
        let mut payload = vec![0, 0, 0, 0, 0, 0, 0, 2];
        payload.extend([0; 16]);
        let (header, count, reader) = read_table_header(&payload, "stts", &[0], |_| 8).unwrap();
        assert_eq!((header.version, count, reader.remaining()), (0, 2, 16));

        assert!(read_table_header(&payload[..23], "stts", &[0], |_| 8).is_err());
        assert!(read_table_header(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], "stco", &[0], |_| 8).is_err());
    }

    #[test]
    fn test_check_no_trailing_bytes()
    {
        let mut problems = Vec::new();
        check_no_trailing_bytes(&ByteReader::new(&[]), &mut problems);
        check_no_trailing_bytes(&ByteReader::new(&[1, 2]), &mut problems);
        assert_eq!(problems, ["2 trailing bytes after the last entry"]);
    }
}
