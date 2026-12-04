//! Sample entries: the children of `stsd`, their fixed prefixes and how a format is assigned a layout
//!
//! The layout of a sample entry depends on the handler of its track: every entry of a video track starts with the
//! visual fields, every entry of a sound track with the audio fields, whatever its format code. Only when the handler is
//! unknown is the layout chosen from well-known format codes. Codec configuration boxes follow the prefix as ordinary
//! child boxes.

use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    diagnostic::Unsupported,
    isobmff::{container::ContainerKind, fourcc::FourCc},
    printable::Printable
};

/// Size of the fields every sample entry starts with: six reserved bytes and the data reference index
const HEADER_LEN: usize = 8;

/// Size of the visual sample entry prefix
pub const VISUAL_PREFIX_LEN: usize = 78;

/// Size of the audio sample entry prefix in version 0 and in the ISO version 1 layout
const AUDIO_PREFIX_LEN: usize = 28;

/// Size of the QuickTime version 1 sound description prefix
const QUICKTIME_V1_PREFIX_LEN: usize = 44;

/// Size of the QuickTime version 2 sound description prefix
const QUICKTIME_V2_PREFIX_LEN: usize = 64;

/// Size of the 3GPP timed text sample entry prefix
const TIMED_TEXT_PREFIX_LEN: usize = 38;

/// Size of the QuickTime timecode sample entry prefix
const TIMECODE_PREFIX_LEN: usize = 26;

/// Returns the container kind of the `stsd` child with format `format`, or `None` if its layout is not known
///
/// `handler` is the handler type of the track, if its `hdlr` box was decoded before the sample table; `stsd_version`
/// distinguishes the ISO version 1 audio layout from the QuickTime one.
pub fn sample_entry_kind(format: &FourCc, handler: Option<&FourCc>, stsd_version: u8) -> Option<ContainerKind>
{
    match handler.map(FourCc::as_bytes)
    {
        | Some(b"vide" | b"auxv" | b"pict") => Some(ContainerKind::VisualSampleEntry),
        | Some(b"soun") => Some(ContainerKind::AudioSampleEntry { stsd_version }),
        | Some(_) => other_kind(format),
        | None => match format.as_bytes()
        {
            | b"avc1" | b"avc2" | b"avc3" | b"avc4" | b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" | b"dva1" | b"dvav" | b"av01" | b"vp08" | b"vp09" | b"mp4v" |
            b"s263" | b"encv" | b"mjp2" | b"jpeg" | b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => Some(ContainerKind::VisualSampleEntry),
            | b"mp4a" | b"enca" | b"ac-3" | b"ec-3" | b"ac-4" | b"Opus" | b"fLaC" | b"alac" | b"samr" | b"sawb" | b"mha1" | b"mhm1" | b"lpcm" | b"sowt" |
            b"twos" | b"ipcm" | b"fpcm" | b"dtsc" | b"dtsh" | b"dtsl" | b"dtse" | b".mp3" | b"mp3 " => Some(ContainerKind::AudioSampleEntry { stsd_version }),
            | _ => other_kind(format)
        }
    }
}

/// Returns the container kind of the timed text and timecode formats, whose layout follows from the format
fn other_kind(format: &FourCc) -> Option<ContainerKind>
{
    match format.as_bytes()
    {
        | b"tx3g" => Some(ContainerKind::TimedTextSampleEntry),
        | b"wvtt" => Some(ContainerKind::WebVttSampleEntry),
        | b"tmcd" => Some(ContainerKind::TimecodeSampleEntry),
        | _ => None
    }
}

/// Reads the fields every sample entry starts with and returns the data reference index
///
/// Non-zero reserved bytes and a zero data reference index are recorded in `problems`.
///
/// # Errors
///
/// Returns an error if the fields are truncated
fn read_header(reader: &mut ByteReader, problems: &mut Vec<String>) -> Result<u16>
{
    if reader.bytes(6)?.iter().any(|&byte| byte != 0)
    {
        problems.push("reserved sample entry bytes are not zero".to_string());
    }
    let data_reference_index = u16::from_be_bytes(reader.array()?);
    if data_reference_index == 0
    {
        problems.push("data reference index 0 is invalid; indexes start at 1".to_string());
    }
    Ok(data_reference_index)
}

/// Formats a 16.16 fixed-point value, without decimals when it is whole
fn fixed_16_16(value: u32) -> String
{
    if value & 0xFFFF == 0
    {
        (value >> 16).to_string()
    }
    else
    {
        format!("{:.4}", f64::from(value) / 65536.0)
    }
}

/// Decoded prefix of a sample entry
#[derive(Debug, Clone)]
pub enum SampleEntry
{
    Visual(VisualSampleEntry),
    Audio(AudioSampleEntry),
    TimedText(TimedTextSampleEntry),
    Timecode(TimecodeSampleEntry),
    /// WebVTT entry: the common fields only, followed by the configuration children
    WebVtt
    {
        data_reference_index: u16
    },
    /// Entry of a format whose layout is not known: only the common fields are decoded
    Other
    {
        data_reference_index: u16,
        format_data_len:      usize
    }
}

