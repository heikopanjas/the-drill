use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, decode_language, decode_utf8},
        mac_roman::decode_mac_roman
    },
    printable::Printable
};

/// Language codes below this value are classic Mac language codes; higher values are packed ISO 639-2 codes
const FIRST_PACKED_LANGUAGE: u16 = 0x400;

/// Returns the name of a Mac language code whose script is Mac OS Roman
fn mac_roman_language(code: u16) -> Option<&'static str>
{
    match code
    {
        | 0 => Some("English"),
        | 1 => Some("French"),
        | 2 => Some("German"),
        | 3 => Some("Italian"),
        | 4 => Some("Dutch"),
        | 5 => Some("Swedish"),
        | 6 => Some("Spanish"),
        | 7 => Some("Danish"),
        | 8 => Some("Portuguese"),
        | 9 => Some("Norwegian"),
        | 13 => Some("Finnish"),
        | 16 => Some("Maltese"),
        | _ => None
    }
}

/// One text of a QuickTime user data text atom, in one language
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternationalText
{
    pub language_code: u16,
    /// Display name of the language: an ISO 639-2 code or a Mac language name
    pub language:      String,
    /// Decoded text, or `None` if its Mac script encoding is not decoded
    pub text:          Option<String>,
    pub len:           usize
}

/// QuickTime user data text atom (`©xxx` inside `udta`): texts in several languages
#[derive(Debug, Clone)]
pub struct QuickTimeTextBox
{
    pub texts: Vec<InternationalText>
}

impl QuickTimeTextBox
{
    /// Parse a QuickTime user data text atom: entries of a 16-bit size, a 16-bit language code and the text
    ///
    /// Texts with a packed ISO language code are UTF-8; texts with a Mac language code use the Mac script of that
    /// language, of which Mac OS Roman is decoded. Invalid UTF-8, invalid packed language codes and bytes too few for
    /// another entry are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if an entry extends beyond the payload, or the atom holds an iTunes-style `data` box instead
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        if data.get(4..8) == Some(b"data".as_slice())
        {
            return Err(anyhow!("the atom holds an iTunes-style 'data' box, not QuickTime text entries"));
        }
        let mut reader = ByteReader::new(data);
        let mut texts = Vec::new();
        // A failed read leaves the cursor in place, so fewer than 4 bytes for another entry header end the loop
        while let Ok([len_high, len_low, language_high, language_low]) = reader.array()
        {
            let len = usize::from(u16::from_be_bytes([len_high, len_low]));
            let language_code = u16::from_be_bytes([language_high, language_low]);
            let bytes = reader.bytes(len)?;
            let (language, text) = if language_code >= FIRST_PACKED_LANGUAGE
            {
                (decode_language(language_code, problems), Some(decode_utf8(bytes, "text", problems)))
            }
            else
            {
                match mac_roman_language(language_code)
                {
                    | Some(name) => (name.to_string(), Some(decode_mac_roman(bytes))),
                    // ASCII is the same in every Mac script
                    | None => (format!("Mac language {}", language_code), bytes.is_ascii().then(|| String::from_utf8_lossy(bytes).into_owned()))
                }
            };
            texts.push(InternationalText { language_code, language, text, len });
        }
        if reader.remaining() > 0
        {
            problems.push(format!("{} bytes follow the last text entry", reader.remaining()));
        }
        Ok(QuickTimeTextBox { texts })
    }
}

impl fmt::Display for QuickTimeTextBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        for entry in &self.texts
        {
            match &entry.text
            {
                | Some(text) => writeln!(f, "Text: \"{}\" (language: {})", Printable(text), entry.language)?,
                | None => writeln!(f, "Text: {} bytes in the script of {} (not decoded)", entry.len, entry.language)?
            }
        }
        Ok(())
    }
}

/// Copyright Box (cprt)
#[derive(Debug, Clone)]
pub struct CopyrightBox
{
    pub version:  u8,
    pub language: String,
    pub notice:   String
}

