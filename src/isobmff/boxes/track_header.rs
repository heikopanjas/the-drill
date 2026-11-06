use std::fmt;

use anyhow::anyhow;

use crate::{Result, byte_reader::ByteReader};

/// Track Header Box (tkhd)
#[derive(Debug, Clone)]
pub struct TrackHeaderBox
{
    pub version:           u8,
    pub flags:             u32,
    pub creation_time:     u64,
    pub modification_time: u64,
    pub track_id:          u32,
    pub duration:          u64,
    pub layer:             i16,
    pub alternate_group:   i16,
    pub volume:            f64,
    pub width:             f64,
    pub height:            f64
}

impl TrackHeaderBox
{
    /// Parse tkhd (Track Header) box
    ///
    /// Version 0 requires the complete 84-byte payload and version 1 the complete 96-byte payload.
    ///
    /// # Errors
    ///
    /// Returns an error if the version is unsupported or the payload is shorter than its version's layout
    pub fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = reader.u8()?;
        let flags = reader.u24()?;

        let (creation_time, modification_time, track_id, duration) = match version
        {
            | 0 =>
            {
                let creation = u64::from(reader.u32()?);
                let modification = u64::from(reader.u32()?);
                let id = reader.u32()?;
                reader.skip(4)?; // reserved
                (creation, modification, id, u64::from(reader.u32()?))
            }
            | 1 =>
            {
                let creation = reader.u64()?;
                let modification = reader.u64()?;
                let id = reader.u32()?;
                reader.skip(4)?; // reserved
                (creation, modification, id, reader.u64()?)
            }
            | _ => return Err(anyhow!("Unsupported tkhd version {}", version))
        };

        reader.skip(8)?; // reserved
        let layer = reader.i16()?;
        let alternate_group = reader.i16()?;
        let volume = f64::from(reader.i16()?) / 256.0;
        reader.skip(2 + 36)?; // reserved, transformation matrix
        let width = f64::from(reader.u32()?) / 65536.0;
        let height = f64::from(reader.u32()?) / 65536.0;

        Ok(TrackHeaderBox { version, flags, creation_time, modification_time, track_id, duration, layer, alternate_group, volume, width, height })
    }
}

impl fmt::Display for TrackHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(
            f,
            "Flags: 0x{:06X} (Track enabled: {}, In movie: {}, In preview: {})",
            self.flags,
            (self.flags & 0x01) != 0,
            (self.flags & 0x02) != 0,
            (self.flags & 0x04) != 0
        )?;
        writeln!(f, "Creation Time: {} (Mac epoch)", self.creation_time)?;
        writeln!(f, "Modification Time: {} (Mac epoch)", self.modification_time)?;
        writeln!(f, "Track ID: {}", self.track_id)?;
        writeln!(f, "Duration: {} units", self.duration)?;
        writeln!(f, "Layer: {}", self.layer)?;
        writeln!(f, "Alternate Group: {}", self.alternate_group)?;
        writeln!(f, "Volume: {:.2}", self.volume)?;
        writeln!(f, "Width: {:.2} pixels", self.width)?;
        writeln!(f, "Height: {:.2} pixels", self.height)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    /// Builds a complete tkhd payload with distinct non-zero field values
    fn tkhd_payload(version: u8) -> Vec<u8>
    {
        let mut payload = vec![version, 0x00, 0x00, 0x07];
        if version == 1
        {
            payload.extend(10u64.to_be_bytes());
            payload.extend(20u64.to_be_bytes());
            payload.extend(3u32.to_be_bytes());
            payload.extend([0; 4]);
            payload.extend(40u64.to_be_bytes());
        }
        else
        {
            payload.extend(10u32.to_be_bytes());
            payload.extend(20u32.to_be_bytes());
            payload.extend(3u32.to_be_bytes());
            payload.extend([0; 4]);
            payload.extend(40u32.to_be_bytes());
        }
        payload.extend([0; 8]);
        payload.extend((-1i16).to_be_bytes());
        payload.extend(2i16.to_be_bytes());
        payload.extend(0x0100i16.to_be_bytes());
        payload.extend([0; 2 + 36]);
        payload.extend((1920u32 << 16).to_be_bytes());
        payload.extend((1080u32 << 16).to_be_bytes());
        payload
    }

    #[test]
    fn test_parse_complete_layouts_decodes_all_fields()
    {
        for (version, expected_len) in [(0u8, 84usize), (1, 96)]
        {
            let payload = tkhd_payload(version);
            assert_eq!(payload.len(), expected_len);

            let tkhd = TrackHeaderBox::parse(&payload).unwrap();
            assert_eq!(tkhd.version, version);
            assert_eq!(tkhd.flags, 7);
            assert_eq!(tkhd.creation_time, 10);
            assert_eq!(tkhd.modification_time, 20);
            assert_eq!(tkhd.track_id, 3);
            assert_eq!(tkhd.duration, 40);
            assert_eq!(tkhd.layer, -1);
            assert_eq!(tkhd.alternate_group, 2);
            assert_eq!(tkhd.volume, 1.0);
            assert_eq!(tkhd.width, 1920.0);
            assert_eq!(tkhd.height, 1080.0);
        }
    }

    #[test]
    fn test_parse_every_truncated_length_errors()
    {
        for version in [0u8, 1]
        {
            let payload = tkhd_payload(version);
            for len in 0..payload.len()
            {
                assert!(TrackHeaderBox::parse(&payload[..len]).is_err(), "version {} length {} must be rejected", version, len);
            }
        }
    }

    #[test]
    fn test_parse_unknown_version_errors()
    {
        let mut payload = tkhd_payload(1);
        payload[0] = 2;
        assert!(TrackHeaderBox::parse(&payload).is_err());
    }
}
