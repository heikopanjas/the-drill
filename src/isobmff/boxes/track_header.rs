use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{Duration, FullBoxHeader, Matrix, read_versioned_u64}
};

/// Track Header Box (tkhd)
#[derive(Debug, Clone)]
pub struct TrackHeaderBox
{
    pub version:           u8,
    pub flags:             u32,
    pub creation_time:     u64,
    pub modification_time: u64,
    pub track_id:          u32,
    pub duration:          Duration,
    pub layer:             i16,
    pub alternate_group:   i16,
    pub volume:            f64,
    pub matrix:            Matrix,
    pub width:             f64,
    pub height:            f64
}

impl TrackHeaderBox
{
    /// Parse tkhd (Track Header) box
    ///
    /// Version 0 requires the complete 84-byte payload and version 1 the complete 96-byte payload. A zero track ID is
    /// recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is shorter than its version's layout, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "tkhd", &[0, 1])?;
        let creation_time = read_versioned_u64(&mut reader, version)?;
        let modification_time = read_versioned_u64(&mut reader, version)?;
        let track_id = reader.u32()?;
        reader.skip(4)?; // reserved
        let duration = Duration::read(&mut reader, version)?;
        reader.skip(8)?; // reserved
        let layer = reader.i16()?;
        let alternate_group = reader.i16()?;
        let volume = f64::from(reader.i16()?) / 256.0;
        reader.skip(2)?; // reserved
        let matrix = Matrix::read(&mut reader)?;
        let width = f64::from(reader.u32()?) / 65536.0;
        let height = f64::from(reader.u32()?) / 65536.0;

        if track_id == 0
        {
            problems.push("track_ID is 0, which is not a valid track ID".to_string());
        }

        Ok(TrackHeaderBox { version, flags, creation_time, modification_time, track_id, duration, layer, alternate_group, volume, matrix, width, height })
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
        match self.duration
        {
            | Duration::Known(units) => writeln!(f, "Duration: {} units", units)?,
            | Duration::Unknown => writeln!(f, "Duration: unknown (all bits set)")?
        }
        writeln!(f, "Layer: {}", self.layer)?;
        writeln!(f, "Alternate Group: {}", self.alternate_group)?;
        writeln!(f, "Volume: {:.2}", self.volume)?;
        writeln!(f, "Matrix: {}", self.matrix)?;
        writeln!(f, "Width: {:.2} pixels", self.width)?;
        writeln!(f, "Height: {:.2} pixels", self.height)?;
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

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
        payload.extend([0; 2]);
        for value in Matrix::IDENTITY.0
        {
            payload.extend(value.to_be_bytes());
        }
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

            let tkhd = TrackHeaderBox::parse(&payload, &mut Vec::new()).unwrap();
            assert_eq!(tkhd.version, version);
            assert_eq!(tkhd.flags, 7);
            assert_eq!(tkhd.creation_time, 10);
            assert_eq!(tkhd.modification_time, 20);
            assert_eq!(tkhd.track_id, 3);
            assert_eq!(tkhd.duration, Duration::Known(40));
            assert_eq!(tkhd.layer, -1);
            assert_eq!(tkhd.alternate_group, 2);
            assert_eq!(tkhd.volume, 1.0);
            assert_eq!(tkhd.width, 1920.0);
            assert_eq!(tkhd.height, 1080.0);
            assert_eq!(tkhd.matrix, Matrix::IDENTITY);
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
                assert!(TrackHeaderBox::parse(&payload[..len], &mut Vec::new()).is_err(), "version {} length {} must be rejected", version, len);
            }
        }
    }

    #[test]
    fn test_parse_unknown_version_errors()
    {
        let mut payload = tkhd_payload(1);
        payload[0] = 2;
        assert!(TrackHeaderBox::parse(&payload, &mut Vec::new()).unwrap_err().is::<crate::diagnostic::Unsupported>());
    }

    #[test]
    fn test_parse_reports_zero_track_id()
    {
        let mut payload = tkhd_payload(0);
        payload[12..16].copy_from_slice(&[0; 4]);
        let mut problems = Vec::new();
        TrackHeaderBox::parse(&payload, &mut problems).unwrap();
        assert_eq!(problems, ["track_ID is 0, which is not a valid track ID"]);
    }

    #[test]
    fn test_display_known_and_unknown_duration()
    {
        let known = TrackHeaderBox::parse(&tkhd_payload(0), &mut Vec::new()).unwrap();
        let text = "Version: 0\nFlags: 0x000007 (Track enabled: true, In movie: true, In preview: true)\nCreation Time: 10 (Mac epoch)\nModification Time: 20 (Mac \
                    epoch)\nTrack ID: 3\nDuration: 40 units\nLayer: -1\nAlternate Group: 2\nVolume: 1.00\nMatrix: identity\nWidth: 1920.00 pixels\nHeight: 1080.00 \
                    pixels\n";
        assert_eq!(display_with_failures(&known), text);
        let mut payload = tkhd_payload(0);
        payload[20..24].copy_from_slice(&[0xFF; 4]);
        let unknown = TrackHeaderBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&unknown), text.replace("Duration: 40 units", "Duration: unknown (all bits set)"));
    }
}
