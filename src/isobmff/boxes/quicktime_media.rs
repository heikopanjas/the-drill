use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::FullBoxHeader,
        table::{check_no_trailing_bytes, check_records_fit}
    },
    printable::Printable
};

/// Base Media Information Box (gmin) of a QuickTime base media header (`gmhd`)
#[derive(Debug, Clone)]
pub struct BaseMediaInfoBox
{
    pub version:       u8,
    pub graphics_mode: u16,
    pub opcolor:       [u16; 3],
    /// Audio balance in 8.8 fixed point
    pub balance:       i16
}

impl BaseMediaInfoBox
{
    /// Parse gmin (Base Media Information) box; bytes after the fields are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 12 bytes after the FullBox header are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "gmin", &[0])?.version;
        let mut word = || -> Result<u16> { Ok(u16::from_be_bytes(reader.array()?)) };
        let gmin = BaseMediaInfoBox { version, graphics_mode: word()?, opcolor: [word()?, word()?, word()?], balance: word()? as i16 };
        reader.skip(2)?; // reserved
        check_no_trailing_bytes(&reader, problems);
        Ok(gmin)
    }
}

impl fmt::Display for BaseMediaInfoBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Graphics Mode: 0x{:04X}", self.graphics_mode)?;
        writeln!(f, "OpColor: R={}, G={}, B={}", self.opcolor[0], self.opcolor[1], self.opcolor[2])?;
        writeln!(f, "Balance: {:.2}", f64::from(self.balance) / 256.0)
    }
}

/// Timecode Media Information Box (tcmi): how a QuickTime player displays the timecode
#[derive(Debug, Clone)]
pub struct TimecodeMediaInfoBox
{
    pub version:          u8,
    pub font:             u16,
    pub face:             u16,
    pub size:             u16,
    pub text_color:       [u16; 3],
    pub background_color: [u16; 3],
    pub font_name:        String
}

impl TimecodeMediaInfoBox
{
    /// Parse tcmi (Timecode Media Information) box; the font name is a Pascal string
    ///
    /// Bytes after the font name are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fields or the font name are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "tcmi", &[0])?.version;
        let mut word = || -> Result<u16> { Ok(u16::from_be_bytes(reader.array()?)) };
        let (font, face, size) = (word()?, word()?, word()?);
        word()?; // reserved
        let text_color = [word()?, word()?, word()?];
        let background_color = [word()?, word()?, word()?];
        let name_len = usize::from(reader.u8()?);
        let font_name = String::from_utf8_lossy(reader.bytes(name_len)?).into_owned();
        check_no_trailing_bytes(&reader, problems);
        Ok(TimecodeMediaInfoBox { version, font, face, size, text_color, background_color, font_name })
    }
}

impl fmt::Display for TimecodeMediaInfoBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Font: {} (\"{}\"), face 0x{:04X}, size {}", self.font, Printable(&self.font_name), self.face, self.size)?;
        writeln!(f, "Text Color: {:?}, Background Color: {:?}", self.text_color, self.background_color)
    }
}

/// Track aperture dimension box of `tapt`: clean aperture (clef), production aperture (prof) or encoded pixels (enof)
#[derive(Debug, Clone)]
pub struct ApertureDimensionsBox
{
    pub version: u8,
    /// Width and height in 16.16 fixed point
    pub width:   u32,
    pub height:  u32
}

impl ApertureDimensionsBox
{
    /// Parse a clef, prof or enof box; bytes after the dimensions are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the dimensions are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "track aperture", &[0])?.version;
        let dimensions = ApertureDimensionsBox { version, width: reader.u32()?, height: reader.u32()? };
        check_no_trailing_bytes(&reader, problems);
        Ok(dimensions)
    }
}

impl fmt::Display for ApertureDimensionsBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Dimensions: {:.2} x {:.2} pixels", f64::from(self.width) / 65536.0, f64::from(self.height) / 65536.0)
    }
}

/// Audio Channel Layout Box (chan) of QuickTime sound descriptions
#[derive(Debug, Clone)]
pub struct ChannelLayoutBox
{
    pub version:      u8,
    /// Core Audio layout tag: the layout in the upper 16 bits, the channel count in the lower
    pub layout_tag:   u32,
    pub bitmap:       u32,
    /// Channel labels of the per-channel descriptions
    pub descriptions: Vec<u32>
}