impl CopyrightBox
{
    /// Parse cprt (Copyright) box: a packed language code and a null-terminated notice in UTF-8 or, with a byte order
    /// mark, UTF-16
    ///
    /// Invalid text, a missing terminator and an invalid language code are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the language code is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "cprt", &[0])?.version;
        let language = decode_language(u16::from_be_bytes(reader.array()?), problems);
        let bytes = reader.rest();
        let notice = match bytes
        {
            | [0xFE, 0xFF, rest @ ..] =>
            {
                let (units, odd) = rest.as_chunks::<2>();
                let units: Vec<u16> = units.iter().map(|&pair| u16::from_be_bytes(pair)).take_while(|&unit| unit != 0).collect();
                if odd.is_empty() == false || rest.ends_with(&[0, 0]) == false
                {
                    problems.push("UTF-16 notice is not null-terminated".to_string());
                }
                String::from_utf16(&units).unwrap_or_else(|_| {
                    problems.push("notice is not valid UTF-16".to_string());
                    String::from_utf16_lossy(&units)
                })
            }
            | _ =>
            {
                let end = bytes.iter().position(|&byte| byte == 0);
                if end.is_none() == true
                {
                    problems.push("notice is not null-terminated".to_string());
                }
                decode_utf8(&bytes[..end.unwrap_or(bytes.len())], "notice", problems)
            }
        };
        Ok(CopyrightBox { version, language, notice })
    }
}

