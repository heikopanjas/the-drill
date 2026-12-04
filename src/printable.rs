//! Safe display of text taken from media files

use std::fmt::{self, Write};

/// Displays file-provided text with control and bidirectional formatting characters escaped
///
/// Text from media files may contain terminal control sequences or characters that reorder the displayed text.
/// Escaping them keeps every value on its line and prevents a file from controlling the terminal. Escaped characters are
/// shown in Rust notation, such as `\n` or `\u{1b}`.
pub struct Printable<'a>(pub &'a str);

impl fmt::Display for Printable<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        for character in self.0.chars()
        {
            if character.is_control() == true || matches!(character, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
            {
                write!(f, "{}", character.escape_debug())?;
            }
            else
            {
                f.write_char(character)?;
            }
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

    #[test]
    fn test_escapes_control_and_bidi_characters_only()
    {
        assert_eq!(Printable("Title ©\"quoted\"").to_string(), "Title ©\"quoted\"");
        assert_eq!(Printable("line\nbreak\ttab").to_string(), "line\\nbreak\\ttab");
        assert_eq!(Printable("\u{1b}[31mred").to_string(), "\\u{1b}[31mred");
        assert_eq!(Printable("abc\u{202e}def").to_string(), "abc\\u{202e}def");
        assert_eq!(display_with_failures(&Printable("a\u{7}b")), "a\\u{7}b");
    }
}