impl ChannelLayoutBox
{
    /// Layout tag that announces a channel bitmap
    const USE_BITMAP: u32 = 0x1_0000;
    /// Layout tag that announces per-channel descriptions
    const USE_DESCRIPTIONS: u32 = 0;

    /// Parse chan (Audio Channel Layout) box; each channel description is 20 bytes
    ///
    /// Bytes after the descriptions are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the descriptions do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "chan", &[0])?.version;
        let layout_tag = reader.u32()?;
        let bitmap = reader.u32()?;
        let count = reader.u32()?;
        check_records_fit(&reader, u64::from(count) * 20, count)?;
        let descriptions = (0..count)
            .map(|_| {
                let label = reader.u32()?;
                reader.skip(16)?; // flags and coordinates
                Ok(label)
            })
            .collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        Ok(ChannelLayoutBox { version, layout_tag, bitmap, descriptions })
    }
}

impl fmt::Display for ChannelLayoutBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        match self.layout_tag
        {
            | Self::USE_DESCRIPTIONS =>
            {
                let labels: Vec<String> = self.descriptions.iter().map(u32::to_string).collect();
                writeln!(f, "Layout: {} channel descriptions, labels {}", self.descriptions.len(), labels.join(", "))
            }
            | Self::USE_BITMAP => writeln!(f, "Layout: channel bitmap 0x{:08X} ({} channels)", self.bitmap, self.bitmap.count_ones()),
            | tag =>
            {
                let name = match tag >> 16
                {
                    | 100 => " (mono)",
                    | 101 => " (stereo)",
                    | 102 => " (stereo headphones)",
                    | _ => ""
                };
                writeln!(f, "Layout: tag {} with {} channels{}", tag >> 16, tag & 0xFFFF, name)
            }
        }
    }
}

/// Audio Endianness Box (enda) of QuickTime sound descriptions
#[derive(Debug, Clone)]
pub struct EndiannessBox
{
    pub little_endian: bool
}

impl EndiannessBox
{
    /// Parse enda (Audio Endianness) box; values other than 0 and 1 and bytes after the flag are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the 16-bit flag is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let value = u16::from_be_bytes(reader.array()?);
        check_no_trailing_bytes(&reader, problems);
        if value > 1
        {
            problems.push(format!("endianness flag {} is invalid; 0 or 1 are allowed", value));
        }
        Ok(EndiannessBox { little_endian: value == 1 })
    }
}

impl fmt::Display for EndiannessBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(
            f,
            "Byte Order: {}",
            if self.little_endian == true
            {
                "little-endian"
            }
            else
            {
                "big-endian"
            }
        )
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_gmin_tcmi_and_aperture()
    {
        let mut problems = Vec::new();
        let gmin = BaseMediaInfoBox::parse(&[0, 0, 0, 0, 0, 0x40, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!((gmin.graphics_mode, gmin.opcolor), (0x40, [0x8000; 3]));

        let tcmi = [&[0, 0, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0][..], &[0; 6], &[0xFF; 6], &[9], b"Helvetica"].concat();
        let tcmi = TimecodeMediaInfoBox::parse(&tcmi, &mut problems).unwrap();
        assert_eq!((tcmi.size, tcmi.font_name.as_str(), tcmi.background_color), (12, "Helvetica", [0xFFFF; 3]));

        let clef = ApertureDimensionsBox::parse(&[0, 0, 0, 0, 0x01, 0xAB, 0, 0, 0, 0xF0, 0, 0], &mut problems).unwrap();
        assert_eq!(clef.to_string(), "Dimensions: 427.00 x 240.00 pixels\n");
        assert!(problems.is_empty());
        assert!(TimecodeMediaInfoBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_chan_and_enda()
    {
        let mut problems = Vec::new();
        let mono = ChannelLayoutBox::parse(&[0, 0, 0, 0, 0, 0x64, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(mono.to_string(), "Version: 0\nLayout: tag 100 with 1 channels (mono)\n");
        let described = ChannelLayoutBox::parse(&[&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1][..], &[0, 0, 0, 3], &[0; 16]].concat(), &mut problems).unwrap();
        assert_eq!(described.descriptions, [3]);
        assert!(ChannelLayoutBox::parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2], &mut Vec::new()).is_err());

        assert!(EndiannessBox::parse(&[0, 1], &mut problems).unwrap().little_endian);
        assert!(problems.is_empty());
        EndiannessBox::parse(&[0, 2], &mut problems).unwrap();
        assert_eq!(problems.len(), 1);
    }
}
