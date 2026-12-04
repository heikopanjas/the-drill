use std::fmt;

use crate::{
    Result,
    isobmff::table::{check_no_trailing_bytes, read_table, write_entries}
};

/// One edit: a segment of the presentation timeline mapped to media time
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditEntry
{
    /// Duration in movie timescale units
    pub segment_duration: u64,
    /// Start in media timescale units; -1 marks an empty edit
    pub media_time:       i64,
    /// Playback rate, normally 1
    pub media_rate:       f64
}

/// Edit List Box (elst)
#[derive(Debug, Clone)]
pub struct EditListBox
{
    pub version: u8,
    pub entries: Vec<EditEntry>
}

impl EditListBox
{
    /// Parse elst (Edit List) box
    ///
    /// Version 0 uses 32-bit and version 1 64-bit durations and signed media times. Bytes after the entries are recorded
    /// in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let (header, records, reader) = read_table(data, "elst", &[0, 1], |version| {
            if version == 1
            {
                20
            }
            else
            {
                12
            }
        })?;
        let version = header.version;
        let entries = records
            .map(|mut record| {
                let segment_duration = record.versioned_u64(version);
                let media_time = if version == 1
                {
                    record.u64() as i64
                }
                else
                {
                    i64::from(record.u32() as i32)
                };
                // 16.16 fixed point: a signed integer part and an unsigned fraction
                let media_rate = f64::from(record.u32() as i32) / 65536.0;
                EditEntry { segment_duration, media_time, media_rate }
            })
            .collect();
        check_no_trailing_bytes(&reader, problems);

        Ok(EditListBox { version, entries })
    }
}

impl fmt::Display for EditListBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Entry Count: {} edit list entries", self.entries.len())?;
        write_entries(f, &self.entries, |entry| {
            let media_time = if entry.media_time == -1
            {
                "empty edit".to_string()
            }
            else
            {
                format!("media time {}", entry.media_time)
            };
            format!("duration {} units, {}, rate {:.2}", entry.segment_duration, media_time, entry.media_rate)
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    #[test]
    fn test_elst_versions_and_signed_media_time()
    {
        let mut problems = Vec::new();
        let v0 = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &1000u32.to_be_bytes(), &(-1i32).to_be_bytes(), &[0, 1, 0, 0]].concat();
        let elst = EditListBox::parse(&v0, &mut problems).unwrap();
        assert_eq!(elst.entries, [EditEntry { segment_duration: 1000, media_time: -1, media_rate: 1.0 }]);
        assert!(elst.to_string().contains("empty edit"));

        let v1 = [&[1, 0, 0, 0, 0, 0, 0, 1][..], &(1u64 << 33).to_be_bytes(), &512i64.to_be_bytes(), &[0, 1, 0x40, 0]].concat();
        let elst = EditListBox::parse(&v1, &mut problems).unwrap();
        assert_eq!(elst.entries, [EditEntry { segment_duration: 1 << 33, media_time: 512, media_rate: 1.25 }]);
        assert!(problems.is_empty());

        for len in 0..v1.len()
        {
            assert!(EditListBox::parse(&v1[..len], &mut Vec::new()).is_err(), "length {}", len);
        }
        assert!(EditListBox::parse(&[2, 0, 0, 0, 0, 0, 0, 0], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_display_marks_empty_edits()
    {
        let payload =
            [&[0, 0, 0, 0, 0, 0, 0, 2][..], &1000u32.to_be_bytes(), &(-1i32).to_be_bytes(), &[0, 1, 0, 0], &500u32.to_be_bytes(), &[0, 0, 0, 9, 0, 2, 0x80, 0]]
                .concat();
        let elst = EditListBox::parse(&payload, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&elst),
            "Version: 0\nEntry Count: 2 edit list entries\n  [1] duration 1000 units, empty edit, rate 1.00\n  [2] duration 500 units, media time 9, rate 2.50\n"
        );
    }
}
