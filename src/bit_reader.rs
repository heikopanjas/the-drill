//! Bounds-checked big-endian bit reader over a byte slice

use anyhow::anyhow;

use crate::Result;

/// Cursor that reads unsigned fields of up to 64 bits, most significant bit first
///
/// Every read is checked against the end of the data and returns an error instead of panicking.
#[derive(Debug, Clone)]
pub struct BitReader<'a>
{
    data:     &'a [u8],
    /// Position of the next bit, counted from the most significant bit of the first byte
    position: usize
}

impl<'a> BitReader<'a>
{
    pub fn new(data: &'a [u8]) -> Self
    {
        BitReader { data, position: 0 }
    }

    /// Returns the number of bits not read yet
    pub fn remaining_bits(&self) -> usize
    {
        self.data.len() * 8 - self.position
    }

    /// Reads a `count`-bit unsigned field
    ///
    /// # Errors
    ///
    /// Returns an error if `count` exceeds 64 or fewer than `count` bits remain
    pub fn bits(&mut self, count: usize) -> Result<u64>
    {
        if count > 64
        {
            return Err(anyhow!("cannot read {} bits into a 64-bit value", count));
        }
        if count > self.remaining_bits()
        {
            return Err(anyhow!("{}-bit field needs more bits than the {} that remain", count, self.remaining_bits()));
        }
        let mut value = 0u64;
        for _ in 0..count
        {
            let bit = (self.data[self.position / 8] >> (7 - self.position % 8)) & 1;
            value = (value << 1) | u64::from(bit);
            self.position += 1;
        }
        Ok(value)
    }

    /// Reads a field of at most 8 bits
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `count` bits remain
    pub fn u8(&mut self, count: usize) -> Result<u8>
    {
        Ok(self.bits(count.min(8))? as u8)
    }

    /// Reads a field of at most 32 bits
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than `count` bits remain
    pub fn u32(&mut self, count: usize) -> Result<u32>
    {
        Ok(self.bits(count.min(32))? as u32)
    }

    /// Reads a one-bit flag
    ///
    /// # Errors
    ///
    /// Returns an error if no bits remain
    pub fn flag(&mut self) -> Result<bool>
    {
        Ok(self.bits(1)? == 1)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_fields_span_byte_boundaries()
    {
        let mut reader = BitReader::new(&[0b1011_0011, 0b0101_1111]);
        assert_eq!(reader.bits(3).unwrap(), 0b101);
        assert_eq!(reader.bits(7).unwrap(), 0b100_1101);
        assert!(reader.flag().unwrap() == false);
        assert_eq!(reader.remaining_bits(), 5);
        assert_eq!(reader.u8(5).unwrap(), 0b11111);
        assert!(reader.bits(1).is_err());
    }

    #[test]
    fn test_wide_and_oversized_reads()
    {
        let mut reader = BitReader::new(&[0xFF; 9]);
        assert_eq!(reader.bits(64).unwrap(), u64::MAX);
        assert!(reader.bits(65).is_err());
        assert!(reader.bits(9).is_err());
        assert_eq!(reader.bits(8).unwrap(), 0xFF);
    }
}
