//! ID3v2 text encoding support and utilities
//!
//! This module provides the `TextEncoding` enum and helper functions for decoding
//! text in various encodings used by ID3v2 frames.

use std::fmt;

use anyhow::anyhow;

use crate::Result;

/// Text encoding types used in ID3v2 frames
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextEncoding
{
    /// ISO-8859-1 (Latin-1)
    Iso88591 = 0,
    /// UTF-16 with BOM
    Utf16Bom = 1,
    /// UTF-16BE (big-endian, no BOM) - ID3v2.4 only
    Utf16Be  = 2,
    /// UTF-8 - ID3v2.4 only
    Utf8     = 3
}

impl TextEncoding
{
    /// Create TextEncoding from byte value
    ///
    /// # Errors
    ///
    /// Returns an error for encoding bytes other than 0 to 3
    pub fn from_byte(byte: u8) -> Result<Self>
    {
        match byte
        {
            | 0 => Ok(TextEncoding::Iso88591),
            | 1 => Ok(TextEncoding::Utf16Bom),
            | 2 => Ok(TextEncoding::Utf16Be),
            | 3 => Ok(TextEncoding::Utf8),
            | _ => Err(anyhow!("Unknown text encoding: {}", byte))
        }
    }

    /// Check if encoding is valid for ID3v2 version
    pub fn is_valid_for_version(&self, version_major: u8) -> bool
    {
        match self
        {
            | TextEncoding::Iso88591 | TextEncoding::Utf16Bom => true,
            | TextEncoding::Utf16Be | TextEncoding::Utf8 => version_major >= 4
        }
    }
}

impl fmt::Display for TextEncoding
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let name = match self
        {
            | TextEncoding::Iso88591 => "ISO-8859-1",
            | TextEncoding::Utf16Bom => "UTF-16 with BOM",
            | TextEncoding::Utf16Be => "UTF-16BE",
            | TextEncoding::Utf8 => "UTF-8"
        };
        write!(f, "{}", name)
    }
}

// Helper functions for text decoding

/// Decode text with specified encoding, handling multiple null-separated strings
///
/// # Errors
///
/// Returns an error if a string cannot be decoded in `encoding`
pub fn decode_text_with_encoding(data: &[u8], encoding: TextEncoding) -> Result<(String, Vec<String>)>
{
    let mut strings = Vec::new();
    let mut remaining = data;

    while remaining.is_empty() == false
    {
        let (segment, rest) = find_text_terminator(remaining, encoding);
        let text = decode_text_with_encoding_simple(segment, encoding)?;
        if text.is_empty() == false
        {
            strings.push(text);
        }
        remaining = rest;
    }

    let primary_text = strings.first().cloned().unwrap_or_default();

    Ok((primary_text, strings))
}

/// Decode single text string with specified encoding
///
/// # Errors
///
/// Returns an error if UTF-16 data has an odd length or invalid surrogates; ISO-8859-1 and UTF-8 never fail, invalid UTF-8
/// is replaced
pub fn decode_text_with_encoding_simple(data: &[u8], encoding: TextEncoding) -> Result<String>
{
    match encoding
    {
        | TextEncoding::Iso88591 => Ok(decode_iso88591_string(data)),
        | TextEncoding::Utf8 => Ok(String::from_utf8_lossy(data).to_string()),
        | TextEncoding::Utf16Bom | TextEncoding::Utf16Be => decode_utf16_string(data, encoding)
    }
}

/// Split text data into two parts at first null terminator
///
/// # Errors
///
/// Returns an error if either part cannot be decoded in `encoding`
pub fn split_terminated_text(data: &[u8], encoding: TextEncoding) -> Result<(String, String)>
{
    let (first_bytes, second_bytes) = find_text_terminator(data, encoding);
    let first = decode_text_with_encoding_simple(first_bytes, encoding)?;
    let second = decode_text_with_encoding_simple(second_bytes, encoding)?;
    Ok((first, second))
}

/// Split data at the first null terminator, excluding the terminator from both parts
///
/// Without a terminator, all data is returned as the first part and the second part is empty.
pub fn find_text_terminator(data: &[u8], encoding: TextEncoding) -> (&[u8], &[u8])
{
    match find_terminator_offset(data, encoding)
    {
        | Some(offset) => (&data[..offset], &data[offset + get_terminator_length(encoding)..]),
        | None => (data, &[])
    }
}

