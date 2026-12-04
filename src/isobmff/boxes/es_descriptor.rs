use std::fmt;

use anyhow::anyhow;

use crate::{Result, bit_reader::BitReader, byte_reader::ByteReader, isobmff::fields::FullBoxHeader, printable::Printable};

/// Deepest descriptor nesting decoded; real streams use three levels
const MAX_DESCRIPTOR_DEPTH: usize = 8;

/// ES_Descriptor tag
const ES_DESCRIPTOR_TAG: u8 = 0x03;
/// DecoderConfigDescriptor tag
const DECODER_CONFIG_TAG: u8 = 0x04;
/// DecoderSpecificInfo tag
const DECODER_SPECIFIC_INFO_TAG: u8 = 0x05;
/// SLConfigDescriptor tag
const SL_CONFIG_TAG: u8 = 0x06;

/// Sampling frequencies of the AudioSpecificConfig frequency index
const SAMPLING_FREQUENCIES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

/// Decoded MPEG-4 AudioSpecificConfig: the start of the decoder specific information of MPEG-4 audio
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSpecificConfig
{
    pub object_type:           u8,
    pub sampling_frequency:    Option<u32>,
    pub channel_configuration: u8,
    /// For SBR and PS streams: the output sampling frequency and the underlying object type
    pub extension:             Option<(Option<u32>, u8)>
}

impl AudioSpecificConfig
{
    /// Parses the leading fields of an AudioSpecificConfig; a reserved frequency index is recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the fields are truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = BitReader::new(data);
        let object_type = Self::read_object_type(&mut reader)?;
        let sampling_frequency = Self::read_frequency(&mut reader, problems)?;
        let channel_configuration = reader.u8(4)?;
        // SBR (5) and PS (29) signal the output frequency and the core object type explicitly
        let extension = if matches!(object_type, 5 | 29)
        {
            let frequency = Self::read_frequency(&mut reader, problems)?;
            Some((frequency, Self::read_object_type(&mut reader)?))
        }
        else
        {
            None
        };
        Ok(AudioSpecificConfig { object_type, sampling_frequency, channel_configuration, extension })
    }

    /// Reads a 5-bit object type, extended by 6 bits when it is 31
    fn read_object_type(reader: &mut BitReader) -> Result<u8>
    {
        let object_type = reader.u8(5)?;
        if object_type == 31
        {
            Ok(32 + reader.u8(6)?)
        }
        else
        {
            Ok(object_type)
        }
    }

    /// Reads a frequency index, or an explicit 24-bit frequency after index 15
    fn read_frequency(reader: &mut BitReader, problems: &mut Vec<String>) -> Result<Option<u32>>
    {
        let index = reader.u8(4)?;
        if index == 15
        {
            return Ok(Some(reader.u32(24)?));
        }
        let frequency = SAMPLING_FREQUENCIES.get(usize::from(index)).copied();
        if frequency.is_none() == true
        {
            problems.push(format!("sampling frequency index {} is reserved", index));
        }
        Ok(frequency)
    }
}

/// Returns the name of an MPEG-4 audio object type
fn audio_object_type_name(object_type: u8) -> &'static str
{
    match object_type
    {
        | 1 => "AAC Main",
        | 2 => "AAC LC",
        | 3 => "AAC SSR",
        | 4 => "AAC LTP",
        | 5 => "SBR (HE-AAC)",
        | 6 => "AAC Scalable",
        | 17 => "ER AAC LC",
        | 23 => "ER AAC LD",
        | 29 => "PS (HE-AAC v2)",
        | 32 => "Layer-1",
        | 33 => "Layer-2",
        | 34 => "Layer-3",
        | 39 => "ER AAC ELD",
        | 42 => "USAC (xHE-AAC)",
        | _ => "other"
    }
}

/// Returns the name of an objectTypeIndication of the MP4 registration authority
fn object_type_indication_name(indication: u8) -> &'static str
{
    match indication
    {
        | 0x20 => "MPEG-4 Visual",
        | 0x21 => "AVC",
        | 0x23 => "HEVC",
        | 0x40 => "MPEG-4 Audio",
        | 0x60..=0x65 => "MPEG-2 Visual",
        | 0x66 => "MPEG-2 AAC Main",
        | 0x67 => "MPEG-2 AAC LC",
        | 0x68 => "MPEG-2 AAC SSR",
        | 0x69 => "MPEG-2 Audio",
        | 0x6A => "MPEG-1 Visual",
        | 0x6B => "MPEG-1 Audio",
        | 0x6C => "JPEG",
        | 0xA5 => "AC-3",
        | 0xA6 => "E-AC-3",
        | 0xA9 => "DTS",
        | 0xAD => "Opus",
        | _ => "other"
    }
}