impl fmt::Display for CopyrightBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Notice: \"{}\" (language: {})", Printable(&self.notice), self.language)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    #[test]
    fn test_quicktime_text_languages()
    {
        let mut problems = Vec::new();
        // Packed 'und' with UTF-8, then Mac English with Mac OS Roman, then Japanese with non-ASCII bytes
        let data = [&[0, 5, 0x55, 0xC4][..], "Café".as_bytes(), &[0, 4, 0, 0], b"Caf\x8E", &[0, 2, 0, 11, 0x82, 0xA0]].concat();
        let text = QuickTimeTextBox::parse(&data, &mut problems).unwrap();
        assert_eq!(text.texts[0].text.as_deref(), Some("Café"));
        assert_eq!((text.texts[1].language.as_str(), text.texts[1].text.as_deref()), ("English", Some("Café")));
        assert_eq!(text.texts[2].text, None);
        assert!(text.to_string().contains("Text: 2 bytes in the script of Mac language 11 (not decoded)"));
        assert!(problems.is_empty(), "{:?}", problems);

        assert!(QuickTimeTextBox::parse(&[0, 9, 0x55, 0xC4, b'x'], &mut Vec::new()).is_err());
        assert!(QuickTimeTextBox::parse(&[0, 0, 0, 16, b'd', b'a', b't', b'a'], &mut Vec::new()).is_err());
        QuickTimeTextBox::parse(&[0, 1, 0x55, 0xC4, b'x', 0], &mut problems).unwrap();
        assert_eq!(problems, ["1 bytes follow the last text entry"]);
    }

    #[test]
    fn test_cprt_encodings()
    {
        let mut problems = Vec::new();
        let utf8 = CopyrightBox::parse(&[&[0, 0, 0, 0, 0x15, 0xC7][..], "© 2026\0".as_bytes()].concat(), &mut problems).unwrap();
        assert_eq!((utf8.language.as_str(), utf8.notice.as_str()), ("eng", "© 2026"));
        let utf16 = CopyrightBox::parse(&[0, 0, 0, 0, 0x15, 0xC7, 0xFE, 0xFF, 0, b'A', 0, 0], &mut problems).unwrap();
        assert_eq!(utf16.notice, "A");
        assert!(problems.is_empty(), "{:?}", problems);
        CopyrightBox::parse(&[0, 0, 0, 0, 0x15, 0xC7, b'A'], &mut problems).unwrap();
        assert_eq!(problems, ["notice is not null-terminated"]);
    }

    #[test]
    fn test_mac_roman_language_names()
    {
        let names: Vec<(u16, &str)> = (0..FIRST_PACKED_LANGUAGE).filter_map(|code| mac_roman_language(code).map(|name| (code, name))).collect();
        assert_eq!(names, [
            (0, "English"),
            (1, "French"),
            (2, "German"),
            (3, "Italian"),
            (4, "Dutch"),
            (5, "Swedish"),
            (6, "Spanish"),
            (7, "Danish"),
            (8, "Portuguese"),
            (9, "Norwegian"),
            (13, "Finnish"),
            (16, "Maltese")
        ]);
    }

    #[test]
    fn test_quicktime_text_ascii_in_other_mac_script_is_decoded()
    {
        let text = QuickTimeTextBox::parse(&[0, 2, 0, 11, b'H', b'i'], &mut Vec::new()).unwrap();
        assert_eq!(text.texts, [InternationalText {
            language_code: 11,
            language:      "Mac language 11".to_string(),
            text:          Some("Hi".to_string()),
            len:           2
        }]);
    }

    #[test]
    fn test_quicktime_text_entry_beyond_payload_fails()
    {
        let error = QuickTimeTextBox::parse(&[0, 3, 0, 0, b'a', b'b'], &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "Need 3 bytes at offset 4, only 2 remain");
        let error = QuickTimeTextBox::parse(&[0, 0, 0, 16, b'd', b'a', b't', b'a'], &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "the atom holds an iTunes-style 'data' box, not QuickTime text entries");
    }

    #[test]
    fn test_quicktime_text_short_tail_is_reported()
    {
        for tail in 1..4
        {
            let mut problems = Vec::new();
            let data = [&[0, 1, 0, 0, b'x'][..], &[0; 3][..tail]].concat();
            let text = QuickTimeTextBox::parse(&data, &mut problems).unwrap();
            assert_eq!(text.texts.len(), 1);
            assert_eq!(problems, [format!("{} bytes follow the last text entry", tail)]);
        }
    }

    #[test]
    fn test_display_quicktime_texts()
    {
        let data = [&[0, 2, 0, 0][..], b"Hi", &[0, 2, 0, 11, 0x82, 0xA0]].concat();
        let text = QuickTimeTextBox::parse(&data, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&text), "Text: \"Hi\" (language: English)\nText: 2 bytes in the script of Mac language 11 (not decoded)\n");
    }

    #[test]
    fn test_cprt_truncated_or_unsupported_fails()
    {
        let payload = [0, 0, 0, 0, 0x15, 0xC7];
        for len in 0..payload.len()
        {
            assert!(CopyrightBox::parse(&payload[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        assert_eq!(CopyrightBox::parse(&payload[..5], &mut Vec::new()).unwrap_err().to_string(), "Need 2 bytes at offset 4, only 1 remain");
        assert!(CopyrightBox::parse(&[1, 0, 0, 0, 0x15, 0xC7], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_cprt_utf16_problems()
    {
        let header = [0, 0, 0, 0, 0x15, 0xC7, 0xFE, 0xFF];
        let mut problems = Vec::new();
        let odd = CopyrightBox::parse(&[&header[..], &[0, b'A', 0, 0, 0]].concat(), &mut problems).unwrap();
        assert_eq!(odd.notice, "A");
        let unterminated = CopyrightBox::parse(&[&header[..], &[0, b'B']].concat(), &mut problems).unwrap();
        assert_eq!(unterminated.notice, "B");
        let unpaired = CopyrightBox::parse(&[&header[..], &[0xD8, 0, 0, 0]].concat(), &mut problems).unwrap();
        assert_eq!(unpaired.notice, "\u{FFFD}");
        assert_eq!(problems, ["UTF-16 notice is not null-terminated", "UTF-16 notice is not null-terminated", "notice is not valid UTF-16"]);
    }

    #[test]
    fn test_display_cprt_lists_version_and_notice()
    {
        let cprt = CopyrightBox::parse(&[&[0, 0, 0, 0, 0x15, 0xC7][..], b"Me\0"].concat(), &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&cprt), "Version: 0\nNotice: \"Me\" (language: eng)\n");
    }
}
