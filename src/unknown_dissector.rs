use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectSession,
    dissection::DissectedFormat,
    media_dissector::{MediaDissector, ReadSeek}
};

/// Fallback dissector for unknown file formats
pub struct UnknownDissector;

impl MediaDissector for UnknownDissector
{
    fn media_type(&self) -> &'static str
    {
        "Unknown"
    }

    fn dissect(&self, _source: &mut dyn ReadSeek, _options: &DissectOptions, _session: &mut DissectSession) -> Result<DissectedFormat>
    {
        Ok(DissectedFormat::Unknown)
    }

    fn can_handle(&self, _source: &mut dyn ReadSeek) -> Result<bool>
    {
        Ok(true) // Always can handle as fallback
    }

    fn name(&self) -> &'static str
    {
        "Unknown Format Dissector"
    }
}
