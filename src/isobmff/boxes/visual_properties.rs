use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{fourcc::FourCc, table::check_no_trailing_bytes}
};

/// Returns the name of a colour primaries code of ITU-T H.273
pub fn primaries_name(code: u16) -> &'static str
{
    match code
    {
        | 1 => "BT.709",
        | 2 => "unspecified",
        | 4 => "BT.470 System M",
        | 5 => "BT.470 System B, G",
        | 6 => "SMPTE 170M",
        | 7 => "SMPTE 240M",
        | 8 => "generic film",
        | 9 => "BT.2020",
        | 10 => "SMPTE ST 428-1 (XYZ)",
        | 11 => "SMPTE RP 431-2 (DCI-P3)",
        | 12 => "SMPTE EG 432-1 (Display P3)",
        | 22 => "EBU Tech 3213-E",
        | _ => "reserved"
    }
}

/// Returns the name of a transfer characteristics code of ITU-T H.273
pub fn transfer_name(code: u16) -> &'static str
{
    match code
    {
        | 1 => "BT.709",
        | 2 => "unspecified",
        | 4 => "gamma 2.2",
        | 5 => "gamma 2.8",
        | 6 => "SMPTE 170M",
        | 7 => "SMPTE 240M",
        | 8 => "linear",
        | 9 => "logarithmic 100:1",
        | 10 => "logarithmic 316:1",
        | 11 => "IEC 61966-2-4",
        | 12 => "BT.1361",
        | 13 => "sRGB (IEC 61966-2-1)",
        | 14 => "BT.2020 10-bit",
        | 15 => "BT.2020 12-bit",
        | 16 => "PQ (SMPTE ST 2084)",
        | 17 => "SMPTE ST 428-1",
        | 18 => "HLG (ARIB STD-B67)",
        | _ => "reserved"
    }
}

/// Returns the name of a matrix coefficients code of ITU-T H.273
pub fn matrix_name(code: u16) -> &'static str
{
    match code
    {
        | 0 => "identity (RGB)",
        | 1 => "BT.709",
        | 2 => "unspecified",
        | 4 => "FCC",
        | 5 => "BT.470 System B, G",
        | 6 => "SMPTE 170M",
        | 7 => "SMPTE 240M",
        | 8 => "YCgCo",
        | 9 => "BT.2020 non-constant luminance",
        | 10 => "BT.2020 constant luminance",
        | 11 => "SMPTE ST 2085",
        | 12 => "chromaticity-derived non-constant luminance",
        | 13 => "chromaticity-derived constant luminance",
        | 14 => "ICtCp",
        | _ => "reserved"
    }
}

/// Pixel Aspect Ratio Box (pasp)
#[derive(Debug, Clone)]
pub struct PixelAspectRatioBox
{
    pub horizontal_spacing: u32,
    pub vertical_spacing:   u32
}

impl PixelAspectRatioBox
{
    /// Parse pasp (Pixel Aspect Ratio) box; a zero spacing and bytes after the fields are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 8-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let pasp = PixelAspectRatioBox { horizontal_spacing: reader.u32()?, vertical_spacing: reader.u32()? };
        check_no_trailing_bytes(&reader, problems);
        if pasp.horizontal_spacing == 0 || pasp.vertical_spacing == 0
        {
            problems.push("pixel spacing 0 does not define an aspect ratio".to_string());
        }
        Ok(pasp)
    }
}

impl fmt::Display for PixelAspectRatioBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Pixel Aspect Ratio: {}:{}", self.horizontal_spacing, self.vertical_spacing)
    }
}

/// Clean Aperture Box (clap): the displayed region as fractions of pixels
#[derive(Debug, Clone)]
pub struct CleanApertureBox
{
    pub width:             (u32, u32),
    pub height:            (u32, u32),
    /// Offset of the aperture center from the image center
    pub horizontal_offset: (i32, u32),
    pub vertical_offset:   (i32, u32)
}

