use std::fmt;

use crate::{Result, bit_reader::BitReader, byte_reader::ByteReader, isobmff::fields::FullBoxHeader};

/// Length of the STREAMINFO metadata block
const STREAMINFO_LEN: usize = 34;

/// Decoded FLAC STREAMINFO block
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlacStreamInfo
{
    pub min_block_size:  u16,
    pub max_block_size:  u16,
    pub min_frame_size:  u32,
    pub max_frame_size:  u32,
    pub sample_rate:     u32,
    pub channels:        u8,
    pub bits_per_sample: u8,
    /// Total samples per channel; 0 if unknown
    pub total_samples:   u64
}

impl FlacStreamInfo
{
    /// Decodes the 34-byte STREAMINFO block
    fn parse(data: &[u8]) -> Result<Self>
    {
        let mut reader = BitReader::new(data);
        Ok(FlacStreamInfo {
            min_block_size:  reader.bits(16)? as u16,
            max_block_size:  reader.bits(16)? as u16,
            min_frame_size:  reader.u32(24)?,
            max_frame_size:  reader.u32(24)?,
            sample_rate:     reader.u32(20)?,
            channels:        reader.u8(3)? + 1,
            bits_per_sample: reader.u8(5)? + 1,
            total_samples:   reader.bits(36)?
        })
    }
}

/// One FLAC metadata block
#[derive(Debug, Clone)]
pub struct FlacMetadataBlock
{
    pub block_type:  u8,
    pub len:         usize,
    pub stream_info: Option<FlacStreamInfo>
}

/// Returns the name of a FLAC metadata block type
fn block_type_name(block_type: u8) -> &'static str
{
    match block_type
    {
        | 0 => "STREAMINFO",
        | 1 => "PADDING",
        | 2 => "APPLICATION",
        | 3 => "SEEKTABLE",
        | 4 => "VORBIS_COMMENT",
        | 5 => "CUESHEET",
        | 6 => "PICTURE",
        | 127 => "invalid",
        | _ => "reserved"
    }
}

/// FLAC Specific Box (dfLa): the FLAC metadata blocks, starting with STREAMINFO
#[derive(Debug, Clone)]
pub struct FlacSpecificBox
{
    pub version: u8,
    pub blocks:  Vec<FlacMetadataBlock>
}

impl FlacSpecificBox
{
    /// Parse dfLa (FLAC Specific) box
    ///
    /// A first block other than a 34-byte STREAMINFO, a missing last-block flag and bytes after the last block are
    /// recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a block header or block is truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "dfLa", &[0])?.version;
        let mut blocks = Vec::new();
        let mut last = false;
        while last == false && reader.remaining() > 0
        {
            let header = reader.u8()?;
            last = header & 0x80 != 0;
            let block_type = header & 0x7F;
            let len = reader.u24()? as usize;
            let body = reader.bytes(len)?;
            let stream_info = if block_type == 0 && len == STREAMINFO_LEN
            {
                Some(FlacStreamInfo::parse(body)?)
            }
            else
            {
                None
            };
            blocks.push(FlacMetadataBlock { block_type, len, stream_info });
        }

        if blocks.first().is_none_or(|block| block.stream_info.is_none())
        {
            problems.push(format!("the first metadata block must be a {}-byte STREAMINFO block", STREAMINFO_LEN));
        }
        if last == false
        {
            problems.push("no metadata block is marked as the last one".to_string());
        }
        else if reader.remaining() > 0
        {
            problems.push(format!("{} bytes follow the last metadata block", reader.remaining()));
        }
        Ok(FlacSpecificBox { version, blocks })
    }
}

impl fmt::Display for FlacSpecificBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        for block in &self.blocks
        {
            writeln!(f, "Metadata Block: {} ({}), {} bytes", block_type_name(block.block_type), block.block_type, block.len)?;
            if let Some(info) = &block.stream_info
            {
                writeln!(f, "  Block Size: {} to {} samples", info.min_block_size, info.max_block_size)?;
                writeln!(f, "  Frame Size: {} to {} bytes", info.min_frame_size, info.max_frame_size)?;
                writeln!(f, "  Sample Rate: {} Hz, Channels: {}, Bits per Sample: {}", info.sample_rate, info.channels, info.bits_per_sample)?;
                writeln!(f, "  Total Samples: {}", info.total_samples)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    /// STREAMINFO for 4096-sample blocks, 44.1 kHz stereo, 16 bits, 441000 samples
    fn stream_info() -> Vec<u8>
    {
        [&[0x10, 0x00, 0x10, 0x00, 0, 0, 0x0E, 0, 0x30, 0][..], &[0x0A, 0xC4, 0x42, 0xF0, 0x00, 0x06, 0xBA, 0xA8], &[0; 16]].concat()
    }

    #[test]
    fn test_stream_info_and_blocks()
    {
        let payload = [&[0, 0, 0, 0, 0x00, 0, 0, 34][..], &stream_info(), &[0x81, 0, 0, 2, 0, 0]].concat();
        let mut problems = Vec::new();
        let dfla = FlacSpecificBox::parse(&payload, &mut problems).unwrap();
        assert_eq!(
            dfla.blocks[0].stream_info,
            Some(FlacStreamInfo {
                min_block_size:  4096,
                max_block_size:  4096,
                min_frame_size:  14,
                max_frame_size:  12288,
                sample_rate:     44100,
                channels:        2,
                bits_per_sample: 16,
                total_samples:   441_000
            })
        );
        assert_eq!(dfla.blocks[1].block_type, 1);
        assert!(problems.is_empty(), "{:?}", problems);
    }

    #[test]
    fn test_block_order_and_termination()
    {
        let mut problems = Vec::new();
        FlacSpecificBox::parse(&[0, 0, 0, 0, 0x01, 0, 0, 1, 0], &mut problems).unwrap();
        assert_eq!(problems, ["the first metadata block must be a 34-byte STREAMINFO block", "no metadata block is marked as the last one"]);
        assert!(FlacSpecificBox::parse(&[0, 0, 0, 0, 0x80, 0, 0, 34, 0], &mut Vec::new()).is_err());
    }
}
