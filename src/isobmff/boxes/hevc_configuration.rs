use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    diagnostic::Unsupported,
    isobmff::boxes::avc_configuration::{chroma_format_name, describe_parameter_sets, read_parameter_sets}
};

/// One array of NAL units of a single type
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NalUnitArray
{
    /// True if all NAL units of this type are in the array and none are in the stream
    pub complete:      bool,
    pub nal_unit_type: u8,
    /// Lengths of the NAL units
    pub nal_units:     Vec<usize>
}

/// HEVC Configuration Box (hvcC): the HEVCDecoderConfigurationRecord of ISO/IEC 14496-15
#[derive(Debug, Clone)]
pub struct HevcConfigurationBox
{
    pub configuration_version:    u8,
    pub profile_space:            u8,
    pub high_tier:                bool,
    pub profile:                  u8,
    pub profile_compatibility:    u32,
    pub constraint_flags:         u64,
    pub level:                    u8,
    pub min_spatial_segmentation: u16,
    pub parallelism_type:         u8,
    pub chroma_format:            u8,
    pub bit_depth_luma:           u8,
    pub bit_depth_chroma:         u8,
    /// Average frame rate in frames per 256 seconds; 0 if unspecified
    pub average_frame_rate:       u16,
    pub constant_frame_rate:      u8,
    pub temporal_layers:          u8,
    pub temporal_id_nested:       bool,
    pub nal_length_size:          u8,
    pub arrays:                   Vec<NalUnitArray>
}

impl HevcConfigurationBox
{
    /// Parse hvcC (HEVC Configuration) box
    ///
    /// Reserved bits that are not set, a NAL unit length of 3 bytes and bytes after the record are recorded in
    /// `problems`.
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
            return Err(Unsupported(format!("hvcC configuration version {} is not supported", configuration_version)).into());
        }
        let profile_byte = reader.u8()?;
        let profile_compatibility = reader.u32()?;
        let constraint_flags = reader.bytes(6)?.iter().fold(0u64, |value, &byte| (value << 8) | u64::from(byte));
        let level = reader.u8()?;
        let segmentation = u16::from_be_bytes(reader.array()?);
        let [parallelism, chroma, luma_depth, chroma_depth] = reader.array()?;
        let average_frame_rate = u16::from_be_bytes(reader.array()?);
        let timing = reader.u8()?;
        let array_count = usize::from(reader.u8()?);

        let arrays = (0..array_count)
            .map(|_| {
                let type_byte = reader.u8()?;
                let count = usize::from(u16::from_be_bytes(reader.array()?));
                Ok(NalUnitArray { complete: type_byte & 0x80 != 0, nal_unit_type: type_byte & 0x3F, nal_units: read_parameter_sets(&mut reader, count)? })
            })
            .collect::<Result<Vec<_>>>()?;

        let reserved_ok =
            segmentation & 0xF000 == 0xF000 && parallelism & 0xFC == 0xFC && chroma & 0xFC == 0xFC && luma_depth & 0xF8 == 0xF8 && chroma_depth & 0xF8 == 0xF8;
        if reserved_ok == false
        {
            problems.push("reserved bits of the configuration record are not all set to 1".to_string());
        }
        let nal_length_size = (timing & 0x03) + 1;
        if nal_length_size == 3
        {
            problems.push("NAL unit length size 3 is invalid; 1, 2 or 4 bytes are allowed".to_string());
        }
        if reader.remaining() > 0
        {
            problems.push(format!("{} bytes follow the configuration record", reader.remaining()));
        }

        Ok(HevcConfigurationBox {
            configuration_version,
            profile_space: profile_byte >> 6,
            high_tier: profile_byte & 0x20 != 0,
            profile: profile_byte & 0x1F,
            profile_compatibility,
            constraint_flags,
            level,
            min_spatial_segmentation: segmentation & 0x0FFF,
            parallelism_type: parallelism & 0x03,
            chroma_format: chroma & 0x03,
            bit_depth_luma: (luma_depth & 0x07) + 8,
            bit_depth_chroma: (chroma_depth & 0x07) + 8,
            average_frame_rate,
            constant_frame_rate: timing >> 6,
            temporal_layers: (timing >> 3) & 0x07,
            temporal_id_nested: timing & 0x04 != 0,
            nal_length_size,
            arrays
        })
    }

    /// Returns the name of the general profile
    pub fn profile_name(&self) -> &'static str
    {
        match self.profile
        {
            | 1 => "Main",
            | 2 => "Main 10",
            | 3 => "Main Still Picture",
            | 4 => "Format Range Extensions",
            | 5 => "High Throughput",
            | 6 => "Multiview Main",
            | 7 => "Scalable Main",
            | 8 => "3D Main",
            | 9 => "Screen Content Coding Extensions",
            | 10 => "Scalable Format Range Extensions",
            | 11 => "High Throughput Screen Content Coding Extensions",
            | _ => "unknown"
        }
    }
}

