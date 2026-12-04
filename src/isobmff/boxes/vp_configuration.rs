use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        boxes::visual_properties::{matrix_name, primaries_name, transfer_name},
        fields::FullBoxHeader,
        table::check_no_trailing_bytes
    }
};

/// VP Codec Configuration Box (vpcC), version 1
#[derive(Debug, Clone)]
pub struct VpConfigurationBox
{
    pub version:                  u8,
    pub profile:                  u8,
    pub level:                    u8,
    pub bit_depth:                u8,
    pub chroma_subsampling:       u8,
    pub full_range:               bool,
    pub colour_primaries:         u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients:      u8,
    pub codec_initialization_len: usize
}

impl VpConfigurationBox
{
    /// Parse vpcC (VP Codec Configuration) box
    ///
    /// Codec initialization data, which VP8 and VP9 must not have, and bytes after it are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fields or the declared initialization data are truncated, or an unsupported-version
    /// error for versions other than 1
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "vpcC", &[1])?.version;
        let profile = reader.u8()?;
        let level = reader.u8()?;
        let depth_byte = reader.u8()?;
        let colour_primaries = reader.u8()?;
        let transfer_characteristics = reader.u8()?;
        let matrix_coefficients = reader.u8()?;
        let codec_initialization_len = usize::from(u16::from_be_bytes(reader.array()?));
        reader.skip(codec_initialization_len)?;
        check_no_trailing_bytes(&reader, problems);
        if codec_initialization_len != 0
        {
            problems.push(format!("{} bytes of codec initialization data; VP8 and VP9 must have none", codec_initialization_len));
        }

        Ok(VpConfigurationBox {
            version,
            profile,
            level,
            bit_depth: depth_byte >> 4,
            chroma_subsampling: (depth_byte >> 1) & 0x07,
            full_range: depth_byte & 0x01 != 0,
            colour_primaries,
            transfer_characteristics,
            matrix_coefficients,
            codec_initialization_len
        })
    }
}

impl fmt::Display for VpConfigurationBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let subsampling = match self.chroma_subsampling
        {
            | 0 => "4:2:0 (vertical)",
            | 1 => "4:2:0 (colocated with luma)",
            | 2 => "4:2:2",
            | 3 => "4:4:4",
            | _ => "reserved"
        };
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Profile: {}", self.profile)?;
        writeln!(f, "Level: {}.{} ({})", self.level / 10, self.level % 10, self.level)?;
        writeln!(f, "Bit Depth: {}", self.bit_depth)?;
        writeln!(f, "Chroma Subsampling: {} ({})", subsampling, self.chroma_subsampling)?;
        writeln!(f, "Full Range: {}", self.full_range)?;
        writeln!(f, "Colour Primaries: {} ({})", primaries_name(u16::from(self.colour_primaries)), self.colour_primaries)?;
        writeln!(f, "Transfer Characteristics: {} ({})", transfer_name(u16::from(self.transfer_characteristics)), self.transfer_characteristics)?;
        writeln!(f, "Matrix Coefficients: {} ({})", matrix_name(u16::from(self.matrix_coefficients)), self.matrix_coefficients)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    /// vpcC payload: profile 2, level 3.1, 10-bit 4:2:2, BT.2020 primaries, PQ transfer, BT.2020 matrix
    const PAYLOAD: [u8; 12] = [1, 0, 0, 0, 2, 31, 0xA4, 9, 16, 9, 0, 0];

    #[test]
    fn test_fields_and_problems()
    {
        let mut problems = Vec::new();
        let vpcc = VpConfigurationBox::parse(&[1, 0, 0, 0, 2, 31, 0xA4, 9, 16, 9, 0, 0], &mut problems).unwrap();
        assert_eq!((vpcc.profile, vpcc.bit_depth, vpcc.chroma_subsampling, vpcc.full_range), (2, 10, 2, false));
        assert!(vpcc.to_string().contains("Transfer Characteristics: PQ (SMPTE ST 2084) (16)"), "{}", vpcc);
        assert!(problems.is_empty());

        VpConfigurationBox::parse(&[1, 0, 0, 0, 0, 10, 0x80, 1, 1, 1, 0, 1, 0xAA], &mut problems).unwrap();
        assert_eq!(problems, ["1 bytes of codec initialization data; VP8 and VP9 must have none"]);
        assert!(VpConfigurationBox::parse(&[1, 0, 0, 0, 0, 10, 0x80, 1, 1, 1, 0, 2, 0xAA], &mut Vec::new()).is_err());
        assert!(VpConfigurationBox::parse(&[0; 12], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_truncated_payload_is_an_error()
    {
        for len in 0..PAYLOAD.len()
        {
            let error = VpConfigurationBox::parse(&PAYLOAD[..len], &mut Vec::new()).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_display_lists_every_field()
    {
        let vpcc = VpConfigurationBox::parse(&PAYLOAD, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&vpcc),
            "Version: 1\nProfile: 2\nLevel: 3.1 (31)\nBit Depth: 10\nChroma Subsampling: 4:2:2 (2)\nFull Range: false\nColour Primaries: BT.2020 (9)\nTransfer \
             Characteristics: PQ (SMPTE ST 2084) (16)\nMatrix Coefficients: BT.2020 non-constant luminance (9)\n"
        );
    }

    #[test]
    fn test_chroma_subsampling_names()
    {
        let names: Vec<String> = (0..8u8)
            .map(|chroma| {
                let mut payload = PAYLOAD;
                payload[6] = chroma << 1;
                let vpcc = VpConfigurationBox::parse(&payload, &mut Vec::new()).unwrap();
                vpcc.to_string().lines().find(|line| line.starts_with("Chroma")).unwrap().to_string()
            })
            .collect();
        assert_eq!(&names[..5], [
            "Chroma Subsampling: 4:2:0 (vertical) (0)", "Chroma Subsampling: 4:2:0 (colocated with luma) (1)", "Chroma Subsampling: 4:2:2 (2)",
            "Chroma Subsampling: 4:4:4 (3)", "Chroma Subsampling: reserved (4)"
        ]);
        assert_eq!(names[7], "Chroma Subsampling: reserved (7)");
    }
}
