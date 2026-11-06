use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectSession,
    dissection::DissectedFormat,
    id3v2::{
        tools::{detect_id3v2_version, detect_mpeg_sync},
        walker::dissect_tag
    },
    media_dissector::{MediaDissector, ReadSeek}
};

/// ID3v2.3 dissector for MP3 files
pub struct Id3v23Dissector;

impl MediaDissector for Id3v23Dissector
{
    fn media_type(&self) -> &'static str
    {
        "ID3v2.3"
    }

    fn dissect(&self, source: &mut dyn ReadSeek, options: &DissectOptions, session: &mut DissectSession) -> Result<DissectedFormat>
    {
        Ok(DissectedFormat::Id3v2(dissect_tag(source, options, session)?))
    }

    fn can_handle(&self, header: &[u8]) -> bool
    {
        // Check for ID3v2.3 specifically; MPEG audio without a tag is also handled here
        detect_id3v2_version(header).map_or_else(|| detect_mpeg_sync(header), |(major, _minor)| major == 3)
    }

    fn name(&self) -> &'static str
    {
        "ID3v2.3 Dissector"
    }
}
