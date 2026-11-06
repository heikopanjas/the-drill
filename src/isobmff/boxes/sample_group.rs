use std::fmt;

use anyhow::anyhow;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, format_uuid},
        fourcc::FourCc,
        table::{check_no_trailing_bytes, check_records_fit, write_entries}
    }
};

/// Group description index from which `sbgp` in a track fragment refers to the fragment's own `sgpd`
pub const FRAGMENT_LOCAL_INDEX_BASE: u32 = 0x1_0000;

/// A run of consecutive samples that belong to one group
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleGroupRun
{
    pub sample_count:            u32,
    /// 1-based index into the matching `sgpd`; 0 means the samples belong to no group of this type
    pub group_description_index: u32
}

/// Sample to Group Box (sbgp)
#[derive(Debug, Clone)]
pub struct SampleToGroupBox
{
    pub version:        u8,
    pub grouping_type:  FourCc,
    pub grouping_param: Option<u32>,
    pub runs:           Vec<SampleGroupRun>
}

impl SampleToGroupBox
{
    /// Parse sbgp (Sample to Group) box; version 1 adds a grouping type parameter
    ///
    /// Bytes after the entries are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the entries do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "sbgp", &[0, 1])?.version;
        let grouping_type = FourCc(reader.array()?);
        let grouping_param = if version == 1
        {
            Some(reader.u32()?)
        }
        else
        {
            None
        };
        let count = reader.u32()?;
        check_records_fit(&reader, u64::from(count) * 8, count)?;
        let runs = (0..count).map(|_| Ok(SampleGroupRun { sample_count: reader.u32()?, group_description_index: reader.u32()? })).collect::<Result<Vec<_>>>()?;
        check_no_trailing_bytes(&reader, problems);
        Ok(SampleToGroupBox { version, grouping_type, grouping_param, runs })
    }

    /// Returns the number of samples the runs cover
    pub fn total_samples(&self) -> u64
    {
        self.runs.iter().map(|run| u64::from(run.sample_count)).sum()
    }
}

impl fmt::Display for SampleToGroupBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Grouping Type: '{}'", self.grouping_type)?;
        if let Some(parameter) = self.grouping_param
        {
            writeln!(f, "Grouping Type Parameter: {}", parameter)?;
        }
        writeln!(f, "Entry Count: {}, covering {} samples", self.runs.len(), self.total_samples())?;
        write_entries(f, &self.runs, |run| match run.group_description_index
        {
            | 0 => format!("{} samples in no group", run.sample_count),
            | index if index > FRAGMENT_LOCAL_INDEX_BASE => format!("{} samples in fragment group {}", run.sample_count, index - FRAGMENT_LOCAL_INDEX_BASE),
            | index => format!("{} samples in group {}", run.sample_count, index)
        })
    }
}

/// Decoded description of one sample group
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleGroupEntry
{
    /// `roll` or `prol`: samples to decode before (negative) or after a sample to reach correct output
    Roll
    {
        distance: i16
    },
    /// `rap `: random access points that are not sync samples
    RandomAccessPoint
    {
        leading_samples: Option<u8>
    },
    /// `sync`: the NAL unit type of sync samples
    Sync
    {
        nal_unit_type: u8
    },
    /// `tele`: whether the samples of a level are decodable independently
    TemporalLevel
    {
        independently_decodable: bool
    },
    /// `seig`: Common Encryption parameters that replace the track's `tenc` defaults for the group
    Encryption
    {
        pattern:            (u8, u8),
        is_protected:       u8,
        per_sample_iv_size: u8,
        key_id:             [u8; 16],
        constant_iv:        Vec<u8>
    },
    /// A description this decoder does not interpret
    Other
    {
        len: usize
    }
}

impl SampleGroupEntry
{
    /// Decodes one description of `grouping_type` from exactly `data`
    fn parse(grouping_type: &FourCc, data: &[u8]) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let entry = match grouping_type.as_bytes()
        {
            | b"roll" | b"prol" => SampleGroupEntry::Roll { distance: reader.i16()? },
            | b"rap " =>
            {
                let byte = reader.u8()?;
                SampleGroupEntry::RandomAccessPoint {
                    leading_samples: if byte & 0x80 != 0
                    {
                        Some(byte & 0x7F)
                    }
                    else
                    {
                        None
                    }
                }
            }
            | b"sync" => SampleGroupEntry::Sync { nal_unit_type: reader.u8()? & 0x3F },
            | b"tele" => SampleGroupEntry::TemporalLevel { independently_decodable: reader.u8()? & 0x80 != 0 },
            | b"seig" =>
            {
                reader.skip(1)?; // reserved
                let pattern = reader.u8()?;
                let is_protected = reader.u8()?;
                let per_sample_iv_size = reader.u8()?;
                let key_id = reader.array()?;
                let constant_iv = if is_protected == 1 && per_sample_iv_size == 0
                {
                    let len = usize::from(reader.u8()?);
                    reader.bytes(len)?.to_vec()
                }
                else
                {
                    Vec::new()
                };
                SampleGroupEntry::Encryption { pattern: (pattern >> 4, pattern & 0x0F), is_protected, per_sample_iv_size, key_id, constant_iv }
            }
            | _ => return Ok(SampleGroupEntry::Other { len: data.len() })
        };
        if reader.remaining() > 0
        {
            return Err(anyhow!("'{}' group description has {} bytes after its fields", grouping_type, reader.remaining()));
        }
        Ok(entry)
    }

    /// Returns the length of the descriptions of `grouping_type` whose layout fixes it
    fn fixed_len(grouping_type: &FourCc) -> Option<usize>
    {
        match grouping_type.as_bytes()
        {
            | b"roll" | b"prol" => Some(2),
            | b"rap " | b"sync" | b"tele" => Some(1),
            | _ => None
        }
    }
}

