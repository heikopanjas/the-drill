use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::DissectSession,
    dissection::DissectedFormat,
    id3v2::tools::detect_mpeg_sync,
    media_dissector::{DetectableDissector, MediaDissector, ReadSeek, read_up_to}
};

/// Recognizes MPEG audio that starts with a frame sync and carries no ID3v2 tag
///
/// The audio frames themselves are not dissected; recognizing the format keeps such files from being labelled as an
/// ID3v2 tag or as unknown.
pub struct MpegAudioDissector;

impl MediaDissector for MpegAudioDissector
{
    fn media_type(&self) -> &'static str
    {
        "MPEG audio"
    }

    fn dissect(&self, _source: &mut dyn ReadSeek, _options: &DissectOptions, _session: &mut DissectSession) -> Result<DissectedFormat>
    {
        Ok(DissectedFormat::MpegAudio)
    }

    fn name(&self) -> &'static str
    {
        "MPEG Audio Detector"
    }
}

impl DetectableDissector for MpegAudioDissector
{
    fn can_handle(&self, source: &mut dyn ReadSeek) -> Result<bool>
    {
        Ok(detect_mpeg_sync(&read_up_to(source, 2)?))
    }
}
