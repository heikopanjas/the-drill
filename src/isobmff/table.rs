//! Reading and display shared by ISOBMFF table boxes: a FullBox header, an entry count and fixed-size records

use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::fields::FullBoxHeader, record::Records};

/// Number of table entries shown before the remainder is summarized
pub const SHOWN_ENTRIES: usize = 10;

/// Reads the FullBox header, the 32-bit entry count and the fixed-size records of a table box
///
/// `record_len` gives the size of one record for a version. The records are checked to fit in the payload before
/// anything is allocated, so a corrupt count cannot cause a large allocation. Returns the header, the records and a
/// reader positioned after the last record.
///
/// # Errors
///
/// Returns an error if the header or count is truncated, the version is not in `versions`, or the records do not fit
pub fn read_table<'a>(data: &'a [u8], box_type: &str, versions: &[u8], record_len: fn(u8) -> usize) -> Result<(FullBoxHeader, Records<'a>, ByteReader<'a>)>
{
    let mut reader = ByteReader::new(data);
    let header = FullBoxHeader::read(&mut reader, box_type, versions)?;
    let count = reader.u32()?;
    let records = reader.records(count, record_len(header.version))?;
    Ok((header, records, reader))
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
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_read_table_checks_records_before_allocation()
    {
        let mut payload = vec![0, 0, 0, 0, 0, 0, 0, 2];
        payload.extend([0; 18]);
        let (header, records, reader) = read_table(&payload, "stts", &[0], |_| 8).unwrap();
        assert_eq!((header.version, records.len(), reader.remaining()), (0, 2, 2));

        assert!(read_table(&payload[..23], "stts", &[0], |_| 8).is_err());
        assert!(read_table(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF], "stco", &[0], |_| 8).is_err());
    }

    /// Table of sample numbers displayed through [`write_entries`]
    struct Numbers(Vec<u32>);

    impl fmt::Display for Numbers
    {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
        {
            write_entries(f, &self.0, |number| format!("sample {}", number))
        }
    }

    #[test]
    fn test_write_entries_summarizes_entries_beyond_the_shown_ones()
    {
        assert_eq!(display_with_failures(&Numbers(vec![7, 9])), "  [1] sample 7\n  [2] sample 9\n");

        let shown: String = (1..=SHOWN_ENTRIES).map(|number| format!("  [{}] sample {}\n", number, number)).collect();
        assert_eq!(display_with_failures(&Numbers((1..=SHOWN_ENTRIES as u32 + 3).collect())), shown + "  ... 3 more\n");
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