impl CleanApertureBox
{
    /// Parse clap (Clean Aperture) box: four fractions; zero denominators and bytes after them are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 32-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let clap = CleanApertureBox {
            width:             (reader.u32()?, reader.u32()?),
            height:            (reader.u32()?, reader.u32()?),
            horizontal_offset: (reader.u32()? as i32, reader.u32()?),
            vertical_offset:   (reader.u32()? as i32, reader.u32()?)
        };
        check_no_trailing_bytes(&reader, problems);
        if [clap.width.1, clap.height.1, clap.horizontal_offset.1, clap.vertical_offset.1].contains(&0)
        {
            problems.push("a clean aperture fraction has denominator 0".to_string());
        }
        Ok(clap)
    }
}

impl fmt::Display for CleanApertureBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let (horizontal, vertical) = (self.horizontal_offset, self.vertical_offset);
        writeln!(f, "Width: {}/{}", self.width.0, self.width.1)?;
        writeln!(f, "Height: {}/{}", self.height.0, self.height.1)?;
        writeln!(f, "Offset: horizontal {}/{}, vertical {}/{}", horizontal.0, horizontal.1, vertical.0, vertical.1)
    }
}

/// Colour description of a `colr` box, by colour type
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColourInformation
{
    /// `nclx`: H.273 codes with a full range flag
    OnScreen
    {
        primaries: u16, transfer: u16, matrix: u16, full_range: bool
    },
    /// `nclc`: QuickTime H.273 codes without a range flag
    QuickTime
    {
        primaries: u16, transfer: u16, matrix: u16
    },
    /// `rICC` (restricted) or `prof` (unrestricted): an embedded ICC profile
    IccProfile
    {
        restricted: bool, len: usize
    },
    /// A colour type this decoder does not know
    Other
    {
        len: usize
    }
}

/// Colour Information Box (colr)
#[derive(Debug, Clone)]
pub struct ColourInformationBox
{
    pub colour_type: FourCc,
    pub information: ColourInformation
}

impl ColourInformationBox
{
    /// Parse colr (Colour Information) box
    ///
    /// Non-zero reserved bits, an ICC profile whose header size differs from its length and bytes after the H.273
    /// codes are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the colour type or the fields of a known type are truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let colour_type = FourCc(reader.array()?);
        let information = match colour_type.as_bytes()
        {
            | b"nclx" | b"nclc" =>
            {
                let primaries = u16::from_be_bytes(reader.array()?);
                let transfer = u16::from_be_bytes(reader.array()?);
                let matrix = u16::from_be_bytes(reader.array()?);
                let information = if colour_type == b"nclx"
                {
                    let range = reader.u8()?;
                    if range & 0x7F != 0
                    {
                        problems.push("reserved bits after the full range flag are not zero".to_string());
                    }
                    ColourInformation::OnScreen { primaries, transfer, matrix, full_range: range & 0x80 != 0 }
                }
                else
                {
                    ColourInformation::QuickTime { primaries, transfer, matrix }
                };
                check_no_trailing_bytes(&reader, problems);
                information
            }
            | b"rICC" | b"prof" =>
            {
                let len = reader.remaining();
                if let Some(declared) = data.get(4..8).map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])) &&
                    declared as usize != len
                {
                    problems.push(format!("ICC profile header declares {} bytes, but {} are present", declared, len));
                }
                ColourInformation::IccProfile { restricted: colour_type == b"rICC", len }
            }
            | _ => ColourInformation::Other { len: reader.remaining() }
        };
        Ok(ColourInformationBox { colour_type, information })
    }
}