impl SampleEntry
{
    /// Parses the prefix of a visual sample entry
    ///
    /// # Errors
    ///
    /// Returns an error if the 78-byte prefix is truncated
    pub fn parse_visual(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        VisualSampleEntry::parse(data, problems).map(SampleEntry::Visual)
    }

    /// Parses the prefix of an audio sample entry inside an `stsd` of `stsd_version`
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix of its version is truncated, or an [`Unsupported`] error for versions above 2
    pub fn parse_audio(data: &[u8], stsd_version: u8, problems: &mut Vec<String>) -> Result<Self>
    {
        AudioSampleEntry::parse(data, stsd_version, problems).map(SampleEntry::Audio)
    }

    /// Parses the prefix of a 3GPP timed text (`tx3g`) sample entry
    ///
    /// # Errors
    ///
    /// Returns an error if the 38-byte prefix is truncated
    pub fn parse_timed_text(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        TimedTextSampleEntry::parse(data, problems).map(SampleEntry::TimedText)
    }

    /// Parses the prefix of a QuickTime timecode (`tmcd`) sample entry
    ///
    /// # Errors
    ///
    /// Returns an error if the 26-byte prefix is truncated
    pub fn parse_timecode(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        TimecodeSampleEntry::parse(data, problems).map(SampleEntry::Timecode)
    }

    /// Parses the common fields of a WebVTT (`wvtt`) sample entry
    ///
    /// # Errors
    ///
    /// Returns an error if the 8 common bytes are truncated
    pub fn parse_webvtt(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        Ok(SampleEntry::WebVtt { data_reference_index: read_header(&mut ByteReader::new(data), problems)? })
    }

    /// Parses the common fields of an entry whose format-specific layout is not known; the rest stays undecoded
    ///
    /// # Errors
    ///
    /// Returns an error if the 8 common bytes are truncated
    pub fn parse_other(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let data_reference_index = read_header(&mut reader, problems)?;
        Ok(SampleEntry::Other { data_reference_index, format_data_len: reader.remaining() })
    }

    /// Returns the number of payload bytes before the first child box
    pub fn prefix_len(&self) -> usize
    {
        match self
        {
            | SampleEntry::Visual(_) => VISUAL_PREFIX_LEN,
            | SampleEntry::Audio(entry) => entry.prefix_len(),
            | SampleEntry::TimedText(_) => TIMED_TEXT_PREFIX_LEN,
            | SampleEntry::Timecode(entry) => TIMECODE_PREFIX_LEN + entry.padding_len,
            | SampleEntry::WebVtt { .. } | SampleEntry::Other { .. } => HEADER_LEN
        }
    }
}

impl fmt::Display for SampleEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | SampleEntry::Visual(entry) => write!(f, "{}", entry),
            | SampleEntry::Audio(entry) => write!(f, "{}", entry),
            | SampleEntry::TimedText(entry) => write!(f, "{}", entry),
            | SampleEntry::Timecode(entry) => write!(f, "{}", entry),
            | SampleEntry::WebVtt { data_reference_index } => writeln!(f, "Data Reference Index: {}", data_reference_index),
            | SampleEntry::Other { data_reference_index, format_data_len } =>
            {
                writeln!(f, "Data Reference Index: {}", data_reference_index)?;
                writeln!(f, "Format-Specific Data: {} bytes (layout not decoded)", format_data_len)
            }
        }
    }
}

/// Visual sample entry prefix; the QuickTime image description shares the layout and names some reserved fields
#[derive(Debug, Clone)]
pub struct VisualSampleEntry
{
    pub data_reference_index:  u16,
    /// QuickTime version and revision; zero in ISO files
    pub version:               u16,
    pub revision:              u16,
    /// QuickTime vendor code; zero in ISO files
    pub vendor:                FourCc,
    pub temporal_quality:      u32,
    pub spatial_quality:       u32,
    pub width:                 u16,
    pub height:                u16,
    /// Resolutions in 16.16 fixed-point pixels per inch
    pub horizontal_resolution: u32,
    pub vertical_resolution:   u32,
    pub frame_count:           u16,
    pub compressor_name:       String,
    pub depth:                 u16,
    /// QuickTime color table ID; -1 in ISO files
    pub color_table_id:        i16
}

impl VisualSampleEntry
{
    /// Parses the 78-byte visual prefix
    ///
    /// A zero frame count and a compressor name longer than its 31-byte field are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let data_reference_index = read_header(&mut reader, problems)?;
        let version = u16::from_be_bytes(reader.array()?);
        let revision = u16::from_be_bytes(reader.array()?);
        let vendor = FourCc(reader.array()?);
        let temporal_quality = reader.u32()?;
        let spatial_quality = reader.u32()?;
        let width = u16::from_be_bytes(reader.array()?);
        let height = u16::from_be_bytes(reader.array()?);
        let horizontal_resolution = reader.u32()?;
        let vertical_resolution = reader.u32()?;
        reader.skip(4)?; // reserved; the QuickTime data size
        let frame_count = u16::from_be_bytes(reader.array()?);
        let name_field = reader.bytes(32)?;
        let depth = u16::from_be_bytes(reader.array()?);
        let color_table_id = reader.i16()?;

