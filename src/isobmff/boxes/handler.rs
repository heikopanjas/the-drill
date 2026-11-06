use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, check_padding, decode_utf8, read_null_terminated},
        fourcc::FourCc
    },
    printable::Printable
};

/// Handler Reference Box (hdlr)
#[derive(Debug, Clone)]
pub struct HandlerBox
{
    pub version:        u8,
    /// QuickTime component type (`mhlr` or `dhlr`); zero in ISO files, where the field is `pre_defined`
    pub component_type: FourCc,
    pub handler_type:   FourCc,
    pub manufacturer:   String,
    pub name:           String
}

impl HandlerBox
{
    /// Parse hdlr (Handler Reference) box
    ///
    /// ISO handler names are null-terminated UTF-8; QuickTime component handlers (`mhlr`, `dhlr`) store a counted
    /// string whose first byte is its length. A missing terminator, invalid UTF-8 or non-zero bytes after the name are
    /// recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the 24-byte fixed part is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "hdlr", &[0])?.version;
        let component_type = FourCc(reader.array()?);
        let handler_type = FourCc(reader.array()?);
        let reserved = reader.bytes(12)?;
        // QuickTime stores the component manufacturer in the first reserved word
        let manufacturer = String::from_utf8_lossy(&reserved[..4]).trim_end_matches('\0').to_string();
        let name_bytes = reader.bytes(reader.remaining())?;

        let is_counted = matches!(component_type.as_bytes(), b"mhlr" | b"dhlr") && name_bytes.first().is_some_and(|&len| usize::from(len) == name_bytes.len() - 1);
        let name = if is_counted == true
        {
            decode_utf8(&name_bytes[1..], "handler name", problems)
        }
        else
        {
            let (name, rest) = read_null_terminated(name_bytes, "handler name", problems);
            check_padding(rest, "the handler name", problems);
            name
        };

        Ok(HandlerBox { version, component_type, handler_type, manufacturer, name })
    }

    /// Get human-readable handler type name
    fn get_handler_name(handler_type: &FourCc) -> &'static str
    {
        match handler_type.as_bytes()
        {
            | b"vide" => "Video Track",
            | b"soun" => "Audio Track",
            | b"hint" => "Hint Track",
            | b"meta" => "Metadata Track",
            | b"mdir" => "Metadata Directory",
            | b"mdta" => "Metadata Keys",
            | b"auxv" => "Auxiliary Video Track",
            | b"text" => "Text/Subtitle Track",
            | b"sbtl" => "Subtitle Track",
            | b"subt" => "Subtitle Track",
            | b"clcp" => "Closed Caption Track",
            | b"tmcd" => "Timecode Track",
            | b"pict" => "Picture Items or Image Sequence",
            | b"alis" => "Alias Data Reference",
            | b"url " => "URL Data Reference",
            | _ => "Unknown Handler"
        }
    }
}

impl fmt::Display for HandlerBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        if self.component_type != &[0; 4]
        {
            writeln!(f, "Component Type: '{}' (QuickTime)", self.component_type)?;
        }
        writeln!(f, "Handler Type: '{}' ({})", self.handler_type, Self::get_handler_name(&self.handler_type))?;
        if self.manufacturer.is_empty() == false && self.manufacturer.chars().any(|c| c.is_alphanumeric()) == true
        {
            writeln!(f, "Manufacturer: '{}'", Printable(&self.manufacturer))?;
        }
        if self.name.is_empty() == false
        {
            writeln!(f, "Name: \"{}\"", Printable(&self.name))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::diagnostic::Unsupported;

    /// Builds an hdlr payload with the given component type, handler type and name bytes
    fn hdlr_payload(component_type: &[u8; 4], handler_type: &[u8; 4], name: &[u8]) -> Vec<u8>
    {
        [&[0, 0, 0, 0][..], component_type, handler_type, b"appl", &[0; 8], name].concat()
    }

    #[test]
    fn test_parse_iso_null_terminated_name()
    {
        let mut problems = Vec::new();
        let hdlr = HandlerBox::parse(&hdlr_payload(&[0; 4], b"vide", b"VideoHandler\0"), &mut problems).unwrap();
        assert_eq!(hdlr.handler_type, b"vide");
        assert_eq!(hdlr.name, "VideoHandler");
        assert_eq!(hdlr.manufacturer, "appl");
        assert!(problems.is_empty());

        // Zero padding after the terminator is permitted
        HandlerBox::parse(&hdlr_payload(&[0; 4], b"soun", b"Sound\0\0\0"), &mut problems).unwrap();
        assert!(problems.is_empty());
    }

    #[test]
    fn test_parse_quicktime_counted_name()
    {
        let mut problems = Vec::new();
        let hdlr = HandlerBox::parse(&hdlr_payload(b"mhlr", b"vide", b"\x0bApple Video"), &mut problems).unwrap();
        assert_eq!(hdlr.component_type, b"mhlr");
        assert_eq!(hdlr.name, "Apple Video");
        assert!(problems.is_empty());
        assert!(hdlr.to_string().contains("Component Type: 'mhlr' (QuickTime)"));
    }

    #[test]
    fn test_parse_reports_name_problems()
    {
        let mut problems = Vec::new();
        HandlerBox::parse(&hdlr_payload(&[0; 4], b"vide", b"Open"), &mut problems).unwrap();
        HandlerBox::parse(&hdlr_payload(&[0; 4], b"vide", b"\xFF\0"), &mut problems).unwrap();
        HandlerBox::parse(&hdlr_payload(&[0; 4], b"vide", b"Name\0junk"), &mut problems).unwrap();
        HandlerBox::parse(&hdlr_payload(&[0; 4], b"vide", b""), &mut problems).unwrap();
        assert_eq!(problems, [
            "handler name is not null-terminated", "handler name is not valid UTF-8", "4 unexpected bytes after the handler name",
            "handler name is not null-terminated"
        ]);
    }

    #[test]
    fn test_parse_short_and_unsupported()
    {
        let payload = hdlr_payload(&[0; 4], b"vide", b"");
        for len in 0..payload.len()
        {
            assert!(HandlerBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        let mut payload = hdlr_payload(&[0; 4], b"vide", b"\0");
        payload[0] = 1;
        assert!(HandlerBox::parse(&payload, &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }
}
