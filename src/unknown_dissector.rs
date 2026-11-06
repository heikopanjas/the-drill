use crate::{
    Result,
    cli::DissectOptions,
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

    fn dissect_with_options(&self, _source: &mut dyn ReadSeek, _options: &DissectOptions) -> Result<()>
    {
        println!("Unknown format - no suitable dissector available");
        Ok(())
    }

    fn can_handle(&self, _header: &[u8]) -> bool
    {
        true // Always can handle as fallback
    }

    fn name(&self) -> &'static str
    {
        "Unknown Format Dissector"
    }
}