/// Find the byte offset of the first null terminator in `data`
///
/// The scan advances in whole code units from the start of `data`, so a UTF-16 terminator is only recognized on
/// a two-byte boundary. An unaligned `00 00` pair, such as the high byte of little-endian `A` followed by the low
/// byte of a terminator, is not a terminator.
pub fn find_terminator_offset(data: &[u8], encoding: TextEncoding) -> Option<usize>
{
    let unit = get_terminator_length(encoding);
    data.chunks_exact(unit).position(|code_unit| code_unit.iter().all(|&byte| byte == 0)).map(|index| index * unit)
}

/// Get null terminator length for encoding
pub fn get_terminator_length(encoding: TextEncoding) -> usize
{
    match encoding
    {
        | TextEncoding::Iso88591 | TextEncoding::Utf8 => 1,
        | TextEncoding::Utf16Bom | TextEncoding::Utf16Be => 2
    }
}

/// Decode ISO-8859-1 string
pub fn decode_iso88591_string(data: &[u8]) -> String
{
    data.iter().map(|&b| b as char).collect()
}

/// Decode UTF-16 string
///
/// # Errors
///
/// Returns an error if `encoding` is not a UTF-16 encoding, the data has an odd length, or it has invalid surrogates
pub fn decode_utf16_string(data: &[u8], encoding: TextEncoding) -> Result<String>
{
    if data.is_empty() == true
    {
        return Ok(String::new());
    }

    let (start_pos, is_little_endian) = match encoding
    {
        | TextEncoding::Utf16Bom =>
        {
            if data.len() >= 2
            {
                if data[0] == 0xFF && data[1] == 0xFE
                {
                    (2, true) // Little endian BOM
                }
                else if data[0] == 0xFE && data[1] == 0xFF
                {
                    (2, false) // Big endian BOM
                }
                else
                {
                    (0, false) // No BOM, assume big endian
                }
            }
            else
            {
                (0, false)
            }
        }
        | TextEncoding::Utf16Be => (0, false), // Always big endian
        | _ => return Err(anyhow!("Invalid UTF-16 encoding"))
    };

    let utf16_data = &data[start_pos..];
    if utf16_data.len().is_multiple_of(2) == false
    {
        return Err(anyhow!("UTF-16 data length must be even"));
    }

    let mut utf16_chars = Vec::new();
    for i in (0..utf16_data.len()).step_by(2)
    {
        let code_unit = if is_little_endian == true
        {
            u16::from_le_bytes([utf16_data[i], utf16_data[i + 1]])
        }
        else
        {
            u16::from_be_bytes([utf16_data[i], utf16_data[i + 1]])
        };
        utf16_chars.push(code_unit);
    }

    String::from_utf16(&utf16_chars).map_err(|_| anyhow!("Invalid UTF-16 sequence"))
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_split_utf16_le_ignores_unaligned_zero_pair()
    {
        // Review probe id3-utf16: "A" little-endian is `41 00`, so `00 00` at offset 3 is not a terminator
        let data = [0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00, 0xFF, 0xFE, 0x42, 0x00];
        assert_eq!(split_terminated_text(&data, TextEncoding::Utf16Bom).unwrap(), ("A".to_string(), "B".to_string()));
    }

    #[test]
    fn test_split_utf16_be_with_bom()
    {
        let data = [0xFE, 0xFF, 0x00, 0x41, 0x00, 0x00, 0xFE, 0xFF, 0x00, 0x42];
        assert_eq!(split_terminated_text(&data, TextEncoding::Utf16Bom).unwrap(), ("A".to_string(), "B".to_string()));
    }

    #[test]
    fn test_split_utf16_empty_description()
    {
        let data = [0x00, 0x00, 0x00, 0x42];
        assert_eq!(split_terminated_text(&data, TextEncoding::Utf16Be).unwrap(), (String::new(), "B".to_string()));
    }

    #[test]
    fn test_split_utf16_surrogate_pair_before_terminator()
    {
        // "A" followed by U+10000 (D800 DC00) little-endian contains several unaligned zero pairs
        let data = [0xFF, 0xFE, 0x41, 0x00, 0x00, 0xD8, 0x00, 0xDC, 0x00, 0x00, 0xFF, 0xFE, 0x42, 0x00];
        assert_eq!(split_terminated_text(&data, TextEncoding::Utf16Bom).unwrap(), ("A\u{10000}".to_string(), "B".to_string()));
    }

    #[test]
    fn test_split_single_byte_encodings()
    {
        assert_eq!(split_terminated_text(b"desc\0value", TextEncoding::Utf8).unwrap(), ("desc".to_string(), "value".to_string()));
        assert_eq!(split_terminated_text(b"\0value", TextEncoding::Iso88591).unwrap(), (String::new(), "value".to_string()));
    }

    #[test]
    fn test_find_text_terminator_without_terminator_returns_all_data()
    {
        let data = [0x41, 0x00, 0x00];
        assert_eq!(find_text_terminator(&data, TextEncoding::Utf16Be), (&data[..], &[][..]));
    }

    #[test]
    fn test_decode_multiple_utf16_strings_stays_aligned()
    {
        let data = [0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00, 0xFF, 0xFE, 0x42, 0x00, 0x00, 0x00];
        let (primary, strings) = decode_text_with_encoding(&data, TextEncoding::Utf16Bom).unwrap();
        assert_eq!(primary, "A");
        assert_eq!(strings, ["A", "B"]);
    }

    #[test]
    fn test_decode_odd_length_utf16_errors()
    {
        assert!(decode_text_with_encoding(&[0x00, 0x41, 0x00], TextEncoding::Utf16Be).is_err());
    }

    #[test]
    fn test_encoding_bytes_names_and_versions()
    {
        let names: Vec<Option<String>> = (0..=u8::MAX).map(|byte| TextEncoding::from_byte(byte).ok().map(|encoding| encoding.to_string())).collect();
        assert_eq!(names[..4], [Some("ISO-8859-1".to_string()), Some("UTF-16 with BOM".to_string()), Some("UTF-16BE".to_string()), Some("UTF-8".to_string())]);
        assert!(names[4..].iter().all(Option::is_none));
        assert_eq!(TextEncoding::from_byte(4).unwrap_err().to_string(), "Unknown text encoding: 4");

        let valid_for_v3: Vec<bool> = (0..4).map(|byte| TextEncoding::from_byte(byte).unwrap().is_valid_for_version(3)).collect();
        assert_eq!(valid_for_v3, [true, true, false, false]);
        assert!(TextEncoding::Utf8.is_valid_for_version(4));
    }

    #[test]
    fn test_decode_skips_empty_strings()
    {
        let (primary, strings) = decode_text_with_encoding(b"\0a\0\0b\0", TextEncoding::Iso88591).unwrap();
        assert_eq!(primary, "a");
        assert_eq!(strings, ["a", "b"]);
    }

    #[test]
    fn test_split_invalid_parts_error()
    {
        assert_eq!(split_terminated_text(&[0x41], TextEncoding::Utf16Be).unwrap_err().to_string(), "UTF-16 data length must be even");
        assert_eq!(split_terminated_text(&[0x00, 0x41, 0x00, 0x00, 0x41], TextEncoding::Utf16Be).unwrap_err().to_string(), "UTF-16 data length must be even");
    }

    #[test]
    fn test_utf16_without_bom_is_big_endian()
    {
        let decode = |data: &[u8]| decode_utf16_string(data, TextEncoding::Utf16Bom).map_err(|error| error.to_string());
        assert_eq!(decode(&[]), Ok(String::new()));
        assert_eq!(decode(&[0x00, 0x41]), Ok("A".to_string()));
        assert_eq!(decode(&[0xFF, 0x00]), Ok("\u{FF00}".to_string()));
        assert_eq!(decode(&[0xFE, 0x00]), Ok("\u{FE00}".to_string()));
        assert_eq!(decode(&[0x41]), Err("UTF-16 data length must be even".to_string()));
        assert_eq!(decode(&[0xD8, 0x00]), Err("Invalid UTF-16 sequence".to_string()));
    }

    #[test]
    fn test_utf16_decoding_rejects_single_byte_encodings()
    {
        assert_eq!(decode_utf16_string(b"ab", TextEncoding::Iso88591).unwrap_err().to_string(), "Invalid UTF-16 encoding");
        assert_eq!(decode_text_with_encoding_simple(b"\xE9", TextEncoding::Iso88591).unwrap(), "\u{e9}");
        assert_eq!(decode_text_with_encoding_simple(b"\xC3\xA9", TextEncoding::Utf8).unwrap(), "\u{e9}");
    }
}
