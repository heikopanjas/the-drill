//! Field decoders shared by the ISOBMFF box decoders

use std::fmt;

use crate::{Result, byte_reader::ByteReader, diagnostic::Unsupported};

/// FullBox header: version and 24-bit flags
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullBoxHeader
{
    pub version: u8,
    pub flags:   u32
}

impl FullBoxHeader
{
    /// Reads the header and checks that its version is one of `supported`
    ///
    /// # Errors
    ///
    /// Returns an error if the header is truncated, or an [`Unsupported`] error if the version is not supported
    pub fn read(reader: &mut ByteReader, box_type: &str, supported: &[u8]) -> Result<Self>
    {
        let header = FullBoxHeader { version: reader.u8()?, flags: reader.u24()? };
        if supported.contains(&header.version) == false
        {
            return Err(Unsupported(format!("{} version {} is not supported", box_type, header.version)).into());
        }
        Ok(header)
    }
}

/// Formats a 16-byte UUID in the canonical 8-4-4-4-12 hexadecimal form
pub fn format_uuid(bytes: &[u8; 16]) -> String
{
    let hex: String = bytes.iter().map(|byte| format!("{:02x}", byte)).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// Reads a field that is 64 bits wide in version 1 boxes and 32 bits wide otherwise
///
/// # Errors
///
/// Returns an error if the field is truncated
pub fn read_versioned_u64(reader: &mut ByteReader, version: u8) -> Result<u64>
{
    if version == 1
    {
        reader.u64()
    }
    else
    {
        Ok(u64::from(reader.u32()?))
    }
}

/// Duration in timescale units
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duration
{
    /// A known number of timescale units
    Known(u64),
    /// All bits of the field are set, which the specification defines as an unknown duration
    Unknown
}

impl Duration
{
    /// Reads a duration that is 64 bits wide in version 1 boxes and 32 bits wide otherwise
    ///
    /// # Errors
    ///
    /// Returns an error if the field is truncated
    pub fn read(reader: &mut ByteReader, version: u8) -> Result<Self>
    {
        let all_ones = if version == 1
        {
            u64::MAX
        }
        else
        {
            u64::from(u32::MAX)
        };
        let value = read_versioned_u64(reader, version)?;
        Ok(
            if value == all_ones
            {
                Duration::Unknown
            }
            else
            {
                Duration::Known(value)
            }
        )
    }

    /// Describes the duration in units and, when `timescale` allows, in seconds
    pub fn describe(&self, timescale: u32) -> String
    {
        match self
        {
            | Duration::Unknown => "unknown (all bits set)".to_string(),
            | Duration::Known(units) if timescale > 0 => format!("{} units ({:.2} seconds)", units, *units as f64 / f64::from(timescale)),
            | Duration::Known(units) => format!("{} units", units)
        }
    }
}

/// Records a problem if `timescale` is zero, which makes every duration of the box meaningless
pub fn check_timescale(timescale: u32, problems: &mut Vec<String>)
{
    if timescale == 0
    {
        problems.push("timescale is 0, so durations cannot be converted to seconds".to_string());
    }
}

/// 3x3 transformation matrix of `mvhd` and `tkhd`: a, b, c, d, x, y in 16.16 and u, v, w in 2.30 fixed point
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matrix(pub [i32; 9]);

impl Matrix
{
    /// The identity transformation
    pub const IDENTITY: Matrix = Matrix([0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000]);

    /// Reads the nine matrix values
    ///
    /// # Errors
    ///
    /// Returns an error if fewer than 36 bytes remain
    pub fn read(reader: &mut ByteReader) -> Result<Self>
    {
        let mut values = [0i32; 9];
        for value in &mut values
        {
            *value = i32::from_be_bytes(reader.array()?);
        }
        Ok(Matrix(values))
    }
}

impl fmt::Display for Matrix
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        if *self == Matrix::IDENTITY
        {
            return write!(f, "identity");
        }
        let values: Vec<String> = self
            .0
            .iter()
            .enumerate()
            .map(|(index, &value)| {
                // The third column (u, v, w) uses 2.30 fixed point, all other values 16.16
                let scale = if index % 3 == 2
                {
                    f64::from(1u32 << 30)
                }
                else
                {
                    65536.0
                };
                format!("{:.4}", f64::from(value) / scale)
            })
            .collect();
        write!(f, "[{}]", values.join(", "))
    }
}

