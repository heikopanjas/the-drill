use std::io::{Read, Seek, SeekFrom};

use crate::{Result, cli::DissectOptions, diagnostic::DissectSession, dissection::DissectedFormat};

/// Seekable byte source that dissectors read from
///
/// Implemented for every `Read + Seek` type, so dissectors work on files and in-memory buffers alike.
pub trait ReadSeek: Read + Seek
{
}

impl<T: Read + Seek> ReadSeek for T
{
}

/// Returns the total length of `source` in bytes, leaving its position unchanged
///
/// # Errors
///
/// Returns an error if seeking fails
pub fn source_len(source: &mut dyn ReadSeek) -> Result<u64>
{
    let position = source.stream_position()?;
    let len = source.seek(SeekFrom::End(0))?;
    source.seek(SeekFrom::Start(position))?;
    Ok(len)
}

/// Reads up to `len` bytes from the current position of `source`, fewer if it ends earlier
///
/// # Errors
///
/// Returns an error if reading fails for a reason other than reaching the end of the source
pub fn read_up_to(source: &mut dyn ReadSeek, len: usize) -> Result<Vec<u8>>
{
    let mut bytes = Vec::with_capacity(len);
    (&mut *source).take(len as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Common trait for all media file dissectors
pub trait MediaDissector
{
    /// The type of media this dissector handles
    fn media_type(&self) -> &'static str;

    /// Dissect the media source into its format model without producing output
    ///
    /// Malformed, unsupported and limited content is recorded in `session`; only failures that prevent any further
    /// dissection are returned as errors. `options` lets a dissector skip reading data that will not be shown.
    ///
    /// # Errors
    ///
    /// Returns an error if reading the source fails
    fn dissect(&self, source: &mut dyn ReadSeek, options: &DissectOptions, session: &mut DissectSession) -> Result<DissectedFormat>;

    /// Get a descriptive name for this dissector
    fn name(&self) -> &'static str;
}

/// Dissector whose format is recognized from the content of a source
///
/// Every dissector except the unknown-format fallback, which is chosen when no other format is recognized.
pub trait DetectableDissector: MediaDissector
{
    /// Checks whether `source`, positioned at its start, holds this dissector's format
    ///
    /// A source too short for the format is not an error; it is simply not this format.
    ///
    /// # Errors
    ///
    /// Returns an error if reading the source fails
    fn can_handle(&self, source: &mut dyn ReadSeek) -> Result<bool>;
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use super::*;

    #[test]
    fn test_read_up_to_stops_at_end_of_source()
    {
        let mut source = Cursor::new(vec![1u8, 2, 3]);
        assert_eq!(read_up_to(&mut source, 2).unwrap(), [1, 2]);
        assert_eq!(read_up_to(&mut source, 10).unwrap(), [3]);
        assert!(read_up_to(&mut source, 10).unwrap().is_empty());
    }

    #[test]
    fn test_source_len_preserves_position()
    {
        let mut source = Cursor::new(vec![0u8; 10]);
        source.set_position(4);

        assert_eq!(source_len(&mut source).unwrap(), 10);
        assert_eq!(source.position(), 4);
    }
}
