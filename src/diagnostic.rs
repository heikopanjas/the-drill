//! Diagnostics collected while dissecting a file

use std::{fmt, io::Write};

use owo_colors::{OwoColorize, Stream};

use crate::{limits::Budget, printable::Printable};

/// Category of a dissection diagnostic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticKind
{
    /// A known structure violates its specification; its decoded content is missing or incomplete
    Malformed,
    /// A structure is valid in general but not supported for this context, and is kept as raw data
    Unsupported,
    /// A resource limit was reached; later content of the same kind is not dissected
    LimitExceeded
}

impl fmt::Display for DiagnosticKind
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let label = match self
        {
            | DiagnosticKind::Malformed => "malformed",
            | DiagnosticKind::Unsupported => "unsupported",
            | DiagnosticKind::LimitExceeded => "limit exceeded"
        };
        write!(f, "{}", label)
    }
}

/// Error for content that is well-formed but not supported, such as an unknown box version
///
/// [`DissectReport::push_error`] reports errors carrying this marker as [`DiagnosticKind::Unsupported`] and all other
/// errors as [`DiagnosticKind::Malformed`].
#[derive(Debug)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Unsupported
{
}

/// One problem found while dissecting, with the structure it concerns
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic
{
    /// Category of the problem
    pub kind:    DiagnosticKind,
    /// Slash-separated path of the box or frame, such as `moov/trak/tkhd` or `CHAP/TIT2`
    pub path:    String,
    /// Offset of the structure, as shown in the dissection output
    pub offset:  u64,
    /// Description including the underlying cause
    pub message: String
}

impl fmt::Display for Diagnostic
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "{} '{}' at offset 0x{:08X}: {}", self.kind, Printable(&self.path), self.offset, Printable(&self.message))
    }
}

/// Returns the diagnostic path of a structure labelled `label` inside the structure at `parent_path`, which is empty at
/// top level
pub fn child_path(parent_path: &str, label: &str) -> String
{
    if parent_path.is_empty() == true
    {
        label.to_string()
    }
    else
    {
        format!("{}/{}", parent_path, label)
    }
}

/// Diagnostics of one dissection, in the order they were found
#[derive(Debug, Default)]
pub struct DissectReport
{
    diagnostics: Vec<Diagnostic>
}

impl DissectReport
{
    /// Returns all diagnostics in the order they were found
    pub fn diagnostics(&self) -> &[Diagnostic]
    {
        &self.diagnostics
    }

    /// Returns true if any known structure was found malformed
    pub fn has_malformed(&self) -> bool
    {
        self.diagnostics.iter().any(|diagnostic| diagnostic.kind == DiagnosticKind::Malformed)
    }

    /// Records a diagnostic of `kind` for the structure at `path` and `offset`
    ///
    /// `message` is typically an error; its full cause chain is kept.
    pub fn push(&mut self, kind: DiagnosticKind, path: &str, offset: u64, message: impl fmt::Display)
    {
        self.diagnostics.push(Diagnostic { kind, path: path.to_string(), offset, message: format!("{:#}", message) });
    }

    /// Records a decoding error: `Unsupported` if it carries the `Unsupported` marker, otherwise `Malformed`
    pub fn push_error(&mut self, path: &str, offset: u64, error: anyhow::Error)
    {
        let kind = if error.is::<Unsupported>() == true
        {
            DiagnosticKind::Unsupported
        }
        else
        {
            DiagnosticKind::Malformed
        };
        self.push(kind, path, offset, error);
    }

    /// Writes every diagnostic as one line, malformed structures marked `✗` and other findings `!`
    ///
    /// # Errors
    ///
    /// Returns an error if writing fails
    pub fn write_to(&self, out: &mut dyn Write) -> std::io::Result<()>
    {
        for diagnostic in &self.diagnostics
        {
            match diagnostic.kind
            {
                | DiagnosticKind::Malformed => writeln!(out, "{} {}", "✗".if_supports_color(Stream::Stderr, |text| text.red()), diagnostic)?,
                | DiagnosticKind::Unsupported | DiagnosticKind::LimitExceeded =>
                    writeln!(out, "{} {}", "!".if_supports_color(Stream::Stderr, |text| text.yellow()), diagnostic)?,
            }
        }
        Ok(())
    }
}

