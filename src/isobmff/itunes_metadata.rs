//! iTunes metadata item values, stored in `data` boxes inside the items of `ilst`

use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{fields::decode_utf8, fourcc::FourCc},
    printable::Printable,
    require
};

/// Type of an iTunes metadata value, from the 24-bit well-known type code of a `data` box
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItunesDataType
{
    /// Type 0: the layout depends on the item, such as the track and disk number pairs
    Implicit,
    Utf8,
    Utf16,
    Utf8Sort,
    Utf16Sort,
    Jpeg,
    Png,
    Bmp,
    /// Big-endian signed integer of 1 to 4 or 8 bytes
    SignedInt,
    /// Big-endian unsigned integer of 1 to 4 or 8 bytes
    UnsignedInt,
    Float32,
    Float64,
    /// Big-endian signed integer of exactly the given number of bytes
    FixedSigned(u8),
    /// Big-endian unsigned integer of exactly the given number of bytes
    FixedUnsigned(u8),
    /// A type that is not decoded; its value is shown as binary data
    Other(u32)
}

impl ItunesDataType
{
    /// Returns the type for a well-known type code
    pub fn from_code(code: u32) -> Self
    {
        match code
        {
            | 0 => ItunesDataType::Implicit,
            | 1 => ItunesDataType::Utf8,
            | 2 => ItunesDataType::Utf16,
            | 4 => ItunesDataType::Utf8Sort,
            | 5 => ItunesDataType::Utf16Sort,
            | 13 => ItunesDataType::Jpeg,
            | 14 => ItunesDataType::Png,
            | 27 => ItunesDataType::Bmp,
            | 21 => ItunesDataType::SignedInt,
            | 22 => ItunesDataType::UnsignedInt,
            | 23 => ItunesDataType::Float32,
            | 24 => ItunesDataType::Float64,
            | 65 => ItunesDataType::FixedSigned(1),
            | 66 => ItunesDataType::FixedSigned(2),
            | 67 => ItunesDataType::FixedSigned(4),
            | 74 => ItunesDataType::FixedSigned(8),
            | 75 => ItunesDataType::FixedUnsigned(1),
            | 76 => ItunesDataType::FixedUnsigned(2),
            | 77 => ItunesDataType::FixedUnsigned(4),
            | 78 => ItunesDataType::FixedUnsigned(8),
            | other => ItunesDataType::Other(other)
        }
    }
}

impl fmt::Display for ItunesDataType
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | ItunesDataType::Implicit => write!(f, "Implicit"),
            | ItunesDataType::Utf8 => write!(f, "UTF-8"),
            | ItunesDataType::Utf16 => write!(f, "UTF-16 BE"),
            | ItunesDataType::Utf8Sort => write!(f, "UTF-8 (sort)"),
            | ItunesDataType::Utf16Sort => write!(f, "UTF-16 BE (sort)"),
            | ItunesDataType::Jpeg => write!(f, "JPEG Image"),
            | ItunesDataType::Png => write!(f, "PNG Image"),
            | ItunesDataType::Bmp => write!(f, "BMP Image"),
            | ItunesDataType::SignedInt => write!(f, "Signed Integer"),
            | ItunesDataType::UnsignedInt => write!(f, "Unsigned Integer"),
            | ItunesDataType::Float32 => write!(f, "32-bit Float"),
            | ItunesDataType::Float64 => write!(f, "64-bit Float"),
            | ItunesDataType::FixedSigned(bytes) => write!(f, "{}-bit Signed Integer", u32::from(*bytes) * 8),
            | ItunesDataType::FixedUnsigned(bytes) => write!(f, "{}-bit Unsigned Integer", u32::from(*bytes) * 8),
            | ItunesDataType::Other(code) => write!(f, "Type {} (not decoded)", code)
        }
    }
}

/// Decoded iTunes metadata value
#[derive(Debug, Clone, PartialEq)]
pub enum ItunesContent
{
    Text(String),
    Integer(i64),
    UnsignedInteger(u64),
    Float(f64),
    Image
    {
        format:    &'static str,
        data_size: usize
    },
    Binary
    {
        data_size: usize
    },
    /// Track or disk number with the total count, 0 when unknown
    NumberPair
    {
        label:  &'static str,
        number: u16,
        total:  u16
    }
}

