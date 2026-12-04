//! Hexdump display of raw bytes

use std::fmt::{self, Write};

/// Displays bytes as a hexdump: 16 bytes per line with their offset, hex values in two groups of eight, and the
/// printable ASCII characters
///
/// Every line starts with `indent`; offsets start at `base_offset`, typically the file offset of the first byte.
pub struct HexDump<'a>
{
    pub data:        &'a [u8],
    pub base_offset: u64,
    pub indent:      &'a str
}

impl fmt::Display for HexDump<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        for (line, chunk) in self.data.chunks(16).enumerate()
        {
            write!(f, "{}{:08X}  ", self.indent, self.base_offset + line as u64 * 16)?;
            for column in 0..16
            {
                if column == 8
                {
                    f.write_char(' ')?;
                }
                match chunk.get(column)
                {
                    | Some(byte) => write!(f, "{:02X} ", byte)?,
                    | None => f.write_str("   ")?
                }
            }
            f.write_str(" |")?;
            for &byte in chunk
            {
                f.write_char(
                    if (0x20..=0x7E).contains(&byte) == true
                    {
                        char::from(byte)
                    }
                    else
                    {
                        '.'
                    }
                )?;
            }
            writeln!(f, "{:width$}|", "", width = 16 - chunk.len())?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_full_and_partial_lines()
    {
        let data: Vec<u8> = (0x41..0x41 + 18).collect();
        let dump = HexDump { data: &data, base_offset: 0x100, indent: "  " }.to_string();
        let lines: Vec<&str> = dump.lines().collect();

        assert_eq!(lines[0], "  00000100  41 42 43 44 45 46 47 48  49 4A 4B 4C 4D 4E 4F 50  |ABCDEFGHIJKLMNOP|");
        assert_eq!(lines[1], "  00000110  51 52                                             |QR              |");
    }

    #[test]
    fn test_non_printable_bytes_and_empty_data()
    {
        let dump = HexDump { data: &[0x00, 0x7F, 0x20], base_offset: 0, indent: "" }.to_string();
        assert!(dump.ends_with(&format!("|..{}|\n", " ".repeat(14))), "{}", dump);
        assert!(HexDump { data: &[], base_offset: 0, indent: "" }.to_string().is_empty());
    }
}
