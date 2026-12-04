//! Fixed-size records split off a [`ByteReader`](crate::byte_reader::ByteReader) after their count was checked

use std::slice::ChunksExact;

/// Iterator over a table of records that all have the same length
///
/// Created by [`ByteReader::records`](crate::byte_reader::ByteReader::records), which checks that every record fits
/// before anything is read or allocated.
#[derive(Debug, Clone)]
pub struct Records<'a>
{
    chunks: ChunksExact<'a, u8>
}

impl<'a> Records<'a>
{
    /// Splits `data` into records of `record_len` bytes; `data` holds a whole number of records
    pub(crate) fn new(data: &'a [u8], record_len: usize) -> Self
    {
        Self { chunks: data.chunks_exact(record_len) }
    }
}

impl<'a> Iterator for Records<'a>
{
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>>
    {
        self.chunks.next().map(|data| Record { data, position: 0 })
    }

    fn size_hint(&self) -> (usize, Option<usize>)
    {
        self.chunks.size_hint()
    }
}

impl ExactSizeIterator for Records<'_>
{
}

/// One record whose length was checked when it was split off: its fields are read without failure
///
/// Reading past the end of the record is a decoder bug and panics.
#[derive(Debug, Clone)]
pub struct Record<'a>
{
    data:     &'a [u8],
    position: usize
}

impl Record<'_>
{
    /// Reads the next `N` bytes as a fixed-size array
    ///
    /// # Panics
    ///
    /// Panics if fewer than `N` bytes of the record remain
    pub fn array<const N: usize>(&mut self) -> [u8; N]
    {
        let mut array = [0u8; N];
        array.copy_from_slice(&self.data[self.position..self.position + N]);
        self.position += N;
        array
    }

    /// Reads an unsigned 8-bit integer
    ///
    /// # Panics
    ///
    /// Panics if no byte of the record remains
    pub fn u8(&mut self) -> u8
    {
        self.array::<1>()[0]
    }

    /// Reads a big-endian unsigned 16-bit integer
    ///
    /// # Panics
    ///
    /// Panics if fewer than 2 bytes of the record remain
    pub fn u16(&mut self) -> u16
    {
        u16::from_be_bytes(self.array())
    }

    /// Reads a big-endian signed 16-bit integer
    ///
    /// # Panics
    ///
    /// Panics if fewer than 2 bytes of the record remain
    pub fn i16(&mut self) -> i16
    {
        i16::from_be_bytes(self.array())
    }

    /// Reads a big-endian unsigned 32-bit integer
    ///
    /// # Panics
    ///
    /// Panics if fewer than 4 bytes of the record remain
    pub fn u32(&mut self) -> u32
    {
        u32::from_be_bytes(self.array())
    }

    /// Reads a big-endian unsigned 64-bit integer
    ///
    /// # Panics
    ///
    /// Panics if fewer than 8 bytes of the record remain
    pub fn u64(&mut self) -> u64
    {
        u64::from_be_bytes(self.array())
    }

    /// Reads a 64-bit field for FullBox version 1 or a 32-bit field otherwise
    ///
    /// # Panics
    ///
    /// Panics if the field extends past the record
    pub fn versioned_u64(&mut self, version: u8) -> u64
    {
        match version
        {
            | 1 => self.u64(),
            | _ => u64::from(self.u32())
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use crate::byte_reader::ByteReader;

    #[test]
    fn test_records_read_big_endian_fields_in_sequence()
    {
        let data = [1, 0xFF, 0xFE, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 6, 9];
        let mut reader = ByteReader::new(&data);
        let mut records = reader.records(1, 29).unwrap();
        assert_eq!(records.len(), 1);

        let mut record = records.next().unwrap();
        assert_eq!((record.u8(), record.i16(), record.u16(), record.u32()), (1, -2, 2, 3));
        assert_eq!((record.u64(), record.versioned_u64(0), record.versioned_u64(1)), (4, 5, 6));
        assert!(records.next().is_none());
        assert_eq!(reader.u8().unwrap(), 9);
    }

    #[test]
    fn test_records_are_checked_before_reading()
    {
        let mut reader = ByteReader::new(&[0; 7]);
        assert_eq!(reader.records(2, 4).unwrap_err().to_string(), "2 entries need 8 bytes, but only 7 remain");
        assert_eq!(reader.remaining(), 7);
        assert_eq!(reader.records(3, 2).unwrap().len(), 3);
        assert_eq!(reader.remaining(), 1);
    }
}
