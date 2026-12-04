//! Four-character box type codes

use std::fmt;

/// Raw four-byte ISOBMFF box type
///
/// Keeps the exact bytes, so binary types such as numeric iTunes metadata keys stay distinct. Display escapes bytes
/// outside printable ASCII as `\xNN`, except the MacRoman copyright byte `0xA9` used by iTunes item types, which is
/// shown as `©`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FourCc(pub [u8; 4]);

impl FourCc
{
    /// Returns the raw type bytes
    pub fn as_bytes(&self) -> &[u8; 4]
    {
        &self.0
    }
}

impl PartialEq<&[u8; 4]> for FourCc
{
    fn eq(&self, other: &&[u8; 4]) -> bool
    {
        self.0 == **other
    }
}

impl fmt::Display for FourCc
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        for &byte in &self.0
        {
            match byte
            {
                | 0xA9 => write!(f, "©")?,
                | 0x20..=0x7E => write!(f, "{}", byte as char)?,
                | _ => write!(f, "\\x{:02X}", byte)?
            }
        }
        Ok(())
    }
}

impl fmt::Debug for FourCc
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "FourCc(\"{}\")", self)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_display_keeps_printable_ascii_and_copyright()
    {
        assert_eq!(FourCc(*b"url ").to_string(), "url ");
        assert_eq!(FourCc(*b"\xA9nam").to_string(), "©nam");
    }

    #[test]
    fn test_display_escapes_binary_bytes_distinctly()
    {
        let first = FourCc([0, 0, 0, 1]);
        let second = FourCc([0, 0, 0, 2]);

        assert_eq!(first.to_string(), "\\x00\\x00\\x00\\x01");
        assert_ne!(first.to_string(), second.to_string());
        assert_eq!(FourCc(*b"a\xFFb\x7F").to_string(), "a\\xFFb\\x7F");
    }

    #[test]
    fn test_display_survives_each_failing_write_and_debug_names_the_type()
    {
        assert_eq!(display_with_failures(&FourCc(*b"\xA9n\x01m")), "©n\\x01m");
        assert_eq!(format!("{:?}", FourCc(*b"moov")), "FourCc(\"moov\")");
    }

    #[test]
    fn test_compares_with_byte_literals()
    {
        assert!(FourCc(*b"moov") == b"moov");
        assert!(FourCc(*b"moov") != b"trak");
    }
}
