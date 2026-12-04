use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, read_versioned_u64}
};

/// Seconds between the NTP epoch (1900) and the Unix epoch (1970)
const NTP_UNIX_OFFSET: u64 = 2_208_988_800;

/// Producer Reference Time Box (prft): wall-clock time at which a media time was produced
#[derive(Debug, Clone)]
pub struct ProducerReferenceTimeBox
{
    pub version:            u8,
    pub reference_track_id: u32,
    /// NTP timestamp: seconds since 1900 in the upper 32 bits, fraction in the lower 32 bits
    pub ntp_timestamp:      u64,
    pub media_time:         u64
}

impl ProducerReferenceTimeBox
{
    /// Parse prft (Producer Reference Time) box; the media time is 32 bits in version 0 and 64 bits in version 1
    ///
    /// # Errors
    ///
    /// Returns an error if the payload is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "prft", &[0, 1])?.version;
        Ok(ProducerReferenceTimeBox {
            version,
            reference_track_id: reader.u32()?,
            ntp_timestamp: reader.u64()?,
            media_time: read_versioned_u64(&mut reader, version)?
        })
    }
}

impl fmt::Display for ProducerReferenceTimeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let seconds = self.ntp_timestamp >> 32;
        let fraction = (self.ntp_timestamp & 0xFFFF_FFFF) as f64 / 4_294_967_296.0;
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Reference Track ID: {}", self.reference_track_id)?;
        writeln!(f, "NTP Timestamp: {:.6} s since 1900 (Unix time {:.6})", seconds as f64 + fraction, seconds.saturating_sub(NTP_UNIX_OFFSET) as f64 + fraction)?;
        writeln!(f, "Media Time: {} units", self.media_time)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_prft_versions_and_timestamp()
    {
        let ntp = (NTP_UNIX_OFFSET + 10) << 32 | 0x8000_0000;
        let v0 = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &ntp.to_be_bytes(), &[0, 0, 0, 5]].concat();
        let prft = ProducerReferenceTimeBox::parse(&v0, &mut Vec::new()).unwrap();
        assert_eq!((prft.reference_track_id, prft.media_time), (1, 5));
        assert!(prft.to_string().contains("Unix time 10.500000"));

        let v1 = [&[1, 0, 0, 0, 0, 0, 0, 1][..], &ntp.to_be_bytes(), &[0, 0, 0, 1, 0, 0, 0, 0]].concat();
        assert_eq!(ProducerReferenceTimeBox::parse(&v1, &mut Vec::new()).unwrap().media_time, 1 << 32);
        assert!(ProducerReferenceTimeBox::parse(&v1[..19], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_truncated_payload_errors()
    {
        let v1 = [&[1, 0, 0, 0, 0, 0, 0, 1][..], &[0; 8], &[0, 0, 0, 1, 0, 0, 0, 0]].concat();
        for len in 0..v1.len()
        {
            assert!(ProducerReferenceTimeBox::parse(&v1[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
    }

    #[test]
    fn test_display_shows_ntp_and_unix_time()
    {
        let ntp = (NTP_UNIX_OFFSET + 10) << 32 | 0x8000_0000;
        let prft = ProducerReferenceTimeBox::parse(&[&[0, 0, 0, 0, 0, 0, 0, 2][..], &ntp.to_be_bytes(), &[0, 0, 0, 5]].concat(), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&prft),
            "Version: 0\nReference Track ID: 2\nNTP Timestamp: 2208988810.500000 s since 1900 (Unix time 10.500000)\nMedia Time: 5 units\n"
        );
    }
}