/// One iTunes metadata value from a `data` box
#[derive(Debug, Clone, PartialEq)]
pub struct ItunesValue
{
    /// Type set of the type indicator; 0 selects the well-known types
    pub type_set:  u8,
    pub data_type: ItunesDataType,
    /// Country and language of the value; 0 means the default locale
    pub locale:    u32,
    pub content:   ItunesContent
}

impl ItunesValue
{
    /// Parse a `data` box of the metadata item of type `item_type`
    ///
    /// The type code keeps all 24 bits, so unknown codes are never mistaken for known ones. `trkn` and `disk` items hold
    /// number pairs. Text with invalid encoding is recorded in `problems` and decoded lossily.
    ///
    /// # Errors
    ///
    /// Returns an error if the 8-byte type and locale header is truncated, or a numeric value has an invalid width
    pub fn parse(item_type: Option<&FourCc>, data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let type_set = reader.u8()?;
        let code = reader.u24()?;
        let locale = reader.u32()?;
        let payload = reader.rest();

        let data_type = if type_set == 0
        {
            ItunesDataType::from_code(code)
        }
        else
        {
            ItunesDataType::Other(code)
        };
        let pair_label = item_type.and_then(|item| match item.as_bytes()
        {
            | b"trkn" => Some("Track"),
            | b"disk" => Some("Disk"),
            | _ => None
        });

        let content = match (data_type, pair_label)
        {
            | (ItunesDataType::Implicit | ItunesDataType::SignedInt | ItunesDataType::UnsignedInt, Some(label)) => number_pair(label, payload)?,
            | (ItunesDataType::Utf8 | ItunesDataType::Utf8Sort, _) => ItunesContent::Text(decode_utf8(payload, "value", problems)),
            | (ItunesDataType::Utf16 | ItunesDataType::Utf16Sort, _) => ItunesContent::Text(decode_utf16(payload, problems)),
            | (ItunesDataType::Jpeg, _) => ItunesContent::Image { format: "JPEG", data_size: payload.len() },
            | (ItunesDataType::Png, _) => ItunesContent::Image { format: "PNG", data_size: payload.len() },
            | (ItunesDataType::Bmp, _) => ItunesContent::Image { format: "BMP", data_size: payload.len() },
            | (ItunesDataType::SignedInt, None) => ItunesContent::Integer(signed(payload, &[1, 2, 3, 4, 8])?),
            | (ItunesDataType::UnsignedInt, None) => ItunesContent::UnsignedInteger(unsigned(payload, &[1, 2, 3, 4, 8])?),
            | (ItunesDataType::FixedSigned(bytes), _) => ItunesContent::Integer(signed(payload, &[usize::from(bytes)])?),
            | (ItunesDataType::FixedUnsigned(bytes), _) => ItunesContent::UnsignedInteger(unsigned(payload, &[usize::from(bytes)])?),
            | (ItunesDataType::Float32, _) => ItunesContent::Float(f64::from(f32::from_be_bytes(fixed(payload)?))),
            | (ItunesDataType::Float64, _) => ItunesContent::Float(f64::from_be_bytes(fixed(payload)?)),
            | (ItunesDataType::Implicit | ItunesDataType::Other(_), _) => ItunesContent::Binary { data_size: payload.len() }
        };

        Ok(ItunesValue { type_set, data_type, locale, content })
    }

    /// Returns true if the value is an image, whose bytes are binary picture data
    pub fn is_image(&self) -> bool
    {
        matches!(self.content, ItunesContent::Image { .. })
    }
}

