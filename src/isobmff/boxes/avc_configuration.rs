use std::fmt;

use crate::{Result, byte_reader::ByteReader, diagnostic::Unsupported};

/// Reads `count` length-prefixed parameter sets and returns their lengths
///
/// # Errors
///
/// Returns an error if a length or parameter set is truncated
pub fn read_parameter_sets(reader: &mut ByteReader, count: usize) -> Result<Vec<usize>>
{
    (0..count)
        .map(|_| {
            let len = usize::from(u16::from_be_bytes(reader.array()?));
            reader.skip(len)?;
            Ok(len)
        })
        .collect()
}

/// Formats a parameter set list as its count and lengths
pub fn describe_parameter_sets(lengths: &[usize]) -> String
{
    let lengths: Vec<String> = lengths.iter().map(usize::to_string).collect();
    if lengths.is_empty() == true
    {
        "0".to_string()
    }
    else
    {
        format!("{} ({} bytes)", lengths.len(), lengths.join(", "))
    }
}

/// Returns the name of a chroma format code shared by AVC and HEVC
pub fn chroma_format_name(code: u8) -> &'static str
{
    match code
    {
        | 0 => "monochrome",
        | 1 => "4:2:0",
        | 2 => "4:2:2",
        | _ => "4:4:4"
    }
}

/// Fields of the AVC configuration that profiles with chroma and bit depth options add
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvcHighProfileFields
{
    pub chroma_format:                     u8,
    pub bit_depth_luma:                    u8,
    pub bit_depth_chroma:                  u8,
    pub sequence_parameter_set_extensions: Vec<usize>
}

/// AVC Configuration Box (avcC): the AVCDecoderConfigurationRecord of ISO/IEC 14496-15
#[derive(Debug, Clone)]
pub struct AvcConfigurationBox
{
    pub configuration_version:   u8,
    pub profile:                 u8,
    pub profile_compatibility:   u8,
    pub level:                   u8,
    pub nal_length_size:         u8,
    /// Lengths of the sequence parameter sets
    pub sequence_parameter_sets: Vec<usize>,
    /// Lengths of the picture parameter sets
    pub picture_parameter_sets:  Vec<usize>,
    pub high_profile_fields:     Option<AvcHighProfileFields>
}

impl AvcConfigurationBox
{
    /// Parse avcC (AVC Configuration) box
    ///
    /// Reserved bits that are not set, a NAL unit length of 3 bytes and bytes after the record are recorded in
    /// `problems`. The chroma and bit depth fields are read for every profile except Baseline, Main and Extended, as
    /// current editions of ISO/IEC 14496-15 define them, and only if present, because many writers omit them.
    ///
    /// # Errors
    ///
    /// Returns an error if the record is truncated, or an [`Unsupported`] error for configuration versions other than 1
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let configuration_version = reader.u8()?;
        if configuration_version != 1
        {
            return Err(Unsupported(format!("avcC configuration version {} is not supported", configuration_version)).into());
        }
        let profile = reader.u8()?;
        let profile_compatibility = reader.u8()?;
        let level = reader.u8()?;
        let length_byte = reader.u8()?;
        let sps_byte = reader.u8()?;
        let mut reserved_ok = length_byte & 0xFC == 0xFC && sps_byte & 0xE0 == 0xE0;
        let sequence_parameter_sets = read_parameter_sets(&mut reader, usize::from(sps_byte & 0x1F))?;
        let pps_count = usize::from(reader.u8()?);
        let picture_parameter_sets = read_parameter_sets(&mut reader, pps_count)?;

        let high_profile_fields = if matches!(profile, 66 | 77 | 88) == false && reader.remaining() > 0
        {
            let [chroma, luma_depth, chroma_depth, extension_count] = reader.array()?;
            reserved_ok = reserved_ok && chroma & 0xFC == 0xFC && luma_depth & 0xF8 == 0xF8 && chroma_depth & 0xF8 == 0xF8;
            Some(AvcHighProfileFields {
                chroma_format:                     chroma & 0x03,
                bit_depth_luma:                    (luma_depth & 0x07) + 8,
                bit_depth_chroma:                  (chroma_depth & 0x07) + 8,
                sequence_parameter_set_extensions: read_parameter_sets(&mut reader, usize::from(extension_count))?
            })
        }
        else
        {
            None
        };

        if reserved_ok == false
        {
            problems.push("reserved bits of the configuration record are not all set to 1".to_string());
        }
        let nal_length_size = (length_byte & 0x03) + 1;
        if nal_length_size == 3
        {
            problems.push("NAL unit length size 3 is invalid; 1, 2 or 4 bytes are allowed".to_string());
        }
        if reader.remaining() > 0
        {
            problems.push(format!("{} bytes follow the configuration record", reader.remaining()));
        }

