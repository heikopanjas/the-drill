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
mod tests
{
    use super::*;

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
}
