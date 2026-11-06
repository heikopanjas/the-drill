use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::table::check_no_trailing_bytes};

/// Mastering Display Colour Volume Box (mdcv): the SMPTE ST 2086 mastering display
#[derive(Debug, Clone)]
pub struct MasteringDisplayBox
{
    /// Chromaticity coordinates (x, y) of the three primaries in units of 0.00002
    pub primaries:     [(u16, u16); 3],
    pub white_point:   (u16, u16),
    /// Luminance in units of 0.0001 cd/m²
    pub max_luminance: u32,
    pub min_luminance: u32
}

impl MasteringDisplayBox
{
    /// Parse mdcv (Mastering Display Colour Volume) box; a minimum luminance not below the maximum and bytes after the
    /// fields are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 24-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let mut point = || -> Result<(u16, u16)> { Ok((u16::from_be_bytes(reader.array()?), u16::from_be_bytes(reader.array()?))) };
        let primaries = [point()?, point()?, point()?];
        let white_point = point()?;
        let mdcv = MasteringDisplayBox { primaries, white_point, max_luminance: reader.u32()?, min_luminance: reader.u32()? };
        check_no_trailing_bytes(&reader, problems);
        if mdcv.min_luminance >= mdcv.max_luminance
        {
            problems.push(format!("minimum luminance {} is not below the maximum {}", mdcv.min_luminance, mdcv.max_luminance));
        }
        Ok(mdcv)
    }
}

impl fmt::Display for MasteringDisplayBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let point = |(x, y): (u16, u16)| format!("({:.5}, {:.5})", f64::from(x) / 50000.0, f64::from(y) / 50000.0);
        let primaries: Vec<String> = self.primaries.iter().map(|&primary| point(primary)).collect();
        writeln!(f, "Display Primaries: {}", primaries.join(", "))?;
        writeln!(f, "White Point: {}", point(self.white_point))?;
        writeln!(f, "Luminance: min {:.4} cd/m², max {:.4} cd/m²", f64::from(self.min_luminance) / 10000.0, f64::from(self.max_luminance) / 10000.0)
    }
}

/// Content Light Level Box (clli)
#[derive(Debug, Clone)]
pub struct ContentLightLevelBox
{
    /// Maximum content light level in cd/m²
    pub max_content_light_level:         u16,
    /// Maximum picture average light level in cd/m²
    pub max_picture_average_light_level: u16
}

impl ContentLightLevelBox
{
    /// Parse clli (Content Light Level) box; bytes after the fields are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 4-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let clli = ContentLightLevelBox {
            max_content_light_level:         u16::from_be_bytes(reader.array()?),
            max_picture_average_light_level: u16::from_be_bytes(reader.array()?)
        };
        check_no_trailing_bytes(&reader, problems);
        Ok(clli)
    }
}

impl fmt::Display for ContentLightLevelBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Max Content Light Level: {} cd/m²", self.max_content_light_level)?;
        writeln!(f, "Max Picture Average Light Level: {} cd/m²", self.max_picture_average_light_level)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_mdcv_and_clli()
    {
        let mdcv_bytes: Vec<u8> = [8500u16, 39850, 6550, 2300, 35400, 14600, 15635, 16450]
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .chain(10_000_000u32.to_be_bytes())
            .chain(50u32.to_be_bytes())
            .collect();
        let mut problems = Vec::new();
        let mdcv = MasteringDisplayBox::parse(&mdcv_bytes, &mut problems).unwrap();
        assert!(mdcv.to_string().contains("White Point: (0.31270, 0.32900)\nLuminance: min 0.0050 cd/m², max 1000.0000 cd/m²"), "{}", mdcv);
        assert!(problems.is_empty());
        assert!(MasteringDisplayBox::parse(&mdcv_bytes[..23], &mut Vec::new()).is_err());

        let clli = ContentLightLevelBox::parse(&[0x03, 0xE8, 0x01, 0x90], &mut problems).unwrap();
        assert_eq!((clli.max_content_light_level, clli.max_picture_average_light_level), (1000, 400));
        assert!(ContentLightLevelBox::parse(&[0, 1, 0], &mut Vec::new()).is_err());
    }
}