/// Sample flags of movie fragments (`trex`, `tfhd`, `trun`)
///
/// Bits from the most significant: 4 reserved, `is_leading` (2), `sample_depends_on` (2), `sample_is_depended_on` (2),
/// `sample_has_redundancy` (2), `sample_padding_value` (3), `sample_is_non_sync_sample` (1) and
/// `sample_degradation_priority` (16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleFlags(pub u32);

impl SampleFlags
{
    /// Returns true if the sample is not a sync (random access) sample
    pub fn is_non_sync(&self) -> bool
    {
        self.0 & 0x0001_0000 != 0
    }
}

impl fmt::Display for SampleFlags
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let field = |shift: u32, bits: u32| (self.0 >> shift) & ((1 << bits) - 1);
        write!(
            f,
            "0x{:08X} (leading {}, depends on {}, depended on {}, redundancy {}, padding {}, {}, priority {})",
            self.0,
            field(26, 2),
            field(24, 2),
            field(22, 2),
            field(20, 2),
            field(17, 3),
            if self.is_non_sync() == true
            {
                "non-sync"
            }
            else
            {
                "sync"
            },
            field(0, 16)
        )
    }
}

/// Decodes the 16-bit language field of `mdhd`
///
/// ISO/IEC 14496-12 packs an ISO 639-2/T code as a zero pad bit and three 5-bit letters, each stored as its
/// character minus 0x60. QuickTime additionally uses values below 0x400 as Macintosh language codes and 0x7FFF for an
/// unspecified language. Invalid packed letters are shown as `?` and recorded in `problems`.
pub fn decode_language(packed: u16, problems: &mut Vec<String>) -> String
{
    if packed < 0x400
    {
        return format!("Macintosh language code {}", packed);
    }
    if packed == 0x7FFF
    {
        return "unspecified (0x7FFF)".to_string();
    }

    if packed & 0x8000 != 0
    {
        problems.push(format!("language 0x{:04X} has its pad bit set", packed));
    }
    let letters: String = [10, 5, 0]
        .iter()
        .map(|shift| match (packed >> shift) & 0x1F
        {
            | letter @ 1..=26 => char::from(b'`' + letter as u8),
            | _ => '?'
        })
        .collect();
    if letters.contains('?') == true
    {
        problems.push(format!("language 0x{:04X} is not a valid packed ISO 639-2/T code", packed));
    }
    letters
}