        // The compressor name is a Pascal string: a length byte and up to 31 bytes of text
        let name_len = usize::from(name_field[0]);
        if name_len > 31
        {
            problems.push(format!("compressor name length {} exceeds its 31-byte field", name_len));
        }
        let compressor_name = String::from_utf8_lossy(&name_field[1..1 + name_len.min(31)]).into_owned();
        if frame_count == 0
        {
            problems.push("frame count 0 is invalid; every sample holds at least one frame".to_string());
        }

        Ok(VisualSampleEntry {
            data_reference_index,
            version,
            revision,
            vendor,
            temporal_quality,
            spatial_quality,
            width,
            height,
            horizontal_resolution,
            vertical_resolution,
            frame_count,
            compressor_name,
            depth,
            color_table_id
        })
    }
}

impl fmt::Display for VisualSampleEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Data Reference Index: {}", self.data_reference_index)?;
        if self.version != 0 || self.revision != 0 || self.vendor.0 != [0; 4]
        {
            writeln!(f, "QuickTime Version: {} (revision {}, vendor '{}')", self.version, self.revision, self.vendor)?;
            writeln!(f, "Quality: temporal {}, spatial {}", self.temporal_quality, self.spatial_quality)?;
        }
        writeln!(f, "Dimensions: {} x {} pixels", self.width, self.height)?;
        writeln!(f, "Resolution: {} x {} dpi", fixed_16_16(self.horizontal_resolution), fixed_16_16(self.vertical_resolution))?;
        writeln!(f, "Frame Count: {}", self.frame_count)?;
        writeln!(f, "Compressor Name: \"{}\"", Printable(&self.compressor_name))?;
        writeln!(f, "Depth: {}", self.depth)?;
        if self.color_table_id != -1
        {
            writeln!(f, "Color Table ID: {}", self.color_table_id)?;
        }
        Ok(())
    }
}

/// Layout-specific fields of an audio sample entry
#[derive(Debug, Clone, PartialEq)]
pub enum AudioLayout
{
    /// Version 0 of the ISO and QuickTime layouts
    Base,
    /// ISO `AudioSampleEntryV1` inside a version 1 `stsd`; the same fields as version 0
    IsoVersion1,
    /// QuickTime sound description version 1: packet and frame sizes for compressed audio
    QuickTimeV1
    {
        samples_per_packet: u32, bytes_per_packet: u32, bytes_per_frame: u32, bytes_per_sample: u32
    },
    /// QuickTime sound description version 2: the real rate and channel count replace the version 0 fields
    QuickTimeV2
    {
        sample_rate:       f64,
        channel_count:     u32,
        bits_per_channel:  u32,
        format_flags:      u32,
        bytes_per_packet:  u32,
        frames_per_packet: u32
    }
}

/// Audio sample entry prefix, in the ISO layout or one of the QuickTime sound description versions
#[derive(Debug, Clone)]
pub struct AudioSampleEntry
{
    pub data_reference_index: u16,
    pub version:              u16,
    pub revision:             u16,
    pub vendor:               FourCc,
    pub channel_count:        u16,
    pub sample_size:          u16,
    pub compression_id:       i16,
    pub packet_size:          u16,
    /// Sample rate in 16.16 fixed point
    pub sample_rate:          u32,
    pub layout:               AudioLayout
}

impl AudioSampleEntry
{
    /// Parses the audio prefix; its version selects the layout
    ///
    /// Version 1 is the ISO layout inside a version 1 `stsd` and the QuickTime layout otherwise. QuickTime version 2
    /// marker fields without their fixed values are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix of the version is truncated, or an [`Unsupported`] error for versions above 2
    pub fn parse(data: &[u8], stsd_version: u8, problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let data_reference_index = read_header(&mut reader, problems)?;
        let version = u16::from_be_bytes(reader.array()?);
        if version > 2
        {
            return Err(Unsupported(format!("audio sample entry version {} is not supported", version)).into());
        }
        let revision = u16::from_be_bytes(reader.array()?);
        let vendor = FourCc(reader.array()?);
        let channel_count = u16::from_be_bytes(reader.array()?);
        let sample_size = u16::from_be_bytes(reader.array()?);
        let compression_id = reader.i16()?;
        let packet_size = u16::from_be_bytes(reader.array()?);
        let sample_rate = reader.u32()?;

        let layout = match (version, stsd_version)
        {
            | (0, _) => AudioLayout::Base,
            | (1, 1) => AudioLayout::IsoVersion1,
            | (1, _) => AudioLayout::QuickTimeV1 {
                samples_per_packet: reader.u32()?,
                bytes_per_packet:   reader.u32()?,
                bytes_per_frame:    reader.u32()?,
                bytes_per_sample:   reader.u32()?
            },
            | _ =>
            {
                reader.skip(4)?; // size of the structure without extensions
                let real_sample_rate = f64::from_bits(reader.u64()?);
                let real_channel_count = reader.u32()?;
                // The version 0 fields and one more word hold fixed values, so older readers see a placeholder format
                let marker = reader.u32()?;
                if (channel_count, sample_size, compression_id, packet_size, sample_rate, marker) != (3, 16, -2, 0, 0x0001_0000, 0x7F00_0000)
                {
                    problems.push("QuickTime version 2 marker fields do not have their fixed values".to_string());
                }
                AudioLayout::QuickTimeV2 {
                    sample_rate:       real_sample_rate,
                    channel_count:     real_channel_count,
                    bits_per_channel:  reader.u32()?,
                    format_flags:      reader.u32()?,
                    bytes_per_packet:  reader.u32()?,
                    frames_per_packet: reader.u32()?
                }
            }
        };

        Ok(AudioSampleEntry { data_reference_index, version, revision, vendor, channel_count, sample_size, compression_id, packet_size, sample_rate, layout })
    }