impl fmt::Display for SampleGroupEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | SampleGroupEntry::Roll { distance } => write!(f, "roll distance {}", distance),
            | SampleGroupEntry::RandomAccessPoint { leading_samples: Some(count) } => write!(f, "random access point, {} leading samples", count),
            | SampleGroupEntry::RandomAccessPoint { leading_samples: None } => write!(f, "random access point, leading samples unknown"),
            | SampleGroupEntry::Sync { nal_unit_type } => write!(f, "sync samples of NAL unit type {}", nal_unit_type),
            | SampleGroupEntry::TemporalLevel { independently_decodable } => write!(f, "temporal level, independently decodable: {}", independently_decodable),
            | SampleGroupEntry::Encryption { pattern, is_protected, per_sample_iv_size, key_id, constant_iv } =>
            {
                write!(f, "encryption: protected {}, IV size {}, key ID {}", *is_protected == 1, per_sample_iv_size, format_uuid(key_id))?;
                if *pattern != (0, 0)
                {
                    write!(f, ", pattern {}:{}", pattern.0, pattern.1)?;
                }
                if constant_iv.is_empty() == false
                {
                    write!(f, ", constant IV of {} bytes", constant_iv.len())?;
                }
                Ok(())
            }
            | SampleGroupEntry::Other { len } => write!(f, "{} bytes (not decoded)", len)
        }
    }
}

/// Sample Group Description Box (sgpd)
#[derive(Debug, Clone)]
pub struct SampleGroupDescriptionBox
{
    pub version:                   u8,
    pub grouping_type:             FourCc,
    /// Length shared by all descriptions (version 1); 0 when each has its own
    pub default_length:            Option<u32>,
    /// Description used for samples no `sbgp` assigns (version 2 and later)
    pub default_description_index: Option<u32>,
    pub entry_count:               u32,
    /// Decoded descriptions; empty when version 0 descriptions of an unknown type cannot be delimited
    pub entries:                   Vec<SampleGroupEntry>
}

impl SampleGroupDescriptionBox
{
    /// Parse sgpd (Sample Group Description) box
    ///
    /// Version 1 stores the description length; version 0 does not, so only descriptions of types with a fixed layout
    /// can be separated. Bytes after the descriptions are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a description is truncated or does not match its declared length, or the version is not
    /// supported
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "sgpd", &[0, 1, 2, 3])?.version;
        let grouping_type = FourCc(reader.array()?);
        let default_length = if version == 1
        {
            Some(reader.u32()?)
        }
        else
        {
            None
        };
        let default_description_index = if version >= 2
        {
            Some(reader.u32()?)
        }
        else
        {
            None
        };
        let entry_count = reader.u32()?;

        // Version 1 stores either a shared length or one length per description; other versions rely on the type
        let fixed = if version == 1
        {
            default_length.filter(|&len| len != 0).map(|len| len as usize)
        }
        else
        {
            SampleGroupEntry::fixed_len(&grouping_type)
        };
        let entries = match (version, fixed)
        {
            // Without a known length, version 0 and 2 descriptions other than seig cannot be delimited
            | (0 | 2 | 3, None) if grouping_type != b"seig" =>
            {
                reader.skip(reader.remaining())?;
                Vec::new()
            }
            | _ =>
            {
                // Every description is at least one byte, or four for the explicit lengths of version 1
                check_records_fit(
                    &reader,
                    u64::from(entry_count) *
                        if fixed.is_none() == true && version == 1
                        {
                            4
                        }
                        else
                        {
                            1
                        },
                    entry_count
                )?;
                (0..entry_count)
                    .map(|_| {
                        let len = match fixed
                        {
                            | Some(len) => len,
                            | None if version == 1 => reader.u32()? as usize,
                            | None => Self::seig_len(&reader)?
                        };
                        SampleGroupEntry::parse(&grouping_type, reader.bytes(len)?)
                    })
                    .collect::<Result<Vec<_>>>()?
            }
        };
        check_no_trailing_bytes(&reader, problems);
        Ok(SampleGroupDescriptionBox { version, grouping_type, default_length, default_description_index, entry_count, entries })
    }

    /// Returns the length of the `seig` description at the reader position, which depends on its constant IV
    fn seig_len(reader: &ByteReader) -> Result<usize>
    {
        let mut peek = reader.clone();
        peek.skip(2)?;
        let is_protected = peek.u8()?;
        let iv_size = peek.u8()?;
        peek.skip(16)?;
        if is_protected == 1 && iv_size == 0
        {
            Ok(21 + usize::from(peek.u8()?))
        }
        else
        {
            Ok(20)
        }
    }
}

