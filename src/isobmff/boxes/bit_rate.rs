use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::table::check_no_trailing_bytes};

/// Bit Rate Box (btrt)
#[derive(Debug, Clone)]
pub struct BitRateBox
{
    /// Size of the decoding buffer in bytes
    pub buffer_size: u32,
    /// Maximum rate over any one-second window, in bits per second
    pub max_bitrate: u32,
    pub avg_bitrate: u32
}

impl BitRateBox
{
    /// Parse btrt (Bit Rate) box; an average above a non-zero maximum and bytes after the fields are recorded in
    /// `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 12-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let btrt = BitRateBox { buffer_size: reader.u32()?, max_bitrate: reader.u32()?, avg_bitrate: reader.u32()? };
        check_no_trailing_bytes(&reader, problems);
        if btrt.max_bitrate != 0 && btrt.avg_bitrate > btrt.max_bitrate
        {
            problems.push(format!("average bit rate {} exceeds the maximum {}", btrt.avg_bitrate, btrt.max_bitrate));
        }
        Ok(btrt)
    }
}

impl fmt::Display for BitRateBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Buffer Size: {} bytes", self.buffer_size)?;
        writeln!(f, "Max Bit Rate: {} bits/s", self.max_bitrate)?;
        writeln!(f, "Average Bit Rate: {} bits/s", self.avg_bitrate)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_fields_and_problems()
    {
        let mut problems = Vec::new();
        let btrt = BitRateBox::parse(&[0, 0, 0, 0, 0, 1, 0xF4, 0, 0, 1, 0xF4, 0], &mut problems).unwrap();
        assert_eq!((btrt.max_bitrate, btrt.avg_bitrate), (128_000, 128_000));
        assert!(problems.is_empty());
        BitRateBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 9], &mut problems).unwrap();
        assert_eq!(problems.len(), 2);
        assert!(BitRateBox::parse(&[0; 11], &mut Vec::new()).is_err());
    }
}
