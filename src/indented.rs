//! Display of multi-line content with every line indented

use std::fmt;

/// Displays the lines of `content`, each prefixed with `indent`; empty lines stay empty, without trailing spaces
pub struct Indented<'a>
{
    pub content: &'a dyn fmt::Display,
    pub indent:  &'a str
}

impl fmt::Display for Indented<'_>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        for line in self.content.to_string().lines()
        {
            if line.is_empty() == false
            {
                writeln!(f, "{}{}", self.indent, line)?;
            }
            else
            {
                writeln!(f)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_indents_non_empty_lines_only()
    {
        assert_eq!(Indented { content: &"a\n\nb", indent: "  " }.to_string(), "  a\n\n  b\n");
        assert!(Indented { content: &"", indent: "  " }.to_string().is_empty());
    }
}