    /// Returns the size of the prefix of this layout
    pub fn prefix_len(&self) -> usize
    {
        match self.layout
        {
            | AudioLayout::Base | AudioLayout::IsoVersion1 => AUDIO_PREFIX_LEN,
            | AudioLayout::QuickTimeV1 { .. } => QUICKTIME_V1_PREFIX_LEN,
            | AudioLayout::QuickTimeV2 { .. } => QUICKTIME_V2_PREFIX_LEN
        }
    }
}

impl fmt::Display for AudioSampleEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Data Reference Index: {}", self.data_reference_index)?;
        let layout = match self.layout
        {
            | AudioLayout::Base => "",
            | AudioLayout::IsoVersion1 => " (ISO AudioSampleEntryV1)",
            | AudioLayout::QuickTimeV1 { .. } | AudioLayout::QuickTimeV2 { .. } => " (QuickTime sound description)"
        };
        writeln!(f, "Version: {}{}", self.version, layout)?;
        if self.vendor.0 != [0; 4]
        {
            writeln!(f, "Vendor: '{}'", self.vendor)?;
        }
        match self.layout
        {
            | AudioLayout::QuickTimeV2 { sample_rate, channel_count, bits_per_channel, format_flags, bytes_per_packet, frames_per_packet } =>
            {
                writeln!(f, "Channels: {}", channel_count)?;
                writeln!(f, "Bits per Channel: {}", bits_per_channel)?;
                writeln!(f, "Sample Rate: {} Hz", sample_rate)?;
                writeln!(f, "Format Flags: 0x{:08X}", format_flags)?;
                writeln!(f, "Bytes per Packet: {}, Frames per Packet: {}", bytes_per_packet, frames_per_packet)
            }
            | AudioLayout::Base | AudioLayout::IsoVersion1 | AudioLayout::QuickTimeV1 { .. } =>
            {
                writeln!(f, "Channels: {}", self.channel_count)?;
                writeln!(f, "Sample Size: {} bits", self.sample_size)?;
                writeln!(f, "Sample Rate: {} Hz", fixed_16_16(self.sample_rate))?;
                if let AudioLayout::QuickTimeV1 { samples_per_packet, bytes_per_packet, bytes_per_frame, bytes_per_sample } = self.layout
                {
                    writeln!(f, "Compression ID: {}", self.compression_id)?;
                    writeln!(
                        f,
                        "Samples per Packet: {}, Bytes per Packet: {}, Bytes per Frame: {}, Bytes per Sample: {}",
                        samples_per_packet, bytes_per_packet, bytes_per_frame, bytes_per_sample
                    )?;
                }
                Ok(())
            }
        }
    }
}

/// 3GPP timed text (`tx3g`) sample entry prefix: display flags, placement and the default style
#[derive(Debug, Clone)]
pub struct TimedTextSampleEntry
{
    pub data_reference_index:     u16,
    pub display_flags:            u32,
    pub horizontal_justification: i8,
    pub vertical_justification:   i8,
    pub background_color:         [u8; 4],
    /// Default text box: top, left, bottom, right
    pub text_box:                 [i16; 4],
    pub font_id:                  u16,
    pub face_style_flags:         u8,
    pub font_size:                u8,
    pub text_color:               [u8; 4]
}

impl TimedTextSampleEntry
{
    /// Parses the 38-byte `tx3g` prefix
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let data_reference_index = read_header(&mut reader, problems)?;
        let display_flags = reader.u32()?;
        let horizontal_justification = reader.u8()? as i8;
        let vertical_justification = reader.u8()? as i8;
        let background_color = reader.array()?;
        let text_box = [reader.i16()?, reader.i16()?, reader.i16()?, reader.i16()?];
        reader.skip(4)?; // first and last character of the default style record
        Ok(TimedTextSampleEntry {
            data_reference_index,
            display_flags,
            horizontal_justification,
            vertical_justification,
            background_color,
            text_box,
            font_id: u16::from_be_bytes(reader.array()?),
            face_style_flags: reader.u8()?,
            font_size: reader.u8()?,
            text_color: reader.array()?
        })
    }
}

