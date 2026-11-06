use anyhow::anyhow;

use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectSession,
    dissection::DissectedFormat,
    id3v2::{tag::TAG_HEADER_SIZE, tools::detect_id3v2_version, walker::dissect_tag},
    media_dissector::{MediaDissector, ReadSeek, read_up_to}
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
        let tag = dissect_tag(source, options, session)?.ok_or_else(|| anyhow!("The source does not start with an ID3v2 tag"))?;
        Ok(DissectedFormat::Id3v2(tag))
    }

    fn can_handle(&self, source: &mut dyn ReadSeek) -> Result<bool>
    {
        Ok(detect_id3v2_version(&read_up_to(source, TAG_HEADER_SIZE)?).is_some_and(|(major, _minor)| major == 4))
    }

    fn name(&self) -> &'static str
    {
        "ID3v2.4 Dissector"
    }
}
