use std::io::SeekFrom;

use anyhow::Context;

use crate::{
    Result,
    id3v2::{Id3v23Dissector, Id3v24Dissector},
    isobmff::IsobmffDissector,
    media_dissector::{MediaDissector, ReadSeek},
    unknown_dissector::UnknownDissector
};

/// Format dissectors in order of detection preference
const DISSECTORS: [&dyn MediaDissector; 3] = [&Id3v23Dissector, &Id3v24Dissector, &IsobmffDissector];

/// Builder for creating the appropriate dissector based on file content
pub struct DissectorBuilder;

impl DissectorBuilder
{
    /// Create a new dissector builder
    pub fn new() -> Self
    {
        Self
    }

    /// Analyze the source header and return the appropriate dissector
    ///
    /// Falls back to the unknown-format dissector when no format matches. The source is rewound to its start.
    ///
    /// # Errors
    ///
    /// Returns an error if seeking fails or the source is too short to hold a detection header
    pub fn build_for_file(&self, source: &mut dyn ReadSeek) -> Result<&'static dyn MediaDissector>
    {
        let mut header = [0u8; 12];
        source.seek(SeekFrom::Start(0))?;
        source.read_exact(&mut header).context("Failed to read the file header for format detection")?;
        source.seek(SeekFrom::Start(0))?;

        Ok(DISSECTORS.into_iter().find(|dissector| dissector.can_handle(&header)).unwrap_or(&UnknownDissector))
    }
}

impl Default for DissectorBuilder
{
    fn default() -> Self
    {
        Self::new()
    }
}
