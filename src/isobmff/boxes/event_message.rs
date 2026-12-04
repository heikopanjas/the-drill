use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, check_timescale, read_null_terminated},
    printable::Printable
};

/// Event Message Box (emsg): a timed event for the application, such as an ad marker
#[derive(Debug, Clone)]
pub struct EventMessageBox
{
    pub version:          u8,
    pub scheme_id_uri:    String,
    pub value:            String,
    pub timescale:        u32,
    /// Version 0: delta from the segment's earliest presentation time; version 1: absolute presentation time
    pub presentation:     u64,
    pub event_duration:   u32,
    pub id:               u32,
    pub message_data_len: usize
}

impl EventMessageBox
{
    /// Parse emsg (Event Message) box
    ///
    /// Version 0 starts with the scheme URI and value strings, version 1 with the timing fields and a 64-bit presentation
    /// time. Missing string terminators, invalid UTF-8 and a zero timescale are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fixed fields are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "emsg", &[0, 1])?.version;

        let emsg = if version == 0
        {
            let (scheme_id_uri, rest) = read_null_terminated(reader.rest(), "scheme_id_uri", problems);
            let (value, rest) = read_null_terminated(rest, "value", problems);
            let mut reader = ByteReader::new(rest);
            EventMessageBox {
                version,
                scheme_id_uri,
                value,
                timescale: reader.u32()?,
                presentation: u64::from(reader.u32()?),
                event_duration: reader.u32()?,
                id: reader.u32()?,
                message_data_len: reader.remaining()
            }
        }
        else
        {
            let timescale = reader.u32()?;
            let presentation = reader.u64()?;
            let event_duration = reader.u32()?;
            let id = reader.u32()?;
            let (scheme_id_uri, rest) = read_null_terminated(reader.rest(), "scheme_id_uri", problems);
            let (value, rest) = read_null_terminated(rest, "value", problems);
            EventMessageBox { version, scheme_id_uri, value, timescale, presentation, event_duration, id, message_data_len: rest.len() }
        };
        check_timescale(emsg.timescale, problems);
        Ok(emsg)
    }
}

impl fmt::Display for EventMessageBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Scheme ID URI: \"{}\"", Printable(&self.scheme_id_uri))?;
        writeln!(f, "Value: \"{}\"", Printable(&self.value))?;
        writeln!(f, "Timescale: {} units/second", self.timescale)?;
        if self.version == 0
        {
            writeln!(f, "Presentation Time Delta: {} units", self.presentation)?;
        }
        else
        {
            writeln!(f, "Presentation Time: {} units", self.presentation)?;
        }
        writeln!(f, "Event Duration: {} units", self.event_duration)?;
        writeln!(f, "ID: {}", self.id)?;
        writeln!(f, "Message Data: {} bytes", self.message_data_len)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_emsg_versions()
    {
        let mut problems = Vec::new();
        let timing: Vec<u8> = [1000u32, 500, 100, 7].iter().flat_map(|value| value.to_be_bytes()).collect();
        let v0 = [&[0, 0, 0, 0][..], b"urn:scte:scte35:2013:bin\0", b"1\0", &timing, b"payload"].concat();
        let emsg = EventMessageBox::parse(&v0, &mut problems).unwrap();
        assert_eq!(
            (emsg.scheme_id_uri.as_str(), emsg.value.as_str(), emsg.presentation, emsg.id, emsg.message_data_len),
            ("urn:scte:scte35:2013:bin", "1", 500, 7, 7)
        );

        let v1 = [&[1, 0, 0, 0][..], &1000u32.to_be_bytes(), &(1u64 << 33).to_be_bytes(), &100u32.to_be_bytes(), &7u32.to_be_bytes(), b"urn:x\0\0"].concat();
        let emsg = EventMessageBox::parse(&v1, &mut problems).unwrap();
        assert_eq!((emsg.presentation, emsg.value.as_str(), emsg.message_data_len), (1 << 33, "", 0));
        assert!(problems.is_empty());

        assert!(EventMessageBox::parse(&[&[0, 0, 0, 0][..], b"a\0b\0", &[0; 15]].concat(), &mut Vec::new()).is_err());
    }

    /// Returns the timing fields timescale 1000, presentation 500, duration 100 and ID 7, in version 0 order
    fn timing_v0() -> Vec<u8>
    {
        [1000u32, 500, 100, 7].iter().flat_map(|value| value.to_be_bytes()).collect()
    }

    #[test]
    fn test_truncated_fixed_fields_error()
    {
        let v0 = [&[0, 0, 0, 0][..], b"a\0b\0", &timing_v0()].concat();
        for len in 0..v0.len()
        {
            assert!(EventMessageBox::parse(&v0[..len], &mut Vec::new()).is_err(), "version 0 length {}", len);
        }
        let v1 = [&[1, 0, 0, 0][..], &1000u32.to_be_bytes(), &500u64.to_be_bytes(), &100u32.to_be_bytes(), &7u32.to_be_bytes()].concat();
        for len in 0..v1.len()
        {
            assert!(EventMessageBox::parse(&v1[..len], &mut Vec::new()).is_err(), "version 1 length {}", len);
        }
    }

    #[test]
    fn test_display_names_the_presentation_field_by_version()
    {
        let v0 = EventMessageBox::parse(&[&[0, 0, 0, 0][..], b"urn:x\0v\0", &timing_v0(), b"data"].concat(), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&v0),
            "Version: 0\nScheme ID URI: \"urn:x\"\nValue: \"v\"\nTimescale: 1000 units/second\nPresentation Time Delta: 500 units\nEvent Duration: 100 units\nID: \
             7\nMessage Data: 4 bytes\n"
        );
        let v1 = [&[1, 0, 0, 0][..], &1000u32.to_be_bytes(), &500u64.to_be_bytes(), &100u32.to_be_bytes(), &7u32.to_be_bytes(), b"urn:x\0v\0"].concat();
        let v1 = EventMessageBox::parse(&v1, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&v1),
            "Version: 1\nScheme ID URI: \"urn:x\"\nValue: \"v\"\nTimescale: 1000 units/second\nPresentation Time: 500 units\nEvent Duration: 100 units\nID: \
             7\nMessage Data: 0 bytes\n"
        );
    }
}