/// Shared mutable state of one dissection: the resource budget and the diagnostics found so far
#[derive(Debug, Default)]
pub struct DissectSession
{
    /// Resource usage checked against the dissection limits
    pub budget: Budget,
    /// Diagnostics found so far
    pub report: DissectReport
}

impl DissectSession
{
    /// Records a limit diagnostic, keeping only the first occurrence of each distinct message
    ///
    /// Once a limit is exhausted every later structure hits it again; the first location is the useful one.
    pub fn limit_exceeded(&mut self, path: &str, offset: u64, message: impl fmt::Display)
    {
        let message = format!("{:#}", message);
        let already_reported = self.report.diagnostics.iter().any(|d| d.kind == DiagnosticKind::LimitExceeded && d.message == message);
        if already_reported == false
        {
            self.report.push(DiagnosticKind::LimitExceeded, path, offset, message);
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use anyhow::{Context, anyhow};

    use super::*;
    use crate::test_fixtures::write_with_failures;

    #[test]
    fn test_push_keeps_error_cause_chain()
    {
        let error = Err::<(), _>(anyhow!("need 4 bytes")).context("tkhd").unwrap_err();
        let mut report = DissectReport::default();
        report.push(DiagnosticKind::Malformed, "moov/trak/tkhd", 0x20, error);

        assert_eq!(report.diagnostics()[0].message, "tkhd: need 4 bytes");
        assert!(report.has_malformed());
    }

    #[test]
    fn test_push_error_classifies_unsupported_marker()
    {
        let mut report = DissectReport::default();
        report.push_error("tkhd", 0, anyhow::Error::new(Unsupported("version 2".to_string())).context("tkhd"));
        report.push_error("mvhd", 0, anyhow!("too short"));

        let kinds: Vec<DiagnosticKind> = report.diagnostics().iter().map(|d| d.kind).collect();
        assert_eq!(kinds, [DiagnosticKind::Unsupported, DiagnosticKind::Malformed]);
    }

    #[test]
    fn test_has_malformed_ignores_other_kinds()
    {
        let mut report = DissectReport::default();
        report.push(DiagnosticKind::Unsupported, "TYER", 0, "not an ID3v2.4 frame");
        report.push(DiagnosticKind::LimitExceeded, "CHAP", 0, "depth");
        assert!(report.has_malformed() == false);
    }

    #[test]
    fn test_limit_exceeded_reports_first_location_once()
    {
        let mut session = DissectSession::default();
        session.report.push(DiagnosticKind::Malformed, "z", 0, "node limit");
        session.limit_exceeded("a", 1, "node limit");
        session.limit_exceeded("b", 2, "node limit");
        session.limit_exceeded("c", 3, "byte limit");

        let paths: Vec<&str> = session.report.diagnostics().iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["z", "a", "c"]);
    }

    #[test]
    fn test_write_to_formats_location_and_message()
    {
        let mut report = DissectReport::default();
        report.push(DiagnosticKind::Malformed, "moov/mvhd", 0x1C, "too short");
        report.push(DiagnosticKind::Unsupported, "moov/meta", 0x30, "version 1");
        report.push(DiagnosticKind::LimitExceeded, "free", 0x40, "byte limit");

        assert_eq!(
            write_with_failures(|out| report.write_to(out)),
            "✗ malformed 'moov/mvhd' at offset 0x0000001C: too short\n! unsupported 'moov/meta' at offset 0x00000030: version 1\n! limit exceeded 'free' at offset \
             0x00000040: byte limit\n"
        );
    }
}