impl fmt::Display for SampleGroupDescriptionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Grouping Type: '{}'", self.grouping_type)?;
        if let Some(index) = self.default_description_index.filter(|&index| index != 0)
        {
            writeln!(f, "Default Group: {}", index)?;
        }
        writeln!(f, "Entry Count: {}", self.entry_count)?;
        if self.entries.is_empty() == true && self.entry_count > 0
        {
            return writeln!(f, "Descriptions: not decoded; version {} does not store their length", self.version);
        }
        write_entries(f, &self.entries, SampleGroupEntry::to_string)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_sbgp_versions()
    {
        let mut problems = Vec::new();
        let v0 =
            SampleToGroupBox::parse(&[&[0, 0, 0, 0][..], b"roll", &[0, 0, 0, 2, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0, 3, 0, 1, 0, 1]].concat(), &mut problems).unwrap();
        assert_eq!((v0.total_samples(), v0.runs[1].group_description_index), (8, 0x1_0001));
        assert!(v0.to_string().contains("3 samples in fragment group 1"));
        let v1 = SampleToGroupBox::parse(&[&[1, 0, 0, 0][..], b"seig", &[0, 0, 0, 9, 0, 0, 0, 0]].concat(), &mut problems).unwrap();
        assert_eq!(v1.grouping_param, Some(9));
        assert!(problems.is_empty());
        assert!(SampleToGroupBox::parse(&[&[0, 0, 0, 0][..], b"roll", &[0, 0, 0, 2, 0, 0, 0, 5]].concat(), &mut Vec::new()).is_err());
    }

    #[test]
    fn test_sgpd_descriptions()
    {
        let mut problems = Vec::new();
        let roll = SampleGroupDescriptionBox::parse(&[&[1, 0, 0, 0][..], b"roll", &[0, 0, 0, 2, 0, 0, 0, 1, 0xFF, 0xFF]].concat(), &mut problems).unwrap();
        assert_eq!(roll.entries, [SampleGroupEntry::Roll { distance: -1 }]);

        let rap = SampleGroupDescriptionBox::parse(&[&[0, 0, 0, 0][..], b"rap ", &[0, 0, 0, 2, 0x82, 0x00]].concat(), &mut problems).unwrap();
        assert_eq!(rap.entries, [SampleGroupEntry::RandomAccessPoint { leading_samples: Some(2) }, SampleGroupEntry::RandomAccessPoint { leading_samples: None }]);

        let roll_lengths =
            SampleGroupDescriptionBox::parse(&[&[1, 0, 0, 0][..], b"roll", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 3]].concat(), &mut problems).unwrap();
        assert_eq!(roll_lengths.entries, [SampleGroupEntry::Roll { distance: 3 }]);

        let variable =
            SampleGroupDescriptionBox::parse(&[&[1, 0, 0, 0][..], b"abcd", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 1, 2, 3]].concat(), &mut problems).unwrap();
        assert_eq!(variable.entries, [SampleGroupEntry::Other { len: 3 }]);

        let opaque = SampleGroupDescriptionBox::parse(&[&[2, 0, 0, 0][..], b"abcd", &[0, 0, 0, 1, 0, 0, 0, 1, 7, 7]].concat(), &mut problems).unwrap();
        assert!(opaque.entries.is_empty() && opaque.to_string().contains("not decoded"));

        let key_id = [0x11; 16];
        let seig = SampleGroupDescriptionBox::parse(
            &[&[2, 0, 0, 0][..], b"seig", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0x19, 1, 0], &key_id, &[16], &[0xAB; 16]].concat(),
            &mut problems
        )
        .unwrap();
        assert!(matches!(&seig.entries[0], SampleGroupEntry::Encryption { pattern: (1, 9), per_sample_iv_size: 0, constant_iv, .. } if constant_iv.len() == 16));
        assert!(problems.is_empty(), "{:?}", problems);

        assert!(SampleGroupDescriptionBox::parse(&[&[1, 0, 0, 0][..], b"roll", &[0, 0, 0, 3, 0, 0, 0, 1, 0xFF, 0xFF, 0]].concat(), &mut Vec::new()).is_err());
        assert!(SampleGroupDescriptionBox::parse(&[&[0, 0, 0, 0][..], b"roll", &[0xFF, 0xFF, 0xFF, 0xFF]].concat(), &mut Vec::new()).is_err());
    }
}