/// Contents of one descriptor, by tag
#[derive(Debug, Clone)]
pub enum DescriptorBody
{
    ElementaryStream
    {
        es_id:           u16,
        stream_priority: u8,
        depends_on:      Option<u16>,
        url:             Option<String>,
        ocr_es_id:       Option<u16>,
        children:        Vec<Descriptor>
    },
    DecoderConfig
    {
        object_type: u8,
        stream_type: u8,
        up_stream:   bool,
        buffer_size: u32,
        max_bitrate: u32,
        avg_bitrate: u32,
        children:    Vec<Descriptor>
    },
    DecoderSpecificInfo
    {
        len:          usize,
        /// Decoded for MPEG-4 and MPEG-2 AAC audio
        audio_config: Option<AudioSpecificConfig>
    },
    SyncLayerConfig
    {
        predefined: u8
    },
    /// A descriptor this decoder does not interpret
    Other
    {
        len: usize
    }
}

/// One MPEG-4 Systems descriptor: a tag, an expandable size and a body
#[derive(Debug, Clone)]
pub struct Descriptor
{
    pub tag:  u8,
    pub body: DescriptorBody
}

/// Reads the descriptors that fill `data` at nesting `depth`; `object_type` selects how decoder specific information is
/// decoded
fn read_descriptors(data: &[u8], depth: usize, object_type: Option<u8>, problems: &mut Vec<String>) -> Result<Vec<Descriptor>>
{
    if depth > MAX_DESCRIPTOR_DEPTH
    {
        return Err(anyhow!("descriptors are nested deeper than {} levels", MAX_DESCRIPTOR_DEPTH));
    }
    let mut reader = ByteReader::new(data);
    let mut descriptors = Vec::new();
    // Reading a tag fails only at the end of the data
    while let Ok(tag) = reader.u8()
    {
        descriptors.push(read_descriptor(&mut reader, tag, depth, object_type, problems)?);
    }
    Ok(descriptors)
}

/// Reads the size and body of a descriptor with `tag` from `reader`
fn read_descriptor(reader: &mut ByteReader, tag: u8, depth: usize, object_type: Option<u8>, problems: &mut Vec<String>) -> Result<Descriptor>
{
    // The size is coded in up to four bytes of seven bits each; the top bit announces another byte
    let mut size = 0usize;
    for index in 0..4
    {
        let byte = reader.u8()?;
        size = (size << 7) | usize::from(byte & 0x7F);
        if byte & 0x80 == 0
        {
            break;
        }
        if index == 3
        {
            return Err(anyhow!("descriptor 0x{:02X} size uses more than four bytes", tag));
        }
    }
    let body_bytes = reader.bytes(size).map_err(|_| anyhow!("descriptor 0x{:02X} declares {} bytes, but only {} remain", tag, size, reader.remaining()))?;
    let mut body = ByteReader::new(body_bytes);

    let decoded = match tag
    {
        | ES_DESCRIPTOR_TAG =>
        {
            let es_id = u16::from_be_bytes(body.array()?);
            let flags = body.u8()?;
            let depends_on = if flags & 0x80 != 0
            {
                Some(u16::from_be_bytes(body.array()?))
            }
            else
            {
                None
            };
            let url = if flags & 0x40 != 0
            {
                let len = usize::from(body.u8()?);
                Some(String::from_utf8_lossy(body.bytes(len)?).into_owned())
            }
            else
            {
                None
            };
            let ocr_es_id = if flags & 0x20 != 0
            {
                Some(u16::from_be_bytes(body.array()?))
            }
            else
            {
                None
            };
            let children = read_descriptors(body.rest(), depth + 1, object_type, problems)?;
            DescriptorBody::ElementaryStream { es_id, stream_priority: flags & 0x1F, depends_on, url, ocr_es_id, children }
        }
        | DECODER_CONFIG_TAG =>
        {
            let object_type = body.u8()?;
            let stream_byte = body.u8()?;
            let buffer_size = body.u24()?;
            let max_bitrate = body.u32()?;
            let avg_bitrate = body.u32()?;
            let children = read_descriptors(body.rest(), depth + 1, Some(object_type), problems)?;
            DescriptorBody::DecoderConfig {
                object_type,
                stream_type: stream_byte >> 2,
                up_stream: stream_byte & 0x02 != 0,
                buffer_size,
                max_bitrate,
                avg_bitrate,
                children
            }
        }
        | DECODER_SPECIFIC_INFO_TAG =>
        {
            let audio_config = if matches!(object_type, Some(0x40 | 0x66 | 0x67 | 0x68))
            {
                Some(AudioSpecificConfig::parse(body_bytes, problems)?)
            }
            else
            {
                None
            };
            DescriptorBody::DecoderSpecificInfo { len: size, audio_config }
        }
        | SL_CONFIG_TAG =>
        {
            let predefined = body.u8()?;
            if predefined != 2
            {
                problems.push(format!("SL config predefined value {} is not the value 2 that MP4 files require", predefined));
            }
            DescriptorBody::SyncLayerConfig { predefined }
        }
        | _ => DescriptorBody::Other { len: size }
    };
    Ok(Descriptor { tag, body: decoded })
}

