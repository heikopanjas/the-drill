use std::fmt;

use crate::{Result, bit_reader::BitReader};

/// AC-3 bit rates in kbit/s by bit rate code
const AC3_BIT_RATES: [u32; 19] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640];

/// Returns the sample rate of an AC-3 or E-AC-3 sample rate code
fn sample_rate(fscod: u8) -> Option<u32>
{
    match fscod
    {
        | 0 => Some(48000),
        | 1 => Some(44100),
        | 2 => Some(32000),
        | _ => None
    }
}

/// Returns the speaker layout of an audio coding mode
fn audio_coding_mode_name(acmod: u8) -> &'static str
{
    match acmod
    {
        | 0 => "1+1 (dual mono)",
        | 1 => "1/0 (C)",
        | 2 => "2/0 (L, R)",
        | 3 => "3/0 (L, C, R)",
        | 4 => "2/1 (L, R, S)",
        | 5 => "3/1 (L, C, R, S)",
        | 6 => "2/2 (L, R, Ls, Rs)",
        | _ => "3/2 (L, C, R, Ls, Rs)"
    }
}

/// Returns the name of a bit stream mode
fn bit_stream_mode_name(bsmod: u8) -> &'static str
{
    match bsmod
    {
        | 0 => "complete main",
        | 1 => "music and effects",
        | 2 => "visually impaired",
        | 3 => "hearing impaired",
        | 4 => "dialogue",
        | 5 => "commentary",
        | 6 => "emergency",
        | _ => "voice over or karaoke"
    }
}

/// Formats the sample rate of a sample rate code
fn describe_sample_rate(fscod: u8) -> String
{
    sample_rate(fscod).map_or_else(|| format!("reserved ({})", fscod), |hz| format!("{} Hz", hz))
}

/// AC-3 Specific Box (dac3)
#[derive(Debug, Clone)]
pub struct Ac3SpecificBox
{
    pub fscod:         u8,
    pub bsid:          u8,
    pub bsmod:         u8,
    pub acmod:         u8,
    pub lfe:           bool,
    pub bit_rate_code: u8
}

impl Ac3SpecificBox
{
    /// Parse dac3 (AC-3 Specific) box: 24 bits of stream parameters
    ///
    /// A reserved sample rate code, a bit rate code beyond the table and bytes after the fields are recorded in
    /// `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the 3-byte payload is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = BitReader::new(data);
        let dac3 = Ac3SpecificBox {
            fscod:         reader.u8(2)?,
            bsid:          reader.u8(5)?,
            bsmod:         reader.u8(3)?,
            acmod:         reader.u8(3)?,
            lfe:           reader.flag()?,
            bit_rate_code: reader.u8(5)?
        };
        if sample_rate(dac3.fscod).is_none() == true
        {
            problems.push(format!("sample rate code {} is reserved", dac3.fscod));
        }
        if usize::from(dac3.bit_rate_code) >= AC3_BIT_RATES.len()
        {
            problems.push(format!("bit rate code {} is reserved", dac3.bit_rate_code));
        }
        if data.len() > 3
        {
            problems.push(format!("{} bytes follow the AC-3 parameters", data.len() - 3));
        }
        Ok(dac3)
    }
}

impl fmt::Display for Ac3SpecificBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Sample Rate: {}", describe_sample_rate(self.fscod))?;
        writeln!(f, "Bit Stream: ID {}, mode {} ({})", self.bsid, self.bsmod, bit_stream_mode_name(self.bsmod))?;
        writeln!(
            f,
            "Channels: {}{}",
            audio_coding_mode_name(self.acmod),
            if self.lfe == true
            {
                " + LFE"
            }
            else
            {
                ""
            }
        )?;
        match AC3_BIT_RATES.get(usize::from(self.bit_rate_code))
        {
            | Some(rate) => writeln!(f, "Bit Rate: {} kbit/s", rate),
            | None => writeln!(f, "Bit Rate: reserved ({})", self.bit_rate_code)
        }
    }
}

/// One independent substream of an E-AC-3 stream
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eac3Substream
{
    pub fscod:                u8,
    pub bsid:                 u8,
    pub asvc:                 bool,
    pub bsmod:                u8,
    pub acmod:                u8,
    pub lfe:                  bool,
    pub dependent_substreams: u8,
    /// Channel locations the dependent substreams add, if there are any
    pub channel_locations:    Option<u16>
}

/// Enhanced AC-3 Specific Box (dec3)
#[derive(Debug, Clone)]
pub struct Eac3SpecificBox
{
    /// Data rate in kbit/s
    pub data_rate:      u16,
    pub substreams:     Vec<Eac3Substream>,
    /// Complexity index of the Dolby Atmos (joint object coding) extension, if signalled
    pub joc_complexity: Option<u8>
}