/// Decodes a track or disk number pair: reserved 16 bits, number, total, and optionally 16 more reserved bits
fn number_pair(label: &'static str, payload: &[u8]) -> Result<ItunesContent>
{
    require!(payload.len() >= 6, Err(anyhow!("{} number needs at least 6 bytes, found {}", label, payload.len())));
    Ok(ItunesContent::NumberPair { label, number: u16::from_be_bytes([payload[2], payload[3]]), total: u16::from_be_bytes([payload[4], payload[5]]) })
}

/// Returns the payload as a fixed-size array
fn fixed<const N: usize>(payload: &[u8]) -> Result<[u8; N]>
{
    payload.try_into().map_err(|_| anyhow!("value has {} bytes, expected {}", payload.len(), N))
}

/// Decodes a big-endian unsigned integer whose width must be one of `widths`
fn unsigned(payload: &[u8], widths: &[usize]) -> Result<u64>
{
    require!(widths.contains(&payload.len()) == true, Err(anyhow!("integer value has {} bytes; expected {:?}", payload.len(), widths)));
    Ok(payload.iter().fold(0u64, |value, &byte| (value << 8) | u64::from(byte)))
}

/// Decodes a big-endian two's complement integer whose width must be one of `widths`
fn signed(payload: &[u8], widths: &[usize]) -> Result<i64>
{
    let raw = unsigned(payload, widths)?;
    let unused_bits = 64 - payload.len() as u32 * 8;
    // Move the value's sign bit to bit 63, then shift back arithmetically to extend it
    Ok(((raw << unused_bits) as i64) >> unused_bits)
}

/// Decodes big-endian UTF-16 text, recording an odd length or invalid sequences in `problems`
fn decode_utf16(payload: &[u8], problems: &mut Vec<String>) -> String
{
    let (pairs, remainder) = payload.as_chunks::<2>();
    if remainder.is_empty() == false
    {
        problems.push(format!("UTF-16 value has an odd length of {} bytes", payload.len()));
    }
    let units: Vec<u16> = pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect();
    String::from_utf16(&units).unwrap_or_else(|_| {
        problems.push("UTF-16 value contains invalid surrogates".to_string());
        String::from_utf16_lossy(&units)
    })
}

impl fmt::Display for ItunesValue
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        if self.type_set == 0
        {
            writeln!(f, "Data Type: {}", self.data_type)?;
        }
        else
        {
            writeln!(f, "Data Type: {} (type set {})", self.data_type, self.type_set)?;
        }
        if self.locale != 0
        {
            writeln!(f, "Locale: 0x{:08X}", self.locale)?;
        }

        match &self.content
        {
            | ItunesContent::Text(text) => writeln!(f, "Value: \"{}\"", Printable(text)),
            | ItunesContent::Integer(value) => writeln!(f, "Value: {}", value),
            | ItunesContent::UnsignedInteger(value) => writeln!(f, "Value: {}", value),
            | ItunesContent::Float(value) => writeln!(f, "Value: {}", value),
            | ItunesContent::Image { format, data_size } => writeln!(f, "Value: {} image, {} bytes", format, data_size),
            | ItunesContent::Binary { data_size } => writeln!(f, "Value: Binary data, {} bytes", data_size),
            | ItunesContent::NumberPair { label, number, total } if *total > 0 => writeln!(f, "Value: {} {} of {}", label, number, total),
            | ItunesContent::NumberPair { label, number, .. } => writeln!(f, "Value: {} {}", label, number)
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a `data` payload with a well-known type code, locale and value
    fn data(code: u32, locale: u32, value: &[u8]) -> Vec<u8>
    {
        [&code.to_be_bytes()[..], &locale.to_be_bytes(), value].concat()
    }

    /// Parses a value of an item of `item_type` and returns it with the recorded problems
    fn parse(item_type: &[u8; 4], payload: &[u8]) -> (Result<ItunesValue>, Vec<String>)
    {
        let mut problems = Vec::new();
        let value = ItunesValue::parse(Some(&FourCc(*item_type)), payload, &mut problems);
        (value, problems)
    }

    #[test]
    fn test_text_values_keep_locale()
    {
        let (value, problems) = parse(b"\xA9nam", &data(1, 0x0000_0409, b"Title"));
        let value = value.unwrap();
        assert_eq!((value.content, value.locale), (ItunesContent::Text("Title".to_string()), 0x409));
        assert!(problems.is_empty());

        let (value, _) = parse(b"\xA9nam", &data(2, 0, &[0, b'H', 0, b'i']));
        assert_eq!(value.unwrap().content, ItunesContent::Text("Hi".to_string()));
    }

    #[test]
    fn test_full_type_code_is_kept()
    {
        // 0x000101 used to alias UTF-8 through its low byte
        let (value, _) = parse(b"\xA9nam", &data(0x101, 0, b"x"));
        assert_eq!(value.unwrap().data_type, ItunesDataType::Other(0x101));
    }

    #[test]
    fn test_number_pairs_for_track_and_disk()
    {
        let pair = [0, 0, 0, 3, 0, 12, 0, 0];
        assert_eq!(parse(b"trkn", &data(0, 0, &pair)).0.unwrap().content, ItunesContent::NumberPair { label: "Track", number: 3, total: 12 });
        assert_eq!(parse(b"disk", &data(0, 0, &pair[..6])).0.unwrap().content, ItunesContent::NumberPair { label: "Disk", number: 3, total: 12 });
        assert!(parse(b"trkn", &data(0, 0, &pair[..5])).0.is_err());
    }

    #[test]
    fn test_integer_widths_and_signs()
    {
        assert_eq!(parse(b"tmpo", &data(21, 0, &[0xFF, 0xFE])).0.unwrap().content, ItunesContent::Integer(-2));
        assert_eq!(parse(b"tmpo", &data(21, 0, &[0xFF, 0xFF, 0xFE])).0.unwrap().content, ItunesContent::Integer(-2));
        assert!(parse(b"cnID", &data(22, 0, &[1, 0, 0, 0, 0])).0.is_err());
        assert_eq!(parse(b"cnID", &data(77, 0, &[0, 0, 1, 0])).0.unwrap().content, ItunesContent::UnsignedInteger(256));
        assert!(parse(b"cnID", &data(77, 0, &[0, 1])).0.is_err());
        assert_eq!(parse(b"rate", &data(23, 0, &1.5f32.to_be_bytes())).0.unwrap().content, ItunesContent::Float(1.5));
    }

    #[test]
    fn test_implicit_and_unknown_types_are_binary()
    {
        assert_eq!(parse(b"\xA9nam", &data(0, 0, b"raw")).0.unwrap().content, ItunesContent::Binary { data_size: 3 });
        assert_eq!(parse(b"\xA9nam", &data(99, 0, b"raw")).0.unwrap().content, ItunesContent::Binary { data_size: 3 });
        let image = parse(b"covr", &data(13, 0, &[0xFF, 0xD8])).0.unwrap();
        assert_eq!(image.content, ItunesContent::Image { format: "JPEG", data_size: 2 });
        assert!(image.is_image());
    }

    #[test]
    fn test_invalid_text_is_reported()
    {
        let (value, problems) = parse(b"\xA9nam", &data(2, 0, &[0, b'H', 0]));
        assert_eq!(value.unwrap().content, ItunesContent::Text("H".to_string()));
        assert_eq!(problems, ["UTF-16 value has an odd length of 3 bytes"]);

        let (_, problems) = parse(b"\xA9nam", &data(1, 0, b"\xFF"));
        assert_eq!(problems, ["value is not valid UTF-8"]);
        assert!(ItunesValue::parse(None, &[0, 0, 0, 1, 0, 0, 0], &mut Vec::new()).is_err());
    }

    /// Parses a value of an item of `item_type` and returns its display text
    fn display(item_type: &[u8; 4], payload: &[u8]) -> String
    {
        display_with_failures(&parse(item_type, payload).0.unwrap())
    }

    #[test]
    fn test_well_known_type_codes_and_names()
    {
        let known: Vec<(u32, String)> = (0..=255)
            .map(|code| (code, ItunesDataType::from_code(code)))
            .filter(|(_, data_type)| matches!(data_type, ItunesDataType::Other(_)) == false)
            .map(|(code, data_type)| (code, display_with_failures(&data_type)))
            .collect();
        let expected = [
            (0, "Implicit"),
            (1, "UTF-8"),
            (2, "UTF-16 BE"),
            (4, "UTF-8 (sort)"),
            (5, "UTF-16 BE (sort)"),
            (13, "JPEG Image"),
            (14, "PNG Image"),
            (21, "Signed Integer"),
            (22, "Unsigned Integer"),
            (23, "32-bit Float"),
            (24, "64-bit Float"),
            (27, "BMP Image"),
            (65, "8-bit Signed Integer"),
            (66, "16-bit Signed Integer"),
            (67, "32-bit Signed Integer"),
            (74, "64-bit Signed Integer"),
            (75, "8-bit Unsigned Integer"),
            (76, "16-bit Unsigned Integer"),
            (77, "32-bit Unsigned Integer"),
            (78, "64-bit Unsigned Integer")
        ];
        assert_eq!(known, expected.map(|(code, name)| (code, name.to_string())));
        assert_eq!(display_with_failures(&ItunesDataType::from_code(0xFF_FFFF)), "Type 16777215 (not decoded)");
    }

    #[test]
    fn test_truncated_header_fails()
    {
        let header = data(1, 0, b"");
        for len in 0..header.len()
        {
            let error = ItunesValue::parse(None, &header[..len], &mut Vec::new()).unwrap_err().to_string();
            assert!(error.starts_with("Need "), "length {}: {}", len, error);
        }
    }

    #[test]
    fn test_other_type_set_is_not_decoded()
    {
        let value = parse(b"\xA9nam", &[2, 0, 0, 1, 0, 0, 0, 0, b'x']).0.unwrap();
        assert_eq!((value.type_set, value.data_type, value.content.clone()), (2, ItunesDataType::Other(1), ItunesContent::Binary { data_size: 1 }));
        assert_eq!(display_with_failures(&value), "Data Type: Type 1 (not decoded) (type set 2)\nValue: Binary data, 1 bytes\n");
    }

    #[test]
    fn test_image_formats()
    {
        assert_eq!(parse(b"covr", &data(14, 0, &[0x89, b'P'])).0.unwrap().content, ItunesContent::Image { format: "PNG", data_size: 2 });
        assert_eq!(parse(b"covr", &data(27, 0, b"BM")).0.unwrap().content, ItunesContent::Image { format: "BMP", data_size: 2 });
    }

    #[test]
    fn test_fixed_width_and_float_values()
    {
        assert_eq!(parse(b"rtng", &data(65, 0, &[0xFF])).0.unwrap().content, ItunesContent::Integer(-1));
        assert_eq!(parse(b"rtng", &data(74, 0, &(-5i64).to_be_bytes())).0.unwrap().content, ItunesContent::Integer(-5));
        assert_eq!(parse(b"rtng", &data(78, 0, &u64::MAX.to_be_bytes())).0.unwrap().content, ItunesContent::UnsignedInteger(u64::MAX));
        let error = parse(b"rtng", &data(66, 0, &[1])).0.unwrap_err();
        assert_eq!(error.to_string(), "integer value has 1 bytes; expected [2]");
        assert_eq!(parse(b"rate", &data(24, 0, &(-0.25f64).to_be_bytes())).0.unwrap().content, ItunesContent::Float(-0.25));
        let error = parse(b"rate", &data(23, 0, &[0; 8])).0.unwrap_err();
        assert_eq!(error.to_string(), "value has 8 bytes, expected 4");
        let error = parse(b"rate", &data(24, 0, &[0; 4])).0.unwrap_err();
        assert_eq!(error.to_string(), "value has 4 bytes, expected 8");
    }

    #[test]
    fn test_invalid_utf16_surrogate_is_reported()
    {
        let (value, problems) = parse(b"\xA9nam", &data(5, 0, &[0xDC, 0x00]));
        assert_eq!(value.unwrap().content, ItunesContent::Text("\u{FFFD}".to_string()));
        assert_eq!(problems, ["UTF-16 value contains invalid surrogates"]);
    }

    #[test]
    fn test_display_by_content_kind()
    {
        assert_eq!(display(b"\xA9nam", &data(1, 0x409, b"Title")), "Data Type: UTF-8\nLocale: 0x00000409\nValue: \"Title\"\n");
        assert_eq!(display(b"tmpo", &data(21, 0, &[0xFE])), "Data Type: Signed Integer\nValue: -2\n");
        assert_eq!(display(b"tmpo", &data(22, 0, &[7])), "Data Type: Unsigned Integer\nValue: 7\n");
        assert_eq!(display(b"rate", &data(23, 0, &1.5f32.to_be_bytes())), "Data Type: 32-bit Float\nValue: 1.5\n");
        assert_eq!(display(b"covr", &data(13, 0, &[0xFF, 0xD8])), "Data Type: JPEG Image\nValue: JPEG image, 2 bytes\n");
        assert_eq!(display(b"trkn", &data(0, 0, &[0, 0, 0, 3, 0, 12])), "Data Type: Implicit\nValue: Track 3 of 12\n");
        assert_eq!(display(b"disk", &data(0, 0, &[0, 0, 0, 1, 0, 0])), "Data Type: Implicit\nValue: Disk 1\n");
    }
}