/// Elementary Stream Descriptor Box (esds): an ES_Descriptor with the decoder configuration
#[derive(Debug, Clone)]
pub struct ElementaryStreamDescriptorBox
{
    pub version:     u8,
    pub descriptors: Vec<Descriptor>
}

impl ElementaryStreamDescriptorBox
{
    /// Parse esds (Elementary Stream Descriptor) box
    ///
    /// The descriptor tree is decoded up to a fixed nesting depth; every descriptor must fit in its parent. A first
    /// descriptor that is not an ES_Descriptor, or more than one descriptor, is recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if a descriptor is truncated or too deeply nested, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "esds", &[0])?.version;
        let descriptors = read_descriptors(reader.rest(), 1, None, problems)?;
        if descriptors.first().is_none_or(|descriptor| descriptor.tag != ES_DESCRIPTOR_TAG) || descriptors.len() > 1
        {
            problems.push("esds must hold exactly one ES_Descriptor".to_string());
        }
        Ok(ElementaryStreamDescriptorBox { version, descriptors })
    }
}

/// Writes `descriptors` one per line, children indented below their parent
fn write_descriptors(f: &mut fmt::Formatter<'_>, descriptors: &[Descriptor], indent: usize) -> fmt::Result
{
    let pad = "  ".repeat(indent);
    for descriptor in descriptors
    {
        match &descriptor.body
        {
            | DescriptorBody::ElementaryStream { es_id, stream_priority, depends_on, url, ocr_es_id, children } =>
            {
                write!(f, "{}ES Descriptor: ES ID {}, priority {}", pad, es_id, stream_priority)?;
                if let Some(id) = depends_on
                {
                    write!(f, ", depends on ES {}", id)?;
                }
                if let Some(url) = url
                {
                    write!(f, ", URL \"{}\"", Printable(url))?;
                }
                if let Some(id) = ocr_es_id
                {
                    write!(f, ", OCR ES {}", id)?;
                }
                writeln!(f)?;
                write_descriptors(f, children, indent + 1)?;
            }
            | DescriptorBody::DecoderConfig { object_type, stream_type, up_stream, buffer_size, max_bitrate, avg_bitrate, children } =>
            {
                writeln!(
                    f,
                    "{}Decoder Config: object type 0x{:02X} ({}), stream type {}{}",
                    pad,
                    object_type,
                    object_type_indication_name(*object_type),
                    stream_type,
                    if *up_stream == true
                    {
                        ", upstream"
                    }
                    else
                    {
                        ""
                    }
                )?;
                writeln!(f, "{}  Buffer Size: {} bytes, Max Bit Rate: {} bits/s, Average Bit Rate: {} bits/s", pad, buffer_size, max_bitrate, avg_bitrate)?;
                write_descriptors(f, children, indent + 1)?;
            }
            | DescriptorBody::DecoderSpecificInfo { len, audio_config } =>
            {
                writeln!(f, "{}Decoder Specific Info: {} bytes", pad, len)?;
                if let Some(config) = audio_config
                {
                    writeln!(f, "{}  Audio Object Type: {} ({})", pad, config.object_type, audio_object_type_name(config.object_type))?;
                    let frequency = |frequency: Option<u32>| frequency.map_or_else(|| "reserved".to_string(), |hz| format!("{} Hz", hz));
                    writeln!(f, "{}  Sampling Frequency: {}", pad, frequency(config.sampling_frequency))?;
                    writeln!(f, "{}  Channel Configuration: {}", pad, config.channel_configuration)?;
                    if let Some((output_frequency, core_type)) = config.extension
                    {
                        writeln!(
                            f,
                            "{}  Extension: output {}, core object type {} ({})",
                            pad,
                            frequency(output_frequency),
                            core_type,
                            audio_object_type_name(core_type)
                        )?;
                    }
                }
            }
            | DescriptorBody::SyncLayerConfig { predefined } => writeln!(f, "{}SL Config: predefined {}", pad, predefined)?,
            | DescriptorBody::Other { len } => writeln!(f, "{}Descriptor 0x{:02X}: {} bytes (not decoded)", pad, descriptor.tag, len)?
        }
    }
    Ok(())
}

impl fmt::Display for ElementaryStreamDescriptorBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        write_descriptors(f, &self.descriptors, 0)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    /// Builds a descriptor with a one-byte size
    fn descriptor(tag: u8, body: &[u8]) -> Vec<u8>
    {
        [&[tag, body.len() as u8][..], body].concat()
    }

    /// Builds an esds payload of version 0 around `descriptors`
    fn esds(descriptors: &[u8]) -> Vec<u8>
    {
        [&[0, 0, 0, 0][..], descriptors].concat()
    }

    /// ES_Descriptor body with every optional field: depends on ES 2, URL "abc", OCR ES 4, priority 3
    const ES_FIELDS: [u8; 11] = [0, 1, 0xE3, 0, 2, 3, b'a', b'b', b'c', 0, 4];

    /// DecoderConfigDescriptor body without children: upstream MPEG-4 Audio, 256-byte buffer, 128 kbit/s
    const DECODER_CONFIG_FIELDS: [u8; 13] = [0x40, 0x17, 0, 1, 0, 0, 1, 0xF4, 0, 0, 1, 0xF4, 0];

    /// Parses an esds payload with `descriptors` and returns the error message
    fn esds_error(descriptors: &[u8]) -> String
    {
        ElementaryStreamDescriptorBox::parse(&esds(descriptors), &mut Vec::new()).unwrap_err().to_string()
    }

    /// Parses an AudioSpecificConfig and returns the error message
    fn audio_config_error(data: &[u8]) -> String
    {
        AudioSpecificConfig::parse(data, &mut Vec::new()).unwrap_err().to_string()
    }

    /// Builds an esds payload for AAC LC, 44.1 kHz stereo, with the given size encoding of the ES_Descriptor
    fn aac_esds(long_sizes: bool) -> Vec<u8>
    {
        let size = |len: usize| {
            if long_sizes == true
            {
                vec![0x80, 0x80, 0x80, len as u8]
            }
            else
            {
                vec![len as u8]
            }
        };
        let dsi = [&[0x05][..], &size(2), &[0x12, 0x10]].concat();
        let config = [&[0x40, 0x15, 0, 0, 0, 0, 1, 0xF4, 0, 0, 1, 0xF4, 0][..], &dsi].concat();
        let decoder_config = [&[0x04][..], &size(config.len()), &config].concat();
        let sl_config = [&[0x06][..], &size(1), &[0x02]].concat();
        let es_body = [&[0, 1, 0][..], &decoder_config, &sl_config].concat();
        [&[0, 0, 0, 0, 0x03][..], &size(es_body.len()), &es_body].concat()
    }

    #[test]
    fn test_aac_descriptor_tree()
    {
        for long_sizes in [false, true]
        {
            let mut problems = Vec::new();
            let esds = ElementaryStreamDescriptorBox::parse(&aac_esds(long_sizes), &mut problems).unwrap();
            let text = esds.to_string();
            assert!(text.contains("ES Descriptor: ES ID 1, priority 0\n  Decoder Config: object type 0x40 (MPEG-4 Audio), stream type 5"), "{}", text);
            assert!(text.contains("Audio Object Type: 2 (AAC LC)\n      Sampling Frequency: 44100 Hz\n      Channel Configuration: 2"), "{}", text);
            assert!(text.contains("  SL Config: predefined 2"));
            assert!(problems.is_empty(), "{:?}", problems);
        }
    }

    #[test]
    fn test_he_aac_extension_and_explicit_frequency()
    {
        // Object type 5, frequency index 6 (24 kHz), stereo, output index 3 (48 kHz), core type 2
        let config = AudioSpecificConfig::parse(&[0x2B, 0x11, 0x88, 0x00], &mut Vec::new()).unwrap();
        assert_eq!(config, AudioSpecificConfig {
            object_type:           5,
            sampling_frequency:    Some(24000),
            channel_configuration: 2,
            extension:             Some((Some(48000), 2))
        });
        // Escaped object type 42 and an explicit 24-bit frequency of 32000 Hz
        let usac = AudioSpecificConfig::parse(&[0xF9, 0x5E, 0x00, 0xFA, 0x00, 0x20], &mut Vec::new()).unwrap();
        assert_eq!((usac.object_type, usac.sampling_frequency, usac.channel_configuration), (42, Some(32000), 1));
    }

    #[test]
    fn test_malformed_descriptors()
    {
        let mut problems = Vec::new();
        let good = aac_esds(false);
        assert!(ElementaryStreamDescriptorBox::parse(&good[..good.len() - 1], &mut problems).is_err());
        assert!(ElementaryStreamDescriptorBox::parse(&[0, 0, 0, 0, 0x03, 0x80, 0x80, 0x80, 0x80, 0], &mut problems).is_err());

        // Descriptors nested beyond the depth limit
        let mut nested = vec![0x10, 0];
        for _ in 0..MAX_DESCRIPTOR_DEPTH + 1
        {
            nested = [&[0x03, (nested.len() + 3) as u8, 0, 1, 0][..], &nested].concat();
        }
        assert!(ElementaryStreamDescriptorBox::parse(&[&[0, 0, 0, 0][..], &nested].concat(), &mut problems).is_err());

        ElementaryStreamDescriptorBox::parse(&[0, 0, 0, 0, 0x10, 1, 0], &mut problems).unwrap();
        assert_eq!(problems, ["esds must hold exactly one ES_Descriptor"]);
    }

    #[test]
    fn test_display_of_every_descriptor_kind()
    {
        let audio = [&DECODER_CONFIG_FIELDS[..], &descriptor(0x05, &[0x2B, 0x16, 0x88])].concat();
        let visual = [&[0x20, 0x11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..], &descriptor(0x05, &[1, 2])].concat();
        let children = [descriptor(0x04, &audio), descriptor(0x04, &visual), descriptor(0x06, &[1]), descriptor(0x10, &[0, 0])].concat();
        let mut problems = Vec::new();
        let esds = ElementaryStreamDescriptorBox::parse(&esds(&descriptor(0x03, &[&ES_FIELDS[..], &children].concat())), &mut problems).unwrap();
        assert_eq!(problems, ["sampling frequency index 13 is reserved", "SL config predefined value 1 is not the value 2 that MP4 files require"]);
        assert_eq!(
            display_with_failures(&esds),
            "Version: 0\nES Descriptor: ES ID 1, priority 3, depends on ES 2, URL \"abc\", OCR ES 4\n\
             \x20 Decoder Config: object type 0x40 (MPEG-4 Audio), stream type 5, upstream\n\
             \x20   Buffer Size: 256 bytes, Max Bit Rate: 128000 bits/s, Average Bit Rate: 128000 bits/s\n\
             \x20   Decoder Specific Info: 3 bytes\n      Audio Object Type: 5 (SBR (HE-AAC))\n      Sampling Frequency: 24000 Hz\n\
             \x20     Channel Configuration: 2\n      Extension: output reserved, core object type 2 (AAC LC)\n\
             \x20 Decoder Config: object type 0x20 (MPEG-4 Visual), stream type 4\n\
             \x20   Buffer Size: 0 bytes, Max Bit Rate: 0 bits/s, Average Bit Rate: 0 bits/s\n    Decoder Specific Info: 2 bytes\n\
             \x20 SL Config: predefined 1\n  Descriptor 0x10: 2 bytes (not decoded)\n"
        );
    }

    #[test]
    fn test_truncated_esds_is_an_error()
    {
        let payload = aac_esds(false);
        // A payload that ends after the FullBox header holds no descriptors, which is a problem, not an error
        for len in (0..payload.len()).filter(|len| *len != 4)
        {
            assert!(ElementaryStreamDescriptorBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{}", len);
        }
        assert_eq!(esds_error(&[0x03]), "Need 1 bytes at offset 1, only 0 remain");
        assert_eq!(esds_error(&[0x03, 2, 0]), "descriptor 0x03 declares 2 bytes, but only 1 remain");
    }

    #[test]
    fn test_truncated_descriptor_fields_are_errors()
    {
        for len in 0..ES_FIELDS.len()
        {
            assert!(esds_error(&descriptor(0x03, &ES_FIELDS[..len])).starts_with("Need "), "{}", len);
        }
        for len in 0..DECODER_CONFIG_FIELDS.len()
        {
            assert!(esds_error(&descriptor(0x04, &DECODER_CONFIG_FIELDS[..len])).starts_with("Need "), "{}", len);
        }
        assert_eq!(esds_error(&descriptor(0x06, &[])), "Need 1 bytes at offset 0, only 0 remain");
        let empty_audio_config = [&DECODER_CONFIG_FIELDS[..], &descriptor(0x05, &[])].concat();
        assert_eq!(esds_error(&descriptor(0x04, &empty_audio_config)), "5-bit field needs more bits than the 0 that remain");
    }

    #[test]
    fn test_truncated_audio_specific_config_is_an_error()
    {
        // Object type, escaped object type, frequency index, explicit frequency, channel configuration
        assert_eq!(audio_config_error(&[]), "5-bit field needs more bits than the 0 that remain");
        assert_eq!(audio_config_error(&[0xF8]), "6-bit field needs more bits than the 3 that remain");
        assert_eq!(audio_config_error(&[0x10]), "4-bit field needs more bits than the 3 that remain");
        assert_eq!(audio_config_error(&[0x17, 0x80]), "24-bit field needs more bits than the 7 that remain");
        assert_eq!(audio_config_error(&[0xF8, 0x00]), "4-bit field needs more bits than the 1 that remain");
        // The SBR extension: output frequency index, then an escaped core object type
        assert_eq!(audio_config_error(&[0x2B, 0x10]), "4-bit field needs more bits than the 3 that remain");
        assert_eq!(audio_config_error(&[0x2B, 0x11, 0xFC]), "6-bit field needs more bits than the 2 that remain");
    }

    #[test]
    fn test_reserved_frequency_index_is_a_problem()
    {
        let mut problems = Vec::new();
        let config = AudioSpecificConfig::parse(&[0x16, 0x90], &mut problems).unwrap();
        assert_eq!((config.object_type, config.sampling_frequency, config.channel_configuration), (2, None, 2));
        assert_eq!(problems, ["sampling frequency index 13 is reserved"]);
    }

    #[test]
    fn test_more_than_one_descriptor_is_a_problem()
    {
        let es = descriptor(0x03, &[0, 1, 0]);
        let mut problems = Vec::new();
        let esds = ElementaryStreamDescriptorBox::parse(&esds(&[es.clone(), es].concat()), &mut problems).unwrap();
        assert_eq!(esds.descriptors.len(), 2);
        assert_eq!(problems, ["esds must hold exactly one ES_Descriptor"]);
    }

    #[test]
    fn test_object_type_names()
    {
        let names: Vec<&str> = (0..=u8::MAX).map(audio_object_type_name).collect();
        assert_eq!((names[0], names[1], names[2], names[5], names[29]), ("other", "AAC Main", "AAC LC", "SBR (HE-AAC)", "PS (HE-AAC v2)"));
        assert_eq!((names[31], names[32], names[42], names[255]), ("other", "Layer-1", "USAC (xHE-AAC)", "other"));
        assert_eq!(names.iter().filter(|name| **name != "other").count(), 14);

        let indications: Vec<&str> = (0..=u8::MAX).map(object_type_indication_name).collect();
        assert_eq!((indications[0x20], indications[0x40], indications[0x60], indications[0x65]), ("MPEG-4 Visual", "MPEG-4 Audio", "MPEG-2 Visual", "MPEG-2 Visual"));
        assert_eq!((indications[0x6C], indications[0xAD], indications[0], indications[0xFF]), ("JPEG", "Opus", "other", "other"));
        assert_eq!(indications.iter().filter(|name| **name != "other").count(), 21);
    }
}
