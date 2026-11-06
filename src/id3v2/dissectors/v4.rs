use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectSession,
    dissection::DissectedFormat,
    id3v2::{tools::detect_id3v2_version, walker::dissect_tag},
    media_dissector::{MediaDissector, ReadSeek}
};

/// ID3v2.4 dissector for MP3 files
pub struct Id3v24Dissector;

impl MediaDissector for Id3v24Dissector
{
    fn media_type(&self) -> &'static str
    {
        "ID3v2.4"
    }

    fn dissect(&self, source: &mut dyn ReadSeek, options: &DissectOptions, session: &mut DissectSession) -> Result<DissectedFormat>
    {
        Ok(DissectedFormat::Id3v2(dissect_tag(source, options, session)?))
    }

    fn can_handle(&self, header: &[u8]) -> bool
    {
        // Check for ID3v2.4 specifically; MPEG audio without a tag is handled by the ID3v2.3 dissector
        detect_id3v2_version(header).is_some_and(|(major, _minor)| major == 4)
    }

    fn name(&self) -> &'static str
    {
        "ID3v2.4 Dissector"
    }
}
