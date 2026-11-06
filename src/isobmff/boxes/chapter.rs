use std::fmt;

use crate::Result;

/// Chapter Track Reference Box (chap)
#[derive(Debug, Clone)]
pub struct ChapterBox
{
    pub track_ids: Vec<u32>
}

impl ChapterBox
{
    /// Parse chap (Chapter Track Reference) box
    ///
    /// Trailing bytes that do not form a whole track ID, and track ID 0, which the specification forbids, are recorded
    /// in `problems`.
    ///
    /// # Errors
    ///
    /// Never fails; every payload is decoded as far as it forms whole track IDs
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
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

        Ok(ChapterBox { track_ids })
    }
}

impl fmt::Display for ChapterBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Chapter Track IDs: {:?}", self.track_ids)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_parse_track_ids_and_problems()
    {
        let mut problems = Vec::new();
        assert_eq!(ChapterBox::parse(&[0, 0, 0, 2, 0, 0, 0, 3], &mut problems).unwrap().track_ids, [2, 3]);
        assert!(problems.is_empty());

        assert_eq!(ChapterBox::parse(&[0, 0, 0, 2, 0, 0], &mut problems).unwrap().track_ids, [2]);
        ChapterBox::parse(&[0, 0, 0, 0], &mut problems).unwrap();
        assert_eq!(problems, ["2 trailing bytes do not form a whole track ID", "track ID 0 is not allowed in a track reference"]);
    }
}
