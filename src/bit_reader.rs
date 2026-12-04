//! Bounds-checked big-endian bit reader over a byte slice

use anyhow::anyhow;

use crate::{Result, require};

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
        Ok(self.fields([count])?[0])
    }

    /// Reads consecutive unsigned fields of the given bit widths, checking once that all of them remain
    ///
    /// Suits fixed layouts, whose fields are then read without further checks.
    ///
    /// # Errors
    ///
    /// Returns an error if a width exceeds 64 or fewer bits remain than the widths add up to
    pub fn fields<const N: usize>(&mut self, widths: [usize; N]) -> Result<[u64; N]>
    {
        let needed: usize = widths.iter().sum();
        require!(widths.iter().all(|&width| width <= 64), Err(anyhow!("cannot read a field wider than 64 bits from {:?}", widths)));
        require!(needed <= self.remaining_bits(), Err(anyhow!("{}-bit field needs more bits than the {} that remain", needed, self.remaining_bits())));
        Ok(widths.map(|width| self.take(width)))
    }

    /// Splits `data` into consecutive unsigned fields of the given bit widths, each at most 64
    ///
    /// For fixed layouts whose length was checked before, such as a block read as an array, so no field can be missing.
    ///
    /// # Panics
    ///
    /// Panics if the widths add up to more bits than `data` holds
    pub fn unpack<const N: usize>(data: &[u8], widths: [usize; N]) -> [u64; N]
    {
        let mut reader = BitReader::new(data);
        widths.map(|width| reader.take(width))
    }

    /// Reads a `count`-bit field that the caller checked to remain
    fn take(&mut self, count: usize) -> u64
    {
        let mut value = 0u64;
        for _ in 0..count
        {
            let bit = (self.data[self.position / 8] >> (7 - self.position % 8)) & 1;
            value = (value << 1) | u64::from(bit);
            self.position += 1;
        }
        value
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
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_fields_span_byte_boundaries()
    {
        let mut reader = BitReader::new(&[0b1011_0011, 0b0101_1111]);
        assert_eq!(reader.bits(3).unwrap(), 0b101);
        assert_eq!(reader.bits(7).unwrap(), 0b100_1101);
        assert_eq!(reader.bits(1).unwrap(), 0);
        assert_eq!(reader.remaining_bits(), 5);
        assert_eq!(reader.u8(5).unwrap(), 0b11111);
        assert!(reader.bits(1).is_err());
    }

    #[test]
    fn test_fields_are_checked_once_then_read_in_order()
    {
        let mut reader = BitReader::new(&[0b1011_0011, 0b0101_1111]);
        assert_eq!(reader.fields([3, 7, 1]).unwrap(), [0b101, 0b100_1101, 0]);
        assert_eq!(reader.fields([3, 3]).unwrap_err().to_string(), "6-bit field needs more bits than the 5 that remain");
        assert_eq!(reader.fields([65]).unwrap_err().to_string(), "cannot read a field wider than 64 bits from [65]");
        assert_eq!(reader.remaining_bits(), 5);
        assert_eq!(reader.fields([]).unwrap(), []);
    }

    #[test]
    fn test_unpack_splits_a_checked_layout()
    {
        assert_eq!(BitReader::unpack(&[0b1011_0011, 0xFF], [3, 7, 6]), [0b101, 0b100_1111, 0b11_1111]);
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