        Ok(AvcConfigurationBox {
            configuration_version,
            profile,
            profile_compatibility,
            level,
            nal_length_size,
            sequence_parameter_sets,
            picture_parameter_sets,
            high_profile_fields
        })
    }

    /// Returns the name of the profile, refined by the constraint flags where they define a profile
    pub fn profile_name(&self) -> &'static str
    {
        match self.profile
        {
            | 66 if self.profile_compatibility & 0x40 != 0 => "Constrained Baseline",
            | 66 => "Baseline",
            | 77 => "Main",
            | 88 => "Extended",
            | 100 => "High",
            | 110 => "High 10",
            | 122 => "High 4:2:2",
            | 244 => "High 4:4:4 Predictive",
            | 44 => "CAVLC 4:4:4 Intra",
            | 83 => "Scalable Baseline",
            | 86 => "Scalable High",
            | 118 => "Multiview High",
            | 128 => "Stereo High",
            | _ => "unknown"
        }
    }
}

impl fmt::Display for AvcConfigurationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Configuration Version: {}", self.configuration_version)?;
        writeln!(f, "Profile: {} ({})", self.profile_name(), self.profile)?;
        writeln!(f, "Profile Compatibility: 0x{:02X}", self.profile_compatibility)?;
        // Level 1b is coded as 9, or as 11 with constraint flag 3 in the Baseline, Main and Extended profiles
        let level_1b = self.level == 9 || (self.level == 11 && self.profile_compatibility & 0x10 != 0 && matches!(self.profile, 66 | 77 | 88));
        if level_1b == true
        {
            writeln!(f, "Level: 1b ({})", self.level)?;
        }
        else
        {
            writeln!(f, "Level: {}.{} ({})", self.level / 10, self.level % 10, self.level)?;
        }
        writeln!(f, "NAL Unit Length Size: {} bytes", self.nal_length_size)?;
        writeln!(f, "Sequence Parameter Sets: {}", describe_parameter_sets(&self.sequence_parameter_sets))?;
        writeln!(f, "Picture Parameter Sets: {}", describe_parameter_sets(&self.picture_parameter_sets))?;
        if let Some(fields) = &self.high_profile_fields
        {
            writeln!(f, "Chroma Format: {} ({})", chroma_format_name(fields.chroma_format), fields.chroma_format)?;
            writeln!(f, "Bit Depth: luma {}, chroma {}", fields.bit_depth_luma, fields.bit_depth_chroma)?;
            writeln!(f, "SPS Extensions: {}", describe_parameter_sets(&fields.sequence_parameter_set_extensions))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Returns the display line of a Main profile record with level 31 changed by `change` that starts with `label`
    fn display_line(change: impl Fn(&mut Vec<u8>), label: &str) -> String
    {
        let mut data = record(77, 0xFF, &[]);
        change(&mut data);
        let avcc = AvcConfigurationBox::parse(&data, &mut Vec::new()).unwrap();
        avcc.to_string().lines().find(|line| line.starts_with(label)).unwrap().to_string()
    }

    /// Builds a record of `profile` with one 4-byte SPS and one 2-byte PPS, followed by `tail`
    fn record(profile: u8, length_byte: u8, tail: &[u8]) -> Vec<u8>
    {
        [&[1, profile, 0, 31, length_byte, 0xE1, 0, 4, 0x67, 1, 2, 3, 1, 0, 2, 0x68, 1][..], tail].concat()
    }

    #[test]
    fn test_main_profile_record()
    {
        let mut problems = Vec::new();
        let avcc = AvcConfigurationBox::parse(&record(77, 0xFF, &[]), &mut problems).unwrap();
        assert_eq!((avcc.nal_length_size, avcc.sequence_parameter_sets.clone(), avcc.picture_parameter_sets.clone()), (4, vec![4], vec![2]));
        assert!(avcc.to_string().contains("Profile: Main (77)\nProfile Compatibility: 0x00\nLevel: 3.1 (31)"), "{}", avcc);
        assert!(problems.is_empty());
    }

    #[test]
    fn test_high_profile_fields_are_optional()
    {
        let mut problems = Vec::new();
        assert!(AvcConfigurationBox::parse(&record(100, 0xFF, &[]), &mut problems).unwrap().high_profile_fields.is_none());
        // High 4:4:4 Predictive is not in the original profile list, but writers add the fields for it
        let predictive = AvcConfigurationBox::parse(&record(244, 0xFF, &[0xFF, 0xF8, 0xF8, 0]), &mut problems).unwrap();
        assert_eq!(predictive.high_profile_fields.map(|fields| fields.chroma_format), Some(3));
        let high = AvcConfigurationBox::parse(&record(100, 0xFF, &[0xFD, 0xFA, 0xFA, 0]), &mut problems).unwrap();
        assert_eq!(
            high.high_profile_fields,
            Some(AvcHighProfileFields {
                chroma_format:                     1,
                bit_depth_luma:                    10,
                bit_depth_chroma:                  10,
                sequence_parameter_set_extensions: vec![]
            })
        );
        assert!(problems.is_empty());
    }

    #[test]
    fn test_problems_and_errors()
    {
        let mut problems = Vec::new();
        AvcConfigurationBox::parse(&record(66, 0x02, &[0]), &mut problems).unwrap();
        assert_eq!(problems, [
            "reserved bits of the configuration record are not all set to 1", "NAL unit length size 3 is invalid; 1, 2 or 4 bytes are allowed",
            "1 bytes follow the configuration record"
        ]);
        let truncated = record(77, 0xFF, &[]);
        assert!(AvcConfigurationBox::parse(&truncated[..truncated.len() - 1], &mut Vec::new()).is_err());
        assert!(AvcConfigurationBox::parse(&[0, 77, 0, 31, 0xFF, 0xE0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_truncated_record_is_an_error()
    {
        let data = record(100, 0xFF, &[0xFD, 0xFA, 0xFA, 1, 0, 1, 0xAA]);
        // Without the optional high profile fields, the record ends after the picture parameter sets
        for len in (0..data.len()).filter(|len| *len != 17)
        {
            let error = AvcConfigurationBox::parse(&data[..len], &mut Vec::new()).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_reserved_bits_of_header_with_high_profile_fields()
    {
        let mut problems = Vec::new();
        AvcConfigurationBox::parse(&record(100, 0x03, &[0xFD, 0xFA, 0xFA, 0]), &mut problems).unwrap();
        assert_eq!(problems, ["reserved bits of the configuration record are not all set to 1"]);
    }

    #[test]
    fn test_reserved_bits_of_high_profile_fields()
    {
        for tail in [[0xFC, 0xFA, 0x7A, 0], [0xFD, 0x7A, 0xFA, 0], [0x7D, 0xFA, 0xFA, 0]]
        {
            let mut problems = Vec::new();
            AvcConfigurationBox::parse(&record(100, 0xFF, &tail), &mut problems).unwrap();
            assert_eq!(problems, ["reserved bits of the configuration record are not all set to 1"], "{:?}", tail);
        }
    }

    #[test]
    fn test_display_with_high_profile_fields()
    {
        let avcc = AvcConfigurationBox::parse(&record(100, 0xFF, &[0xFD, 0xFA, 0xFA, 1, 0, 1, 0xAA]), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&avcc),
            "Configuration Version: 1\nProfile: High (100)\nProfile Compatibility: 0x00\nLevel: 3.1 (31)\nNAL Unit Length Size: 4 bytes\nSequence Parameter Sets: 1 \
             (4 bytes)\nPicture Parameter Sets: 1 (2 bytes)\nChroma Format: 4:2:0 (1)\nBit Depth: luma 10, chroma 10\nSPS Extensions: 1 (1 bytes)\n"
        );
    }

    #[test]
    fn test_display_without_parameter_sets()
    {
        let avcc = AvcConfigurationBox::parse(&[1, 66, 0x40, 9, 0xFC, 0xE0, 0], &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&avcc),
            "Configuration Version: 1\nProfile: Constrained Baseline (66)\nProfile Compatibility: 0x40\nLevel: 1b (9)\nNAL Unit Length Size: 1 bytes\nSequence \
             Parameter Sets: 0\nPicture Parameter Sets: 0\n"
        );
    }

    #[test]
    fn test_level_1b_needs_constraint_flag_3_in_the_first_profiles()
    {
        let level = |profile: u8, compatibility: u8| {
            display_line(
                |data| {
                    data[1] = profile;
                    data[2] = compatibility;
                    data[3] = 11;
                },
                "Level"
            )
        };
        assert_eq!(level(66, 0x10), "Level: 1b (11)");
        assert_eq!(level(88, 0x10), "Level: 1b (11)");
        assert_eq!(level(66, 0x00), "Level: 1.1 (11)");
        assert_eq!(level(100, 0x10), "Level: 1.1 (11)");
    }

    #[test]
    fn test_profile_names()
    {
        let names: Vec<String> = (0..=u8::MAX).map(|profile| display_line(|data| data[1] = profile, "Profile:")).collect();
        assert_eq!((names[66].as_str(), names[77].as_str(), names[88].as_str()), ("Profile: Baseline (66)", "Profile: Main (77)", "Profile: Extended (88)"));
        assert_eq!((names[100].as_str(), names[110].as_str(), names[122].as_str()), ("Profile: High (100)", "Profile: High 10 (110)", "Profile: High 4:2:2 (122)"));
        assert_eq!(
            (names[244].as_str(), names[44].as_str(), names[83].as_str()),
            ("Profile: High 4:4:4 Predictive (244)", "Profile: CAVLC 4:4:4 Intra (44)", "Profile: Scalable Baseline (83)")
        );
        assert_eq!(
            (names[86].as_str(), names[118].as_str(), names[128].as_str()),
            ("Profile: Scalable High (86)", "Profile: Multiview High (118)", "Profile: Stereo High (128)")
        );
        assert_eq!((names[0].as_str(), names[255].as_str()), ("Profile: unknown (0)", "Profile: unknown (255)"));
        assert_eq!(names.iter().filter(|name| name.starts_with("Profile: unknown") == false).count(), 12);
    }

    #[test]
    fn test_chroma_format_names()
    {
        let names: Vec<&str> = (0..=u8::MAX).map(chroma_format_name).collect();
        assert_eq!(&names[..4], ["monochrome", "4:2:0", "4:2:2", "4:4:4"]);
        assert_eq!(names[255], "4:4:4");
    }
}