impl Eac3SpecificBox
{
    /// Parse dec3 (Enhanced AC-3 Specific) box: the data rate, then up to eight independent substreams
    ///
    /// Reserved sample rate codes are recorded in `problems`. The optional extension after the substreams signals Dolby
    /// Atmos joint object coding.
    ///
    /// # Errors
    ///
    /// Returns an error if the declared substreams are truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = BitReader::new(data);
        let data_rate = reader.bits(13)? as u16;
        let count = reader.u8(3)? + 1;
        let substreams = (0..count)
            .map(|_| {
                let fscod = reader.u8(2)?;
                let bsid = reader.u8(5)?;
                reader.bits(1)?; // reserved
                let asvc = reader.flag()?;
                let bsmod = reader.u8(3)?;
                let acmod = reader.u8(3)?;
                let lfe = reader.flag()?;
                reader.bits(3)?; // reserved
                let dependent_substreams = reader.u8(4)?;
                let channel_locations = if dependent_substreams > 0
                {
                    Some(reader.bits(9)? as u16)
                }
                else
                {
                    reader.bits(1)?; // reserved
                    None
                };
                if sample_rate(fscod).is_none() == true
                {
                    problems.push(format!("sample rate code {} is reserved", fscod));
                }
                Ok(Eac3Substream { fscod, bsid, asvc, bsmod, acmod, lfe, dependent_substreams, channel_locations })
            })
            .collect::<Result<Vec<_>>>()?;

        let joc_complexity = if reader.remaining_bits() >= 16
        {
            reader.bits(7)?; // reserved
            let flag = reader.flag()?;
            let complexity = reader.u8(8)?;
            if flag == true
            {
                Some(complexity)
            }
            else
            {
                None
            }
        }
        else
        {
            None
        };
        Ok(Eac3SpecificBox { data_rate, substreams, joc_complexity })
    }
}

impl fmt::Display for Eac3SpecificBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Data Rate: {} kbit/s", self.data_rate)?;
        for (index, substream) in self.substreams.iter().enumerate()
        {
            write!(
                f,
                "Substream {}: {}, ID {}, mode {} ({}), {}{}",
                index,
                describe_sample_rate(substream.fscod),
                substream.bsid,
                substream.bsmod,
                bit_stream_mode_name(substream.bsmod),
                audio_coding_mode_name(substream.acmod),
                if substream.lfe == true
                {
                    " + LFE"
                }
                else
                {
                    ""
                }
            )?;
            if let Some(locations) = substream.channel_locations
            {
                write!(f, ", {} dependent substreams (channel locations 0x{:03X})", substream.dependent_substreams, locations)?;
            }
            writeln!(f)?;
        }
        if let Some(complexity) = self.joc_complexity
        {
            writeln!(f, "Dolby Atmos: joint object coding, complexity index {}", complexity)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_dac3_fields()
    {
        // 48 kHz, bsid 8, main, 3/2 + LFE, 384 kbit/s
        let mut problems = Vec::new();
        let dac3 = Ac3SpecificBox::parse(&[0x10, 0x3D, 0xC0], &mut problems).unwrap();
        assert_eq!((dac3.fscod, dac3.bsid, dac3.acmod, dac3.lfe, dac3.bit_rate_code), (0, 8, 7, true, 14));
        assert!(dac3.to_string().contains("Channels: 3/2 (L, C, R, Ls, Rs) + LFE\nBit Rate: 384 kbit/s"), "{}", dac3);
        assert!(problems.is_empty());

        Ac3SpecificBox::parse(&[0xD0, 0x3E, 0x60, 0], &mut problems).unwrap();
        assert_eq!(problems.len(), 3, "{:?}", problems);
        assert!(Ac3SpecificBox::parse(&[0x10, 0x3D], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_dec3_substreams_and_atmos()
    {
        // 768 kbit/s, one substream: 48 kHz, bsid 16, 3/2 + LFE, no dependent substreams
        let base = [0x18, 0x00, 0x20, 0x0F, 0x00];
        let dec3 = Eac3SpecificBox::parse(&base, &mut Vec::new()).unwrap();
        assert_eq!(dec3.data_rate, 768);
        assert_eq!(dec3.substreams, [Eac3Substream {
            fscod:                0,
            bsid:                 16,
            asvc:                 false,
            bsmod:                0,
            acmod:                7,
            lfe:                  true,
            dependent_substreams: 0,
            channel_locations:    None
        }]);
        assert!(dec3.joc_complexity.is_none());

        let atmos = Eac3SpecificBox::parse(&[&base[..], &[0x01, 0x10]].concat(), &mut Vec::new()).unwrap();
        assert_eq!(atmos.joc_complexity, Some(16));
        assert!(Eac3SpecificBox::parse(&[0x18, 0x01, 0x20, 0x0F, 0x00], &mut Vec::new()).is_err());
    }
}