/// Reads a null-terminated UTF-8 string from the start of `data` and returns it with the bytes after the terminator
///
/// A missing terminator or invalid UTF-8 is recorded in `problems`, naming `field`; the text is then decoded lossily
/// from the available bytes.
pub fn read_null_terminated<'a>(data: &'a [u8], field: &str, problems: &mut Vec<String>) -> (String, &'a [u8])
{
    let (text, rest) = match data.iter().position(|&byte| byte == 0)
    {
        | Some(end) => (&data[..end], &data[end + 1..]),
        | None =>
        {
            problems.push(format!("{} is not null-terminated", field));
            (data, &data[data.len()..])
        }
    };
    (decode_utf8(text, field, problems), rest)
}

/// Decodes `bytes` as UTF-8, recording invalid sequences in `problems` and replacing them
pub fn decode_utf8(bytes: &[u8], field: &str, problems: &mut Vec<String>) -> String
{
    match std::str::from_utf8(bytes)
    {
        | Ok(text) => text.to_string(),
        | Err(_) =>
        {
            problems.push(format!("{} is not valid UTF-8", field));
            String::from_utf8_lossy(bytes).into_owned()
        }
    }
}

/// Records a problem if `rest` holds anything but zero padding after the last field
pub fn check_padding(rest: &[u8], what: &str, problems: &mut Vec<String>)
{
    if rest.iter().any(|&byte| byte != 0)
    {
        problems.push(format!("{} unexpected bytes after {}", rest.len(), what));
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;

    #[test]
    fn test_full_box_header_rejects_unsupported_version()
    {
        assert_eq!(FullBoxHeader::read(&mut ByteReader::new(&[1, 0, 0, 7]), "x", &[0, 1]).unwrap(), FullBoxHeader { version: 1, flags: 7 });
        let error = FullBoxHeader::read(&mut ByteReader::new(&[2, 0, 0, 0]), "x", &[0, 1]).unwrap_err();
        assert!(error.is::<Unsupported>());
        assert!(FullBoxHeader::read(&mut ByteReader::new(&[0, 0, 0]), "x", &[0]).unwrap_err().is::<Unsupported>() == false);
    }

    #[test]
    fn test_duration_all_ones_is_unknown_per_width()
    {
        assert_eq!(Duration::read(&mut ByteReader::new(&[0xFF; 4]), 0).unwrap(), Duration::Unknown);
        assert_eq!(Duration::read(&mut ByteReader::new(&[0xFF; 8]), 1).unwrap(), Duration::Unknown);
        assert_eq!(Duration::read(&mut ByteReader::new(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]), 1).unwrap(), Duration::Known(0xFFFF_FFFF));
    }

    #[test]
    fn test_duration_description_never_divides_by_zero()
    {
        assert_eq!(Duration::Known(3000).describe(1000), "3000 units (3.00 seconds)");
        assert_eq!(Duration::Known(3000).describe(0), "3000 units");
        assert_eq!(Duration::Unknown.describe(1000), "unknown (all bits set)");
    }

    #[test]
    fn test_matrix_display()
    {
        assert_eq!(Matrix::IDENTITY.to_string(), "identity");
        let rotated = Matrix([0, 0x0001_0000, 0, -0x0001_0000, 0, 0, 0, 0, 0x4000_0000]);
        assert_eq!(rotated.to_string(), "[0.0000, 1.0000, 0.0000, -1.0000, 0.0000, 0.0000, 0.0000, 0.0000, 1.0000]");
    }

    #[test]
    fn test_decode_language_variants()
    {
        let mut problems = Vec::new();
        assert_eq!(decode_language(0x55C4, &mut problems), "und");
        assert_eq!(decode_language(0x15C7, &mut problems), "eng");
        assert_eq!(decode_language(0, &mut problems), "Macintosh language code 0");
        assert_eq!(decode_language(0x7FFF, &mut problems), "unspecified (0x7FFF)");
        assert!(problems.is_empty());

        assert_eq!(decode_language(0x7C00, &mut problems), "???");
        assert_eq!(decode_language(0x95C7, &mut problems), "eng");
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn test_read_null_terminated_reports_problems()
    {
        let mut problems = Vec::new();
        assert_eq!(read_null_terminated(b"name\0rest", "name", &mut problems), ("name".to_string(), &b"rest"[..]));
        assert_eq!(read_null_terminated(b"\0", "name", &mut problems), (String::new(), &b""[..]));
        assert!(problems.is_empty());

        assert_eq!(read_null_terminated(b"open", "name", &mut problems).0, "open");
        assert_eq!(read_null_terminated(b"\xFF\0", "name", &mut problems).0, "\u{FFFD}");
        assert_eq!(problems, ["name is not null-terminated", "name is not valid UTF-8"]);
    }

    #[test]
    fn test_check_padding_allows_zeros_only()
    {
        let mut problems = Vec::new();
        check_padding(&[0, 0], "name", &mut problems);
        assert!(problems.is_empty());
        check_padding(&[0, 1], "name", &mut problems);
        assert_eq!(problems, ["2 unexpected bytes after name"]);
    }

    #[test]
    fn test_sample_flags_fields()
    {
        // depends on 2 (an I-frame), non-sync, priority 7
        let flags = SampleFlags(0x0201_0007);
        assert!(flags.is_non_sync());
        assert_eq!(flags.to_string(), "0x02010007 (leading 0, depends on 2, depended on 0, redundancy 0, padding 0, non-sync, priority 7)");
        assert!(SampleFlags(0x0200_0000).is_non_sync() == false);
    }
}