impl fmt::Display for TimedTextSampleEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let rgba = |color: &[u8; 4]| format!("#{:02X}{:02X}{:02X}{:02X}", color[0], color[1], color[2], color[3]);
        writeln!(f, "Data Reference Index: {}", self.data_reference_index)?;
        writeln!(f, "Display Flags: 0x{:08X}", self.display_flags)?;
        writeln!(f, "Justification: horizontal {}, vertical {}", self.horizontal_justification, self.vertical_justification)?;
        writeln!(f, "Background Color: {}", rgba(&self.background_color))?;
        let [top, left, bottom, right] = self.text_box;
        writeln!(f, "Text Box: top {}, left {}, bottom {}, right {}", top, left, bottom, right)?;
        writeln!(f, "Default Style: font {}, size {}, face flags 0x{:02X}, color {}", self.font_id, self.font_size, self.face_style_flags, rgba(&self.text_color))
    }
}

/// QuickTime timecode (`tmcd`) sample entry prefix: how the samples of a timecode track count frames
#[derive(Debug, Clone)]
pub struct TimecodeSampleEntry
{
    pub data_reference_index: u16,
    pub flags:                u32,
    pub timescale:            u32,
    pub frame_duration:       u32,
    pub frames_per_second:    u8,
    /// Zero bytes after the fields that are too short for a child box, such as the empty 16-bit source reference size
    /// that ffmpeg writes
    pub padding_len:          usize
}

impl TimecodeSampleEntry
{
    /// Flag: the samples hold a counter instead of a time
    const COUNTER: u32 = 0x8;
    /// Flag: drop-frame timecode
    const DROP_FRAME: u32 = 0x1;
    /// Flag: negative times are allowed
    const NEGATIVE_TIMES: u32 = 0x4;
    /// Flag: the timecode wraps at 24 hours
    const WRAPS_AT_24_HOURS: u32 = 0x2;

    /// Parses the 26-byte timecode prefix; a zero timescale or frame duration is recorded in `problems`
    ///
    /// Up to 7 zero bytes after the fields cannot start a child box and are kept as padding of the prefix.
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let data_reference_index = read_header(&mut reader, problems)?;
        reader.skip(4)?; // reserved
        let mut entry = TimecodeSampleEntry {
            data_reference_index,
            flags: reader.u32()?,
            timescale: reader.u32()?,
            frame_duration: reader.u32()?,
            frames_per_second: reader.u8()?,
            padding_len: 0
        };
        reader.skip(1)?; // reserved
        let rest = reader.rest();
        if rest.len() < 8 && rest.iter().all(|&byte| byte == 0)
        {
            entry.padding_len = rest.len();
        }
        if entry.timescale == 0 || entry.frame_duration == 0
        {
            problems.push("timescale and frame duration must not be 0".to_string());
        }
        Ok(entry)
    }
}