impl fmt::Display for ColourInformationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Colour Type: '{}'", self.colour_type)?;
        let codes = |f: &mut fmt::Formatter<'_>, primaries: u16, transfer: u16, matrix: u16| -> fmt::Result {
            writeln!(f, "Colour Primaries: {} ({})", primaries_name(primaries), primaries)?;
            writeln!(f, "Transfer Characteristics: {} ({})", transfer_name(transfer), transfer)?;
            writeln!(f, "Matrix Coefficients: {} ({})", matrix_name(matrix), matrix)
        };
        match self.information
        {
            | ColourInformation::OnScreen { primaries, transfer, matrix, full_range } =>
            {
                codes(f, primaries, transfer, matrix)?;
                writeln!(f, "Full Range: {}", full_range)
            }
            | ColourInformation::QuickTime { primaries, transfer, matrix } => codes(f, primaries, transfer, matrix),
            | ColourInformation::IccProfile { restricted, len } =>
            {
                writeln!(
                    f,
                    "ICC Profile: {} bytes ({})",
                    len,
                    if restricted == true
                    {
                        "restricted"
                    }
                    else
                    {
                        "unrestricted"
                    }
                )
            }
            | ColourInformation::Other { len } => writeln!(f, "Colour Data: {} bytes (colour type not decoded)", len)
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Returns the codes below 256 that `name` does not call reserved
    fn named_codes(name: fn(u16) -> &'static str) -> Vec<u16>
    {
        (0..=255).filter(|&code| name(code) != "reserved").collect()
    }

    /// Builds a clap payload from its eight fields
    fn clap_payload(fields: [u32; 8]) -> Vec<u8>
    {
        fields.iter().flat_map(|value| value.to_be_bytes()).collect()
    }

    #[test]
    fn test_pasp_and_clap()
    {
        let mut problems = Vec::new();
        assert_eq!(PixelAspectRatioBox::parse(&[0, 0, 0, 4, 0, 0, 0, 3], &mut problems).unwrap().to_string(), "Pixel Aspect Ratio: 4:3\n");
        PixelAspectRatioBox::parse(&[0, 0, 0, 0, 0, 0, 0, 1], &mut problems).unwrap();
        assert_eq!(problems.len(), 1);

        let fields: Vec<u8> = [1920u32, 1, 1080, 1, (-2i32) as u32, 1, 0, 0].iter().flat_map(|value| value.to_be_bytes()).collect();
        let mut problems = Vec::new();
        let clap = CleanApertureBox::parse(&fields, &mut problems).unwrap();
        assert_eq!(clap.horizontal_offset, (-2, 1));
        assert_eq!(problems, ["a clean aperture fraction has denominator 0"]);
        assert!(CleanApertureBox::parse(&fields[..31], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_colr_types()
    {
        let mut problems = Vec::new();
        let nclx = ColourInformationBox::parse(b"nclx\0\x09\0\x10\0\x09\x80", &mut problems).unwrap();
        assert_eq!(nclx.information, ColourInformation::OnScreen { primaries: 9, transfer: 16, matrix: 9, full_range: true });
        let nclc = ColourInformationBox::parse(b"nclc\0\x01\0\x01\0\x01", &mut problems).unwrap();
        assert!(nclc.to_string().contains("Colour Primaries: BT.709 (1)"));
        assert!(problems.is_empty());

        let profile = ColourInformationBox::parse(&[&b"prof"[..], &[0, 0, 0, 12], &[0; 4]].concat(), &mut problems).unwrap();
        assert_eq!(profile.information, ColourInformation::IccProfile { restricted: false, len: 8 });
        assert_eq!(problems, ["ICC profile header declares 12 bytes, but 8 are present"]);
        assert_eq!(ColourInformationBox::parse(b"abcd\0", &mut Vec::new()).unwrap().information, ColourInformation::Other { len: 1 });
        assert!(ColourInformationBox::parse(b"nclx\0\x09\0\x10\0\x09", &mut Vec::new()).is_err());
    }

    #[test]
    fn test_h273_code_names()
    {
        assert_eq!(named_codes(primaries_name), [1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 22]);
        assert_eq!(named_codes(transfer_name), [1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]);
        assert_eq!(named_codes(matrix_name), [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
        assert_eq!((primaries_name(12), primaries_name(22), primaries_name(u16::MAX)), ("SMPTE EG 432-1 (Display P3)", "EBU Tech 3213-E", "reserved"));
        assert_eq!((transfer_name(13), transfer_name(18), transfer_name(3)), ("sRGB (IEC 61966-2-1)", "HLG (ARIB STD-B67)", "reserved"));
        assert_eq!((matrix_name(0), matrix_name(14), matrix_name(3)), ("identity (RGB)", "ICtCp", "reserved"));
    }

    #[test]
    fn test_pasp_truncated_or_zero_spacing()
    {
        let payload = [0, 0, 0, 1, 0, 0, 0, 1];
        for len in 0..payload.len()
        {
            let error = PixelAspectRatioBox::parse(&payload[..len], &mut Vec::new()).unwrap_err();
            assert_eq!(error.to_string(), format!("Need 4 bytes at offset {}, only {} remain", len / 4 * 4, len % 4));
        }
        let mut problems = Vec::new();
        PixelAspectRatioBox::parse(&[0, 0, 0, 1, 0, 0, 0, 0, 9], &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry", "pixel spacing 0 does not define an aspect ratio"]);
    }

    #[test]
    fn test_clap_truncated_payload_fails()
    {
        let payload = clap_payload([1; 8]);
        for len in 0..payload.len()
        {
            let error = CleanApertureBox::parse(&payload[..len], &mut Vec::new()).unwrap_err();
            assert_eq!(error.to_string(), format!("Need 4 bytes at offset {}, only {} remain", len / 4 * 4, len % 4));
        }
    }

    #[test]
    fn test_clap_display_lists_fractions()
    {
        let mut problems = Vec::new();
        let clap = CleanApertureBox::parse(&clap_payload([1920, 1, 1080, 2, (-3i32) as u32, 4, 5, 6]), &mut problems).unwrap();
        assert!(problems.is_empty());
        assert_eq!(display_with_failures(&clap), "Width: 1920/1\nHeight: 1080/2\nOffset: horizontal -3/4, vertical 5/6\n");
    }

    #[test]
    fn test_colr_truncated_fields_fail()
    {
        let payload = b"nclx\0\x01\0\x01\0\x01\0";
        for len in 0..payload.len()
        {
            let error = ColourInformationBox::parse(&payload[..len], &mut Vec::new()).unwrap_err().to_string();
            assert!(error.starts_with("Need "), "length {}: {}", len, error);
        }
    }

    #[test]
    fn test_colr_nclx_reserved_bits_and_trailing_bytes()
    {
        let mut problems = Vec::new();
        let nclx = ColourInformationBox::parse(b"nclx\0\x01\0\x01\0\x01\x01\0", &mut problems).unwrap();
        assert_eq!(nclx.information, ColourInformation::OnScreen { primaries: 1, transfer: 1, matrix: 1, full_range: false });
        assert_eq!(problems, ["reserved bits after the full range flag are not zero", "1 trailing bytes after the last entry"]);
    }

    #[test]
    fn test_colr_icc_profile_sizes()
    {
        let mut problems = Vec::new();
        let matching = ColourInformationBox::parse(&[&b"rICC"[..], &[0, 0, 0, 4]].concat(), &mut problems).unwrap();
        assert_eq!(matching.information, ColourInformation::IccProfile { restricted: true, len: 4 });
        let short = ColourInformationBox::parse(b"prof\0\0", &mut problems).unwrap();
        assert_eq!(short.information, ColourInformation::IccProfile { restricted: false, len: 2 });
        assert!(problems.is_empty(), "{:?}", problems);
    }

    #[test]
    fn test_colr_display_by_colour_type()
    {
        let display = |payload: &[u8]| display_with_failures(&ColourInformationBox::parse(payload, &mut Vec::new()).unwrap());
        assert_eq!(
            display(b"nclx\0\x09\0\x10\0\x09\x80"),
            "Colour Type: 'nclx'\nColour Primaries: BT.2020 (9)\nTransfer Characteristics: PQ (SMPTE ST 2084) (16)\nMatrix Coefficients: BT.2020 non-constant \
             luminance (9)\nFull Range: true\n"
        );
        assert_eq!(
            display(b"nclc\0\x01\0\x01\0\x01"),
            "Colour Type: 'nclc'\nColour Primaries: BT.709 (1)\nTransfer Characteristics: BT.709 (1)\nMatrix Coefficients: BT.709 (1)\n"
        );
        assert_eq!(display(b"rICC\0\0\0\x04"), "Colour Type: 'rICC'\nICC Profile: 4 bytes (restricted)\n");
        assert_eq!(display(b"prof\0\0\0\x04"), "Colour Type: 'prof'\nICC Profile: 4 bytes (unrestricted)\n");
        assert_eq!(display(b"abcd\0"), "Colour Type: 'abcd'\nColour Data: 1 bytes (colour type not decoded)\n");
    }
}
