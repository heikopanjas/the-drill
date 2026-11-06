use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::fields::{FullBoxHeader, decode_utf8},
    printable::Printable
};

/// Characters of XML text shown before the rest is summarized
const SHOWN_CHARACTERS: usize = 200;

/// XML Box (xml ) or Binary XML Box (bxml)
#[derive(Debug, Clone)]
pub enum XmlBox
{
    /// XML text, in UTF-8 or, with a byte order mark, UTF-16
    Text
    {
        text: String
    },
    /// Binary XML, which is not decoded
    Binary
    {
        len: usize
    }
}

impl XmlBox
{
    /// Parse xml (XML) box; invalid UTF-8 or UTF-16 is recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse_text(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        FullBoxHeader::read(&mut reader, "xml ", &[0])?;
        let bytes = reader.bytes(reader.remaining())?;
        let text = match bytes
        {
            | [0xFE, 0xFF, rest @ ..] | [0xFF, 0xFE, rest @ ..] =>
            {
                let big_endian = bytes[0] == 0xFE;
                let (units, odd) = rest.as_chunks::<2>();
                if odd.is_empty() == false
                {
                    problems.push("UTF-16 XML has an odd number of bytes".to_string());
                }
                let units: Vec<u16> = units
                    .iter()
                    .map(|&pair| {
                        if big_endian == true
                        {
                            u16::from_be_bytes(pair)
                        }
                        else
                        {
                            u16::from_le_bytes(pair)
                        }
                    })
                    .collect();
                String::from_utf16(&units).unwrap_or_else(|_| {
                    problems.push("XML is not valid UTF-16".to_string());
                    String::from_utf16_lossy(&units)
                })
            }
            | _ => decode_utf8(bytes, "XML", problems)
        };
        Ok(XmlBox::Text { text: text.trim_end_matches('\0').to_string() })
    }

    /// Parse bxml (Binary XML) box; the binary XML is not decoded
    ///
    /// # Errors
    ///
    /// Returns an error if the FullBox header is truncated, or an unsupported-version error
    pub fn parse_binary(data: &[u8], _problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        FullBoxHeader::read(&mut reader, "bxml", &[0])?;
        Ok(XmlBox::Binary { len: reader.remaining() })
    }
}

impl fmt::Display for XmlBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | XmlBox::Text { text } =>
            {
                let shown: String = text.chars().take(SHOWN_CHARACTERS).collect();
                let more = text.chars().count().saturating_sub(SHOWN_CHARACTERS);
                writeln!(f, "XML: {} bytes", text.len())?;
                write!(f, "Text: \"{}\"", Printable(&shown))?;
                if more > 0
                {
                    write!(f, " ... {} more characters", more)?;
                }
                writeln!(f)
            }
            | XmlBox::Binary { len } => writeln!(f, "Binary XML: {} bytes (not decoded)", len)
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_utf8_utf16_and_binary()
    {
        let mut problems = Vec::new();
        let XmlBox::Text { text } = XmlBox::parse_text(&[&[0, 0, 0, 0][..], b"<a>\n</a>\0"].concat(), &mut problems).unwrap()
        else
        {
            panic!("text expected");
        };
        assert_eq!(text, "<a>\n</a>");
        let utf16 = XmlBox::parse_text(&[0, 0, 0, 0, 0xFF, 0xFE, b'<', 0, b'b', 0, b'/', 0, b'>', 0], &mut problems).unwrap();
        assert!(utf16.to_string().contains("Text: \"<b/>\""));
        assert!(problems.is_empty());

        let long = XmlBox::parse_text(&[&[0, 0, 0, 0][..], &[b'x'; 250]].concat(), &mut problems).unwrap();
        assert!(long.to_string().ends_with("... 50 more characters\n"));
        assert_eq!(XmlBox::parse_binary(&[0, 0, 0, 0, 1, 2], &mut problems).unwrap().to_string(), "Binary XML: 2 bytes (not decoded)\n");
        XmlBox::parse_text(&[0, 0, 0, 0, 0xFE, 0xFF, 0xD8, 0x00, 0], &mut problems).unwrap();
        assert_eq!(problems, ["UTF-16 XML has an odd number of bytes", "XML is not valid UTF-16"]);
    }
}