impl fmt::Display for TimecodeSampleEntry
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        let names =
            [(Self::DROP_FRAME, "drop frame"), (Self::WRAPS_AT_24_HOURS, "24-hour wrap"), (Self::NEGATIVE_TIMES, "negative times"), (Self::COUNTER, "counter")];
        let flags: Vec<&str> = names.iter().filter(|(flag, _)| self.flags & flag != 0).map(|(_, name)| *name).collect();
        writeln!(f, "Data Reference Index: {}", self.data_reference_index)?;
        writeln!(
            f,
            "Flags: 0x{:08X}{}",
            self.flags,
            if flags.is_empty() == true
            {
                String::new()
            }
            else
            {
                format!(" ({})", flags.join(", "))
            }
        )?;
        writeln!(f, "Timescale: {} units/second, Frame Duration: {} units", self.timescale, self.frame_duration)?;
        writeln!(f, "Frames per Second: {}", self.frames_per_second)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Common sample entry fields with data reference index 1
    const HEADER: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];

    /// Builds a visual prefix of `width` x `height` with the compressor name `name`
    fn visual(width: u16, height: u16, name: &[u8]) -> Vec<u8>
    {
        let mut name_field = [0u8; 32];
        name_field[0] = name.len() as u8;
        name_field[1..1 + name.len()].copy_from_slice(name);
        [&HEADER[..], &[0; 16], &width.to_be_bytes(), &height.to_be_bytes(), &[0, 0x48, 0, 0, 0, 0x48, 0, 0], &[0; 4], &[0, 1], &name_field, &[0, 0x18, 0xFF, 0xFF]]
            .concat()
    }

    /// Builds an audio prefix of `version` with 2 channels, 16-bit samples at 44100 Hz, followed by `extra`
    fn audio(version: u16, extra: &[u8]) -> Vec<u8>
    {
        [&HEADER[..], &version.to_be_bytes(), &[0; 6], &[0, 2, 0, 16, 0, 0, 0, 0], &(44100u32 << 16).to_be_bytes(), extra].concat()
    }

    #[test]
    fn test_kind_follows_handler_then_format()
    {
        let vide = FourCc(*b"vide");
        let soun = FourCc(*b"soun");
        assert_eq!(sample_entry_kind(&FourCc(*b"xyz1"), Some(&vide), 0), Some(ContainerKind::VisualSampleEntry));
        assert_eq!(sample_entry_kind(&FourCc(*b"avc1"), Some(&soun), 1), Some(ContainerKind::AudioSampleEntry { stsd_version: 1 }));
        assert_eq!(sample_entry_kind(&FourCc(*b"tx3g"), Some(&FourCc(*b"sbtl")), 0), Some(ContainerKind::TimedTextSampleEntry));
        assert_eq!(sample_entry_kind(&FourCc(*b"mp4a"), Some(&FourCc(*b"meta")), 0), None);
        assert_eq!(sample_entry_kind(&FourCc(*b"hvc1"), None, 0), Some(ContainerKind::VisualSampleEntry));
        assert_eq!(sample_entry_kind(&FourCc(*b"wvtt"), None, 0), Some(ContainerKind::WebVttSampleEntry));
        assert_eq!(sample_entry_kind(&FourCc(*b"rtp "), None, 0), None);
    }

    #[test]
    fn test_visual_prefix_fields_and_problems()
    {
        let mut problems = Vec::new();
        let SampleEntry::Visual(entry) = SampleEntry::parse_visual(&visual(1920, 1080, b"Lavc libx264"), &mut problems).unwrap()
        else
        {
            panic!("visual entry expected");
        };
        assert_eq!((entry.width, entry.height, entry.frame_count, entry.depth, entry.color_table_id), (1920, 1080, 1, 24, -1));
        assert_eq!(entry.compressor_name, "Lavc libx264");
        assert!(entry.to_string().contains("Resolution: 72 x 72 dpi"));
        assert!(problems.is_empty());

        let mut bad = visual(16, 16, b"");
        bad[7] = 0;
        bad[42] = 40;
        SampleEntry::parse_visual(&bad, &mut problems).unwrap();
        assert_eq!(problems, ["data reference index 0 is invalid; indexes start at 1", "compressor name length 40 exceeds its 31-byte field"]);
        assert!(SampleEntry::parse_visual(&visual(16, 16, b"")[..77], &mut Vec::new()).is_err());
    }

    #[test]
    fn test_audio_layouts_by_version()
    {
        let mut problems = Vec::new();
        let base = SampleEntry::parse_audio(&audio(0, &[]), 0, &mut problems).unwrap();
        assert_eq!(base.prefix_len(), 28);
        assert!(base.to_string().contains("Sample Rate: 44100 Hz"));

        assert_eq!(SampleEntry::parse_audio(&audio(1, &[]), 1, &mut problems).unwrap().prefix_len(), 28);
        assert!(SampleEntry::parse_audio(&audio(1, &[]), 0, &mut problems).is_err());
        let quicktime_v1 = SampleEntry::parse_audio(&audio(1, &[0, 0, 4, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 2]), 0, &mut problems).unwrap();
        assert_eq!(quicktime_v1.prefix_len(), 44);
        assert!(problems.is_empty());

        assert!(SampleEntry::parse_audio(&audio(3, &[]), 0, &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_quicktime_v2_reads_real_rate_and_checks_markers()
    {
        let v2_fields = |channel_count: u16| {
            [
                &HEADER[..],
                &[0, 2, 0, 0, 0, 0, 0, 0],
                &channel_count.to_be_bytes(),
                &[0, 16, 0xFF, 0xFE, 0, 0, 0, 1, 0, 0],
                &[0, 0, 0, 72],
                &96000f64.to_bits().to_be_bytes(),
                &[0, 0, 0, 6, 0x7F, 0, 0, 0, 0, 0, 0, 24, 0, 0, 0, 0x0C, 0, 0, 0, 18, 0, 0, 0, 1]
            ]
            .concat()
        };
        let mut problems = Vec::new();
        let entry = SampleEntry::parse_audio(&v2_fields(3), 0, &mut problems).unwrap();
        assert_eq!(entry.prefix_len(), 64);
        assert!(entry.to_string().contains("Channels: 6\nBits per Channel: 24\nSample Rate: 96000 Hz"), "{}", entry);
        assert!(problems.is_empty());

        SampleEntry::parse_audio(&v2_fields(2), 0, &mut problems).unwrap();
        assert_eq!(problems, ["QuickTime version 2 marker fields do not have their fixed values"]);
    }

    #[test]
    fn test_timecode_entry()
    {
        let tmcd = [&HEADER[..], &[0; 4], &[0, 0, 0, 0x02], &[0, 0, 0x61, 0xA8], &[0, 0, 0x03, 0xE8], &[24, 0]].concat();
        let mut problems = Vec::new();
        let SampleEntry::Timecode(entry) = SampleEntry::parse_timecode(&tmcd, &mut problems).unwrap()
        else
        {
            panic!("timecode entry expected");
        };
        assert_eq!((entry.timescale, entry.frame_duration, entry.frames_per_second), (25000, 1000, 24));
        assert!(entry.to_string().contains("Flags: 0x00000002 (24-hour wrap)"));
        assert!(problems.is_empty());
        assert_eq!(sample_entry_kind(&FourCc(*b"tmcd"), Some(&FourCc(*b"tmcd")), 0), Some(ContainerKind::TimecodeSampleEntry));
        assert!(SampleEntry::parse_timecode(&tmcd[..25], &mut Vec::new()).is_err());
        // ffmpeg ends the entry with an empty 16-bit source reference size
        assert_eq!(SampleEntry::parse_timecode(&[&tmcd[..], &[0, 0]].concat(), &mut Vec::new()).unwrap().prefix_len(), 28);
        assert_eq!(SampleEntry::parse_timecode(&[&tmcd[..], &[0, 0, 0, 12]].concat(), &mut Vec::new()).unwrap().prefix_len(), 26);
    }

    #[test]
    fn test_timed_text_and_other_entries()
    {
        let tx3g = [&HEADER[..], &[0, 0, 0, 0, 1, 0xFF, 0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0x3C, 0x01, 0x40, 0, 0, 0, 0, 0, 1, 0, 0x12, 0xFF, 0xFF, 0xFF, 0xFF]].concat();
        let SampleEntry::TimedText(entry) = SampleEntry::parse_timed_text(&tx3g, &mut Vec::new()).unwrap()
        else
        {
            panic!("timed text entry expected");
        };
        assert_eq!((entry.horizontal_justification, entry.vertical_justification, entry.text_box, entry.font_size), (1, -1, [0, 0, 60, 320], 0x12));

        let other = SampleEntry::parse_other(&[&HEADER[..], &[1, 2, 3]].concat(), &mut Vec::new()).unwrap();
        assert!(other.to_string().contains("Format-Specific Data: 3 bytes"));
        assert!(SampleEntry::parse_other(&HEADER[..7], &mut Vec::new()).is_err());
    }

    /// QuickTime version 1 sound description fields after the version 0 fields
    const QUICKTIME_V1_FIELDS: [u8; 16] = [0, 0, 4, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 2];

    /// Builds a QuickTime version 2 sound description: 6 channels of 24 bits at 96 kHz
    fn quicktime_v2() -> Vec<u8>
    {
        [&HEADER[..], &[0, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 16, 0xFF, 0xFE, 0, 0, 0, 1, 0, 0], &[0, 0, 0, 72], &96000f64.to_bits().to_be_bytes(), &[
            0, 0, 0, 6, 0x7F, 0, 0, 0, 0, 0, 0, 24, 0, 0, 0, 0x0C, 0, 0, 0, 18, 0, 0, 0, 1
        ]]
        .concat()
    }

    /// tx3g prefix: centered, bottom-justified, transparent background, 60 x 320 text box, font 1 of size 18 in white
    const TX3G: [u8; 38] =
        [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0xFF, 0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0x3C, 0x01, 0x40, 0, 0, 0, 0, 0, 1, 0, 0x12, 0xFF, 0xFF, 0xFF, 0xFF];

    /// tmcd prefix: 24-hour wrap, 25000 units per second, 1000 units per frame, 24 frames per second
    const TMCD: [u8; 26] = [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0x02, 0, 0, 0x61, 0xA8, 0, 0, 0x03, 0xE8, 24, 0];

    /// Asserts that every proper prefix of `data` fails to parse with a truncation error
    fn assert_truncation_errors(data: &[u8], parse: impl Fn(&[u8]) -> Result<SampleEntry>)
    {
        for len in 0..data.len()
        {
            let error = parse(&data[..len]).unwrap_err();
            assert!(error.to_string().starts_with("Need "), "{}: {}", len, error);
        }
    }

    #[test]
    fn test_truncated_prefixes_are_errors()
    {
        assert_truncation_errors(&visual(16, 16, b""), |data| SampleEntry::parse_visual(data, &mut Vec::new()));
        assert_truncation_errors(&audio(0, &[]), |data| SampleEntry::parse_audio(data, 0, &mut Vec::new()));
        assert_truncation_errors(&audio(1, &QUICKTIME_V1_FIELDS), |data| SampleEntry::parse_audio(data, 0, &mut Vec::new()));
        assert_truncation_errors(&quicktime_v2(), |data| SampleEntry::parse_audio(data, 0, &mut Vec::new()));
        assert_truncation_errors(&TX3G, |data| SampleEntry::parse_timed_text(data, &mut Vec::new()));
        assert_truncation_errors(&TMCD, |data| SampleEntry::parse_timecode(data, &mut Vec::new()));
        assert_truncation_errors(&HEADER, |data| SampleEntry::parse_webvtt(data, &mut Vec::new()));
    }

    #[test]
    fn test_nonzero_reserved_header_bytes_are_a_problem()
    {
        let mut problems = Vec::new();
        let entry = SampleEntry::parse_webvtt(&[0, 0, 0, 0, 0, 1, 0, 1], &mut problems).unwrap();
        assert_eq!(entry.prefix_len(), 8);
        assert_eq!(problems, ["reserved sample entry bytes are not zero"]);
    }

    #[test]
    fn test_display_of_header_only_entries()
    {
        let webvtt = SampleEntry::parse_webvtt(&HEADER, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&webvtt), "Data Reference Index: 1\n");
        let other = SampleEntry::parse_other(&[&HEADER[..], &[1, 2, 3]].concat(), &mut Vec::new()).unwrap();
        assert_eq!(other.prefix_len(), 8);
        assert_eq!(display_with_failures(&other), "Data Reference Index: 1\nFormat-Specific Data: 3 bytes (layout not decoded)\n");
    }

    #[test]
    fn test_visual_display_of_iso_fields()
    {
        let mut data = visual(1920, 1080, b"Lavc");
        data[30] = 0x80;
        let entry = SampleEntry::parse_visual(&data, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&entry),
            "Data Reference Index: 1\nDimensions: 1920 x 1080 pixels\nResolution: 72.5000 x 72 dpi\nFrame Count: 1\nCompressor Name: \"Lavc\"\nDepth: 24\n"
        );
    }

    #[test]
    fn test_visual_display_of_quicktime_fields()
    {
        let mut data = visual(16, 16, b"");
        data[9] = 1;
        data[41] = 0;
        data[76] = 0;
        let mut problems = Vec::new();
        let entry = SampleEntry::parse_visual(&data, &mut problems).unwrap();
        assert_eq!(problems, ["frame count 0 is invalid; every sample holds at least one frame"]);
        assert_eq!(
            display_with_failures(&entry),
            "Data Reference Index: 1\nQuickTime Version: 1 (revision 0, vendor '\\x00\\x00\\x00\\x00')\nQuality: temporal 0, spatial 0\nDimensions: 16 x 16 \
             pixels\nResolution: 72 x 72 dpi\nFrame Count: 0\nCompressor Name: \"\"\nDepth: 24\nColor Table ID: 255\n"
        );
    }

    #[test]
    fn test_any_quicktime_field_shows_the_quicktime_lines()
    {
        for index in [9, 11, 15]
        {
            let mut data = visual(16, 16, b"");
            data[index] = 1;
            let entry = SampleEntry::parse_visual(&data, &mut Vec::new()).unwrap();
            assert!(entry.to_string().contains("QuickTime Version: "), "{}", index);
        }
    }

    #[test]
    fn test_audio_display_of_every_layout()
    {
        let base = SampleEntry::parse_audio(&audio(0, &[]), 0, &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&base), "Data Reference Index: 1\nVersion: 0\nChannels: 2\nSample Size: 16 bits\nSample Rate: 44100 Hz\n");
        let iso_v1 = SampleEntry::parse_audio(&audio(1, &[]), 1, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&iso_v1),
            "Data Reference Index: 1\nVersion: 1 (ISO AudioSampleEntryV1)\nChannels: 2\nSample Size: 16 bits\nSample Rate: 44100 Hz\n"
        );
        let mut data = audio(1, &QUICKTIME_V1_FIELDS);
        data[12..16].copy_from_slice(b"appl");
        let quicktime_v1 = SampleEntry::parse_audio(&data, 0, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&quicktime_v1),
            "Data Reference Index: 1\nVersion: 1 (QuickTime sound description)\nVendor: 'appl'\nChannels: 2\nSample Size: 16 bits\nSample Rate: 44100 \
             Hz\nCompression ID: 0\nSamples per Packet: 1024, Bytes per Packet: 1, Bytes per Frame: 2, Bytes per Sample: 2\n"
        );
        let quicktime_v2 = SampleEntry::parse_audio(&quicktime_v2(), 0, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&quicktime_v2),
            "Data Reference Index: 1\nVersion: 2 (QuickTime sound description)\nChannels: 6\nBits per Channel: 24\nSample Rate: 96000 Hz\nFormat Flags: \
             0x0000000C\nBytes per Packet: 18, Frames per Packet: 1\n"
        );
    }

    #[test]
    fn test_timed_text_display()
    {
        let entry = SampleEntry::parse_timed_text(&TX3G, &mut Vec::new()).unwrap();
        assert_eq!(entry.prefix_len(), 38);
        assert_eq!(
            display_with_failures(&entry),
            "Data Reference Index: 1\nDisplay Flags: 0x00000000\nJustification: horizontal 1, vertical -1\nBackground Color: #000000FF\nText Box: top 0, left 0, \
             bottom 60, right 320\nDefault Style: font 1, size 18, face flags 0x00, color #FFFFFFFF\n"
        );
    }

    #[test]
    fn test_timecode_display_and_problems()
    {
        let entry = SampleEntry::parse_timecode(&TMCD, &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&entry),
            "Data Reference Index: 1\nFlags: 0x00000002 (24-hour wrap)\nTimescale: 25000 units/second, Frame Duration: 1000 units\nFrames per Second: 24\n"
        );

        let cases = [
            (16..20, 0, "Flags: 0x00000000\nTimescale: 0 units/second, Frame Duration: 1000 units"),
            (20..24, 0x0F, "Flags: 0x0000000F (drop frame, 24-hour wrap, negative times, counter)\nTimescale: 25000 units/second, Frame Duration: 0 units")
        ];
        for (field, flags_byte, expected) in cases
        {
            let mut data = TMCD;
            data[field].fill(0);
            data[15] = flags_byte;
            let mut problems = Vec::new();
            let entry = SampleEntry::parse_timecode(&[&data[..], &[0; 8]].concat(), &mut problems).unwrap();
            assert_eq!(problems, ["timescale and frame duration must not be 0"]);
            // Eight zero bytes could start a child box, so they are not padding
            assert_eq!(entry.prefix_len(), 26);
            assert_eq!(display_with_failures(&entry), format!("Data Reference Index: 1\n{}\nFrames per Second: 24\n", expected));
        }
    }
}
