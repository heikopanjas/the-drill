//! Bounds-checked big-endian reading of binary payloads

use anyhow::anyhow;

use crate::{Result, record::Records, require};

/// Bounds-checked big-endian cursor over a byte slice
///
/// Every read first verifies that enough bytes remain, so a truncated or malformed payload produces an error
/// instead of an out-of-range panic. A failed read does not advance the cursor.
#[derive(Debug, Clone)]
pub struct ByteReader<'a>
{
    data:     &'a [u8],
    position: usize
}

impl<'a> ByteReader<'a>
{
    /// Creates a reader positioned at the start of `data`
    pub fn new(data: &'a [u8]) -> Self
    {
        Self { data, position: 0 }
    }

    /// Returns the number of unread bytes
    pub fn remaining(&self) -> usize
    {
        self.data.len() - self.position
    }

    /// Reads the next `count` bytes as a borrowed slice
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `count` bytes remain
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]>
    {
        require!(count <= self.remaining(), Err(anyhow!("Need {} bytes at offset {}, only {} remain", count, self.position, self.remaining())));
        Ok(self.take(count))
    }

    /// Checks that `needed` bytes for `count` table entries remain, before any entry is read or allocated
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `needed` bytes remain
    pub fn check_records_fit(&self, needed: u64, count: u32) -> Result<()>
    {
        require!(needed <= self.remaining() as u64, Err(anyhow!("{} entries need {} bytes, but only {} remain", count, needed, self.remaining())));
        Ok(())
    }

    /// Splits off `count` records of `record_len` bytes each, after checking that they fit
    ///
    /// The check comes before anything is read or allocated, so a corrupt count cannot cause a large allocation. The
    /// fields of each record are then read without failure.
    ///
    /// # Errors
    ///
    /// Returns an error, without advancing, if fewer than `count` times `record_len` bytes remain
    ///
    /// # Panics
    ///
    /// Panics if `record_len` is 0
    pub fn records(&mut self, count: u32, record_len: usize) -> Result<Records<'a>>
    {
        Ok(Records::new(self.table(u64::from(count) * record_len as u64, count)?, record_len))
    }

    /// Reads the `needed` bytes of a table of `count` entries, after checking that they remain
    ///
    /// For packed tables whose length is not a whole number of bytes per entry; see [`ByteReader::records`] otherwise.
    ///
    /// # Errors
    ///
    /// Returns an error, without advancing, if fewer than `needed` bytes remain
    pub fn table(&mut self, needed: u64, count: u32) -> Result<&'a [u8]>
    {
        self.check_records_fit(needed, count)?;
        Ok(self.take(needed as usize))
    }

    /// Reads all remaining bytes, which may be none
    pub fn rest(&mut self) -> &'a [u8]
    {
        self.take(self.remaining())
    }

    /// Returns the next `count` bytes, which the caller checked to remain
    fn take(&mut self, count: usize) -> &'a [u8]
    {
        let slice = &self.data[self.position..self.position + count];
        self.position += count;
        slice
    }

    /// Skips the next `count` bytes
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `count` bytes remain
    pub fn skip(&mut self, count: usize) -> Result<()>
    {
        self.bytes(count).map(|_| ())
    }

    /// Reads the next `N` bytes as a fixed-size array
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `N` bytes remain
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]>
    {
        let mut array = [0u8; N];
        array.copy_from_slice(self.bytes(N)?);
        Ok(array)
    }

    /// Reads an unsigned 8-bit integer
    ///
    /// # Errors
    ///
    /// Returns an error if no bytes remain
    pub fn u8(&mut self) -> Result<u8>
    {
        Ok(self.array::<1>()?[0])
    }

    /// Reads a big-endian signed 16-bit integer
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 2 bytes remain
    pub fn i16(&mut self) -> Result<i16>
    {
        Ok(i16::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian unsigned 24-bit integer, such as FullBox flags
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 3 bytes remain
    pub fn u24(&mut self) -> Result<u32>
    {
        let [high, middle, low] = self.array()?;
        Ok(u32::from_be_bytes([0, high, middle, low]))
    }

    /// Reads a big-endian unsigned 32-bit integer
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 4 bytes remain
    pub fn u32(&mut self) -> Result<u32>
    {
        Ok(u32::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian unsigned 64-bit integer
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 8 bytes remain
    pub fn u64(&mut self) -> Result<u64>
    {
        Ok(u64::from_be_bytes(self.array()?))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_reads_big_endian_values_in_sequence()
    {
        let data = [0x01, 0xFF, 0xFE, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0, 0, 0, 0, 0, 0, 0, 3];
        let mut reader = ByteReader::new(&data);

        assert_eq!(reader.u8().unwrap(), 1);
        assert_eq!(reader.i16().unwrap(), -2);
        assert_eq!(reader.u24().unwrap(), 1);
        assert_eq!(reader.u32().unwrap(), 2);
        assert_eq!(reader.u64().unwrap(), 3);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn test_short_read_errors_without_advancing()
    {
        let data = [0x00, 0x01, 0x02];
        let mut reader = ByteReader::new(&data);

        assert!(reader.u32().is_err());
        assert_eq!(reader.remaining(), 3);
        assert_eq!(reader.u24().unwrap(), 0x0102);
    }

    #[test]
    fn test_table_and_rest_take_checked_and_remaining_bytes()
    {
        let data = [1, 2, 3, 4, 5];
        let mut reader = ByteReader::new(&data);

        assert_eq!(reader.table(6, 12).unwrap_err().to_string(), "12 entries need 6 bytes, but only 5 remain");
        assert_eq!(reader.table(2, 3).unwrap(), &[1, 2]);
        assert_eq!(reader.rest(), &[3, 4, 5]);
        assert_eq!(reader.rest(), &[] as &[u8]);
    }

    #[test]
    fn test_skip_and_bytes_respect_bounds()
    {
        let data = [1, 2, 3, 4];
        let mut reader = ByteReader::new(&data);

        reader.skip(1).unwrap();
        assert_eq!(reader.bytes(2).unwrap(), &[2, 3]);
        assert!(reader.skip(2).is_err());
        assert!(reader.bytes(usize::MAX).is_err());
        assert_eq!(reader.array::<1>().unwrap(), [4]);
        assert!(reader.u8().is_err());
    }
}
