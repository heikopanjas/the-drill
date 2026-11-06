//! Result of dissecting one source, and its text rendering

use std::io::Write;

use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectReport,
    id3v2::{render::render_tag, tag::Id3v2Tag},
    isobmff::{r#box::IsobmffBox, dissector::render_boxes}
};

/// Format-specific model produced by a dissector
#[derive(Debug)]
pub enum DissectedFormat
{
    /// ID3v2 tag
    Id3v2(Id3v2Tag),
    /// MPEG audio without an ID3v2 tag; the audio frames are not dissected
    MpegAudio,
    /// Top-level ISOBMFF boxes with their descendants
    Isobmff(Vec<IsobmffBox>),
    /// Unrecognized format
    Unknown
}

/// Complete result of dissecting one source
#[derive(Debug)]
pub struct Dissection
{
    /// Media type of the selected dissector, such as `ISOBMFF`
    pub media_type:     &'static str,
    /// Descriptive name of the selected dissector
    pub dissector_name: &'static str,
    /// Dissected structure
    pub format:         DissectedFormat,
    /// Diagnostics found while dissecting
    pub report:         DissectReport
}

impl Dissection
{
    /// Writes the detected format and the sections selected by `options` to `out`
    ///
    /// # Errors
    ///
    /// Returns an error if writing fails
    pub fn render(&self, options: &DissectOptions, out: &mut dyn Write) -> Result<()>
    {
        writeln!(out, "Detected format: {} ({})", self.media_type, self.dissector_name)?;
        match &self.format
        {
            | DissectedFormat::Id3v2(tag) => render_tag(tag, options, out),
            | DissectedFormat::MpegAudio =>
            {
                writeln!(out, "MPEG audio frame sync at offset 0 without an ID3v2 tag; audio frames are not dissected")?;
                Ok(())
            }
            | DissectedFormat::Isobmff(boxes) => render_boxes(boxes, options, out),
            | DissectedFormat::Unknown =>
            {
                writeln!(out, "Unknown format - no suitable dissector available")?;
                Ok(())
            }
        }
    }
}
