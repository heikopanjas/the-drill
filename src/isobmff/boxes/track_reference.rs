use std::fmt;

use crate::{Result, isobmff::fourcc::FourCc};

/// Returns what a track reference type means
fn reference_meaning(reference_type: &FourCc) -> &'static str
{
    match reference_type.as_bytes()
    {
        | b"chap" => "chapter track",
        | b"hint" => "original media of a hint track",
        | b"cdsc" => "track this metadata describes",
        | b"font" => "font track",
        | b"hind" => "track this one depends on",
        | b"vdep" => "auxiliary depth video",
        | b"vplx" => "auxiliary parallax video",
        | b"subt" => "subtitle or caption track",
        | b"thmb" => "track this thumbnail track belongs to",
        | b"auxl" => "track this auxiliary track belongs to",
        | b"tmcd" => "timecode track",
        | b"sync" => "track this one is synchronized with",
        | b"forc" => "forced subtitle track",
        | b"folw" => "subtitle track to follow",
        | b"scpt" => "transcript track",
        | b"ssrc" => "non-primary source track",
        | _ => "other reference"
    }
}

/// Track Reference Type Box: a child of `tref` whose type names the reference, listing the referenced track IDs
#[derive(Debug, Clone)]
pub struct TrackReferenceTypeBox
{
    pub reference_type: FourCc,
    pub track_ids:      Vec<u32>
}

impl TrackReferenceTypeBox
{
    /// Parse a track reference type box (such as `chap`, `hint`, `cdsc` or `tmcd`) inside `tref`
    ///
    /// Trailing bytes that do not form a whole track ID, and track ID 0, which the specification forbids, are recorded
    /// in `problems`.
    ///
    /// # Errors
    ///
    /// Never fails; every payload is decoded as far as it forms whole track IDs
    pub fn parse(reference_type: FourCc, data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (words, remainder) = data.as_chunks::<4>();
        let track_ids: Vec<u32> = words.iter().map(|&word| u32::from_be_bytes(word)).collect();

        if remainder.is_empty() == false
        {
            problems.push(format!("{} trailing bytes do not form a whole track ID", remainder.len()));
        }
        if track_ids.contains(&0) == true
        {
            problems.push("track ID 0 is not allowed in a track reference".to_string());
        }

        Ok(TrackReferenceTypeBox { reference_type, track_ids })
    }
}

impl fmt::Display for TrackReferenceTypeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let ids: Vec<String> = self.track_ids.iter().map(u32::to_string).collect();
        writeln!(f, "Reference: '{}' ({})", self.reference_type, reference_meaning(&self.reference_type))?;
        writeln!(f, "Track IDs: {}", ids.join(", "))
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_parse_track_ids_and_problems()
    {
        let mut problems = Vec::new();
        let chap = TrackReferenceTypeBox::parse(FourCc(*b"chap"), &[0, 0, 0, 2, 0, 0, 0, 3], &mut problems).unwrap();
        assert_eq!(chap.track_ids, [2, 3]);
        assert_eq!(chap.to_string(), "Reference: 'chap' (chapter track)\nTrack IDs: 2, 3\n");
        assert!(problems.is_empty());

        TrackReferenceTypeBox::parse(FourCc(*b"tmcd"), &[0, 0, 0, 0, 1], &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes do not form a whole track ID", "track ID 0 is not allowed in a track reference"]);
    }

    #[test]
    fn test_reference_meanings_cover_known_types_and_fallback()
    {
        let codes =
            [b"chap", b"hint", b"cdsc", b"font", b"hind", b"vdep", b"vplx", b"subt", b"thmb", b"auxl", b"tmcd", b"sync", b"forc", b"folw", b"scpt", b"ssrc", b"xyz "];
        let meanings: Vec<&str> = codes.iter().map(|&&code| reference_meaning(&FourCc(code))).collect();
        assert_eq!(meanings, [
            "chapter track", "original media of a hint track", "track this metadata describes", "font track", "track this one depends on", "auxiliary depth video",
            "auxiliary parallax video", "subtitle or caption track", "track this thumbnail track belongs to", "track this auxiliary track belongs to",
            "timecode track", "track this one is synchronized with", "forced subtitle track", "subtitle track to follow", "transcript track",
            "non-primary source track", "other reference"
        ]);
    }

    #[test]
    fn test_display_lists_reference_and_track_ids()
    {
        let hint = TrackReferenceTypeBox::parse(FourCc(*b"hint"), &[0, 0, 0, 1], &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&hint), "Reference: 'hint' (original media of a hint track)\nTrack IDs: 1\n");
    }
}
