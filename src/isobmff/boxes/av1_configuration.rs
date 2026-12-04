use std::fmt;

use crate::{Result, byte_reader::ByteReader, diagnostic::Unsupported};

/// AV1 Codec Configuration Box (av1C)
#[derive(Debug, Clone)]
pub struct Av1ConfigurationBox
{
    pub version:                    u8,
    pub profile:                    u8,
    pub level_index:                u8,
    pub high_tier:                  bool,
    pub high_bit_depth:             bool,
    pub twelve_bit:                 bool,
    pub monochrome:                 bool,
    pub subsampling_x:              bool,
    pub subsampling_y:              bool,
    pub chroma_sample_position:     u8,
    /// Initial presentation delay in frames, if signalled
    pub initial_presentation_delay: Option<u8>,
    /// Length of the configuration OBUs that follow the fixed fields
    pub config_obus_len:            usize
}

impl Av1ConfigurationBox
{
    /// Parse av1C (AV1 Codec Configuration) box: four bytes of fields, then configuration OBUs
    ///
    /// A cleared marker bit and non-zero reserved bits are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fixed fields are truncated, or an [`Unsupported`] error for versions other than 1
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let [marker_version, profile_level, flags, delay] = reader.array()?;
        let version = marker_version & 0x7F;
        if version != 1
        {
            return Err(Unsupported(format!("av1C version {} is not supported", version)).into());
        }
        if marker_version & 0x80 == 0
        {
            problems.push("marker bit is not set".to_string());
        }
        if delay & 0xE0 != 0
        {
            problems.push("reserved bits are not zero".to_string());
        }

        Ok(Av1ConfigurationBox {
            version,
            profile: profile_level >> 5,
            level_index: profile_level & 0x1F,
            high_tier: flags & 0x80 != 0,
            high_bit_depth: flags & 0x40 != 0,
            twelve_bit: flags & 0x20 != 0,
            monochrome: flags & 0x10 != 0,
            subsampling_x: flags & 0x08 != 0,
            subsampling_y: flags & 0x04 != 0,
            chroma_sample_position: flags & 0x03,
            initial_presentation_delay: if delay & 0x10 != 0
            {
                Some((delay & 0x0F) + 1)
            }
            else
            {
                None
            },
            config_obus_len: reader.remaining()
        })
    }

    /// Returns the bit depth the flags select
    pub fn bit_depth(&self) -> u8
    {
        match (self.high_bit_depth, self.twelve_bit)
        {
            | (true, true) => 12,
            | (true, false) => 10,
            | (false, _) => 8
        }
    }
}

impl fmt::Display for Av1ConfigurationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let profile = match self.profile
        {
            | 0 => "Main",
            | 1 => "High",
            | 2 => "Professional",
            | _ => "unknown"
        };
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Profile: {} ({})", profile, self.profile)?;
        // Level index 31 means no level constraints; others encode the level as 2 + index / 4 and index % 4
        if self.level_index == 31
        {
            writeln!(f, "Level: unconstrained (index 31)")?;
        }
        else
        {
            writeln!(f, "Level: {}.{} (index {})", 2 + self.level_index / 4, self.level_index % 4, self.level_index)?;
        }
        writeln!(
            f,
            "Tier: {}",
            if self.high_tier == true
            {
                "High"
            }
            else
            {
                "Main"
            }
        )?;
        writeln!(f, "Bit Depth: {}", self.bit_depth())?;
        let chroma = match (self.monochrome, self.subsampling_x, self.subsampling_y)
        {
            | (true, ..) => "monochrome",
            | (false, true, true) => "4:2:0",
            | (false, true, false) => "4:2:2",
            | (false, false, false) => "4:4:4",
            | (false, false, true) => "invalid subsampling"
        };
        writeln!(f, "Chroma: {}, sample position {}", chroma, self.chroma_sample_position)?;
        if let Some(delay) = self.initial_presentation_delay
        {
            writeln!(f, "Initial Presentation Delay: {} frames", delay)?;
        }
        writeln!(f, "Configuration OBUs: {} bytes", self.config_obus_len)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Returns the display line of a version 1 av1C with the given second and third byte that starts with `label`
    fn display_line(profile_level: u8, flags: u8, label: &str) -> String
    {
        let av1c = Av1ConfigurationBox::parse(&[0x81, profile_level, flags, 0], &mut Vec::new()).unwrap();
        av1c.to_string().lines().find(|line| line.starts_with(label)).unwrap().to_string()
    }

    #[test]
    fn test_fields_and_problems()
    {
        let mut problems = Vec::new();
        let av1c = Av1ConfigurationBox::parse(&[0x81, 0x08, 0x4C, 0x00, 0x0A, 0x0B], &mut problems).unwrap();
        assert_eq!((av1c.profile, av1c.level_index, av1c.bit_depth(), av1c.config_obus_len), (0, 8, 10, 2));
        assert!(av1c.to_string().contains("Level: 4.0 (index 8)\nTier: Main\nBit Depth: 10\nChroma: 4:2:0"), "{}", av1c);
        assert!(problems.is_empty());

        Av1ConfigurationBox::parse(&[0x01, 0, 0, 0x20], &mut problems).unwrap();
        assert_eq!(problems, ["marker bit is not set", "reserved bits are not zero"]);
        assert!(Av1ConfigurationBox::parse(&[0x81, 0, 0], &mut Vec::new()).is_err());
        assert!(Av1ConfigurationBox::parse(&[0x82, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display_unconstrained_level_with_delay()
    {
        let av1c = Av1ConfigurationBox::parse(&[0x81, 0x3F, 0xF1, 0x13], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&av1c),
            "Version: 1\nProfile: High (1)\nLevel: unconstrained (index 31)\nTier: High\nBit Depth: 12\nChroma: monochrome, sample position 1\nInitial Presentation \
             Delay: 4 frames\nConfiguration OBUs: 0 bytes\n"
        );
    }

    #[test]
    fn test_display_constrained_level_without_delay()
    {
        let av1c = Av1ConfigurationBox::parse(&[0x81, 0x08, 0x4C, 0x00, 0x0A, 0x0B], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&av1c),
            "Version: 1\nProfile: Main (0)\nLevel: 4.0 (index 8)\nTier: Main\nBit Depth: 10\nChroma: 4:2:0, sample position 0\nConfiguration OBUs: 2 bytes\n"
        );
    }

    #[test]
    fn test_profile_names()
    {
        let names: Vec<String> = (0..8u8).map(|profile| display_line(profile << 5, 0, "Profile")).collect();
        assert_eq!(&names[..4], ["Profile: Main (0)", "Profile: High (1)", "Profile: Professional (2)", "Profile: unknown (3)"]);
        assert_eq!(names[7], "Profile: unknown (7)");
    }

    #[test]
    fn test_chroma_names()
    {
        let names: Vec<String> = (0..8u8).map(|bits| display_line(0, bits << 2, "Chroma")).collect();
        assert_eq!(names, [
            "Chroma: 4:4:4, sample position 0", "Chroma: invalid subsampling, sample position 0", "Chroma: 4:2:2, sample position 0",
            "Chroma: 4:2:0, sample position 0", "Chroma: monochrome, sample position 0", "Chroma: monochrome, sample position 0",
            "Chroma: monochrome, sample position 0", "Chroma: monochrome, sample position 0"
        ]);
    }

    #[test]
    fn test_bit_depth_ignores_twelve_bit_without_high_bit_depth()
    {
        assert_eq!(display_line(0, 0x00, "Bit Depth"), "Bit Depth: 8");
        assert_eq!(display_line(0, 0x20, "Bit Depth"), "Bit Depth: 8");
    }
}