/// Returns the name of an HEVC NAL unit type found in configuration arrays
fn nal_unit_type_name(nal_unit_type: u8) -> &'static str
{
    match nal_unit_type
    {
        | 32 => "VPS",
        | 33 => "SPS",
        | 34 => "PPS",
        | 39 => "prefix SEI",
        | 40 => "suffix SEI",
        | _ => "other"
    }
}

impl fmt::Display for HevcConfigurationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Configuration Version: {}", self.configuration_version)?;
        writeln!(f, "Profile: {} ({}), profile space {}", self.profile_name(), self.profile, self.profile_space)?;
        writeln!(f, "Profile Compatibility: 0x{:08X}", self.profile_compatibility)?;
        writeln!(f, "Constraint Flags: 0x{:012X}", self.constraint_flags)?;
        let tier = if self.high_tier == true
        {
            "High"
        }
        else
        {
            "Main"
        };
        writeln!(f, "Level: {}.{} ({}), {} tier", self.level / 30, self.level % 30 / 3, self.level, tier)?;
        writeln!(f, "Chroma Format: {} ({})", chroma_format_name(self.chroma_format), self.chroma_format)?;
        writeln!(f, "Bit Depth: luma {}, chroma {}", self.bit_depth_luma, self.bit_depth_chroma)?;
        writeln!(f, "Min Spatial Segmentation: {}, parallelism type {}", self.min_spatial_segmentation, self.parallelism_type)?;
        writeln!(f, "Average Frame Rate: {} frames per 256 s, constant frame rate {}", self.average_frame_rate, self.constant_frame_rate)?;
        writeln!(f, "Temporal Layers: {}, temporal ID nested: {}", self.temporal_layers, self.temporal_id_nested)?;
        writeln!(f, "NAL Unit Length Size: {} bytes", self.nal_length_size)?;
        for array in &self.arrays
        {
            let completeness = if array.complete == true
            {
                "complete"
            }
            else
            {
                "incomplete"
            };
            writeln!(
                f,
                "NAL Units {} ({}, {}): {}",
                array.nal_unit_type,
                nal_unit_type_name(array.nal_unit_type),
                completeness,
                describe_parameter_sets(&array.nal_units)
            )?;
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

    /// Builds a Main 10, level 4.1 record with VPS, SPS and PPS arrays, followed by `tail`
    fn record(reserved: u8, tail: &[u8]) -> Vec<u8>
    {
        let header = [1, 0x22, 0x20, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 123, 0xF0, 0, 0xFC | reserved, 0xFD, 0xFA, 0xFA, 0, 0, 0x0F, 3];
        let arrays = [0xA0, 0, 1, 0, 2, 0x40, 1, 0xA1, 0, 1, 0, 3, 0x42, 1, 1, 0xA2, 0, 1, 0, 1, 0x44];
        [&header[..], &arrays, tail].concat()
    }

    #[test]
    fn test_record_fields_and_arrays()
    {
        let mut problems = Vec::new();
        let hvcc = HevcConfigurationBox::parse(&record(0, &[]), &mut problems).unwrap();
        assert_eq!((hvcc.profile, hvcc.high_tier, hvcc.level, hvcc.bit_depth_luma, hvcc.nal_length_size), (2, true, 123, 10, 4));
        assert_eq!(hvcc.arrays.iter().map(|array| (array.nal_unit_type, array.nal_units.clone())).collect::<Vec<_>>(), [(32, vec![2]), (33, vec![3]), (34, vec![1])]);
        let text = hvcc.to_string();
        assert!(text.contains("Profile: Main 10 (2)") && text.contains("Level: 4.1 (123), High tier"), "{}", text);
        assert!(problems.is_empty());
    }

    #[test]
    fn test_problems_and_errors()
    {
        let mut problems = Vec::new();
        let mut bad = record(0, &[0]);
        bad[15] = 0;
        bad[21] = 0x0E;
        HevcConfigurationBox::parse(&bad, &mut problems).unwrap();
        assert_eq!(problems.len(), 3, "{:?}", problems);

        let good = record(0, &[]);
        assert!(HevcConfigurationBox::parse(&good[..good.len() - 1], &mut Vec::new()).is_err());
        assert!(HevcConfigurationBox::parse(&[0; 23], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_truncated_record_is_an_error()
    {
        let data = record(0, &[]);
        for len in 0..data.len()
        {
            let error = HevcConfigurationBox::parse(&data[..len], &mut Vec::new()).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_every_reserved_field_is_checked()
    {
        for (index, value) in [(13, 0x70), (15, 0x7C), (16, 0x7D), (17, 0x7A), (18, 0x7A)]
        {
            let mut data = record(0, &[]);
            data[index] = value;
            let mut problems = Vec::new();
            HevcConfigurationBox::parse(&data, &mut problems).unwrap();
            assert_eq!(problems, ["reserved bits of the configuration record are not all set to 1"], "{}", index);
        }
    }

    #[test]
    fn test_display_lists_fields_and_arrays()
    {
        let mut data = record(1, &[]);
        data[1] = 0x41;
        data[21] = 0x5D;
        data[22] = 2;
        let data = [&data[..23], &[0x27, 0, 0], &[0x20, 0, 1, 0, 2, 0x40, 1]].concat();
        let hvcc = HevcConfigurationBox::parse(&data, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&hvcc),
            "Configuration Version: 1\nProfile: Main (1), profile space 1\nProfile Compatibility: 0x20000000\nConstraint Flags: 0x900000000000\nLevel: 4.1 (123), \
             Main tier\nChroma Format: 4:2:0 (1)\nBit Depth: luma 10, chroma 10\nMin Spatial Segmentation: 0, parallelism type 1\nAverage Frame Rate: 0 frames per \
             256 s, constant frame rate 1\nTemporal Layers: 3, temporal ID nested: true\nNAL Unit Length Size: 2 bytes\nNAL Units 39 (prefix SEI, incomplete): \
             0\nNAL Units 32 (VPS, incomplete): 1 (2 bytes)\n"
        );
    }

    #[test]
    fn test_profile_and_nal_unit_type_names()
    {
        let mut data = record(0, &[]);
        let profiles: Vec<&str> = (0..32u8)
            .map(|profile| {
                data[1] = profile;
                HevcConfigurationBox::parse(&data, &mut Vec::new()).unwrap().profile_name()
            })
            .collect();
        assert_eq!(&profiles[..4], ["unknown", "Main", "Main 10", "Main Still Picture"]);
        assert_eq!(&profiles[4..8], ["Format Range Extensions", "High Throughput", "Multiview Main", "Scalable Main"]);
        assert_eq!(&profiles[8..12], [
            "3D Main", "Screen Content Coding Extensions", "Scalable Format Range Extensions", "High Throughput Screen Content Coding Extensions"
        ]);
        assert_eq!((profiles[12], profiles[31]), ("unknown", "unknown"));

        let types: Vec<&str> = (0..=u8::MAX).map(nal_unit_type_name).collect();
        assert_eq!((types[32], types[33], types[34], types[39], types[40]), ("VPS", "SPS", "PPS", "prefix SEI", "suffix SEI"));
        assert_eq!(types.iter().filter(|name| **name == "other").count(), 251);
    }
}
