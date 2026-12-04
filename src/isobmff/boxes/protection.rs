use std::fmt;

use crate::{
    Result,
    byte_reader::ByteReader,
    isobmff::{
        fields::{FullBoxHeader, format_uuid, read_null_terminated},
        fourcc::FourCc,
        table::check_no_trailing_bytes
    },
    printable::Printable
};

/// Returns the name of a protection scheme type
fn scheme_name(scheme: &FourCc) -> &'static str
{
    match scheme.as_bytes()
    {
        | b"cenc" => "Common Encryption, AES-CTR full sample",
        | b"cbc1" => "Common Encryption, AES-CBC full sample",
        | b"cens" => "Common Encryption, AES-CTR subsample pattern",
        | b"cbcs" => "Common Encryption, AES-CBC subsample pattern",
        | _ => "other"
    }
}

/// Returns the DRM system of a well-known protection system ID
fn system_name(system_id: &[u8; 16]) -> &'static str
{
    match format_uuid(system_id).as_str()
    {
        | "edef8ba9-79d6-4ace-a3c8-27dcd51d21ed" => "Widevine",
        | "9a04f079-9840-4286-ab92-e65be0885f95" => "PlayReady",
        | "94ce86fb-07ff-4f43-adb8-93d2fa968ca2" => "FairPlay",
        | "1077efec-c0b2-4d02-ace3-3c1e52e2fb4b" => "W3C Common PSSH (Clear Key)",
        | "5e629af5-38da-4063-8977-97ffbd9902d4" => "Marlin",
        | _ => "unknown system"
    }
}

/// Original Format Box (frma): the format code of a sample entry before it was protected or transformed
#[derive(Debug, Clone)]
pub struct OriginalFormatBox
{
    pub data_format: FourCc
}

impl OriginalFormatBox
{
    /// Parse frma (Original Format) box; bytes after the format code are recorded in `problems`
    ///
    /// # Errors
    ///
    /// Returns an error if the format code is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let frma = OriginalFormatBox { data_format: FourCc(reader.array()?) };
        check_no_trailing_bytes(&reader, problems);
        Ok(frma)
    }
}

impl fmt::Display for OriginalFormatBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Original Format: '{}'", self.data_format)
    }
}

/// Scheme Type Box (schm): the protection or restriction scheme of a sample entry
#[derive(Debug, Clone)]
pub struct SchemeTypeBox
{
    pub version:        u8,
    pub flags:          u32,
    pub scheme_type:    FourCc,
    /// Major version in the upper 16 bits, minor version in the lower 16 bits
    pub scheme_version: u32,
    pub scheme_uri:     Option<String>
}

impl SchemeTypeBox
{
    /// Parse schm (Scheme Type) box; a scheme URI follows when flag 0x000001 is set
    ///
    /// Undefined flags, an unterminated URI and bytes after the fields are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the fixed fields are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let FullBoxHeader { version, flags } = FullBoxHeader::read(&mut reader, "schm", &[0])?;
        let scheme_type = FourCc(reader.array()?);
        let scheme_version = reader.u32()?;
        let scheme_uri = if flags & 1 != 0
        {
            let (uri, rest) = read_null_terminated(reader.rest(), "scheme URI", problems);
            if rest.is_empty() == false
            {
                problems.push(format!("{} bytes follow the scheme URI", rest.len()));
            }
            Some(uri)
        }
        else
        {
            check_no_trailing_bytes(&reader, problems);
            None
        };
        if flags & !1 != 0
        {
            problems.push(format!("undefined schm flags 0x{:06X} are set", flags & !1));
        }
        Ok(SchemeTypeBox { version, flags, scheme_type, scheme_version, scheme_uri })
    }
}

impl fmt::Display for SchemeTypeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "Scheme Type: '{}' ({})", self.scheme_type, scheme_name(&self.scheme_type))?;
        writeln!(f, "Scheme Version: {}.{} (0x{:08X})", self.scheme_version >> 16, self.scheme_version & 0xFFFF, self.scheme_version)?;
        if let Some(uri) = &self.scheme_uri
        {
            writeln!(f, "Scheme URI: \"{}\"", Printable(uri))?;
        }
        Ok(())
    }
}

/// Track Encryption Box (tenc): the default encryption parameters of a protected track
#[derive(Debug, Clone)]
pub struct TrackEncryptionBox
{
    pub version:            u8,
    /// Pattern of encrypted and skipped 16-byte blocks (version 1, pattern schemes)
    pub pattern:            Option<(u8, u8)>,
    pub is_protected:       u8,
    /// Size of the initialization vector of each sample: 0, 8 or 16 bytes
    pub per_sample_iv_size: u8,
    pub key_id:             [u8; 16],
    /// IV shared by all samples, when samples carry none
    pub constant_iv:        Vec<u8>
}

impl TrackEncryptionBox
{
    /// Parse tenc (Track Encryption) box
    ///
    /// A protection flag other than 0 or 1, IV sizes other than 8 or 16 bytes and bytes after the fields are recorded in
    /// `problems`. A constant IV follows only for protected tracks whose samples carry no IV.
    ///
    /// # Errors
    ///
    /// Returns an error if the fields or the constant IV are truncated, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "tenc", &[0, 1])?.version;
        reader.skip(1)?; // reserved
        let pattern_byte = reader.u8()?;
        let pattern = if version == 1
        {
            Some((pattern_byte >> 4, pattern_byte & 0x0F))
        }
        else
        {
            None
        };
        let is_protected = reader.u8()?;
        let per_sample_iv_size = reader.u8()?;
        let key_id = reader.array()?;
        let constant_iv = if is_protected == 1 && per_sample_iv_size == 0
        {
            let len = usize::from(reader.u8()?);
            if matches!(len, 8 | 16) == false
            {
                problems.push(format!("constant IV size {} is invalid; 8 or 16 bytes are allowed", len));
            }
            reader.bytes(len)?.to_vec()
        }
        else
        {
            Vec::new()
        };
        check_no_trailing_bytes(&reader, problems);
        if is_protected > 1
        {
            problems.push(format!("protection flag {} is invalid; 0 or 1 are allowed", is_protected));
        }
        if matches!(per_sample_iv_size, 0 | 8 | 16) == false
        {
            problems.push(format!("per-sample IV size {} is invalid; 0, 8 or 16 bytes are allowed", per_sample_iv_size));
        }
        Ok(TrackEncryptionBox { version, pattern, is_protected, per_sample_iv_size, key_id, constant_iv })
    }
}

impl fmt::Display for TrackEncryptionBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        if let Some((crypt, skip)) = self.pattern
        {
            writeln!(f, "Pattern: {} encrypted, {} skipped blocks", crypt, skip)?;
        }
        writeln!(f, "Protected: {}", self.is_protected == 1)?;
        writeln!(f, "Per-Sample IV Size: {} bytes", self.per_sample_iv_size)?;
        writeln!(f, "Key ID: {}", format_uuid(&self.key_id))?;
        if self.constant_iv.is_empty() == false
        {
            let hex: String = self.constant_iv.iter().map(|byte| format!("{:02X}", byte)).collect();
            writeln!(f, "Constant IV: {}", hex)?;
        }
        Ok(())
    }
}

/// Protection System Specific Header Box (pssh): data for one DRM system
#[derive(Debug, Clone)]
pub struct ProtectionSystemHeaderBox
{
    pub version:   u8,
    pub system_id: [u8; 16],
    /// Key IDs the data applies to (version 1)
    pub key_ids:   Vec<[u8; 16]>,
    pub data_len:  usize
}

impl ProtectionSystemHeaderBox
{
    /// Parse pssh (Protection System Specific Header) box; the system-specific data is not interpreted
    ///
    /// Bytes after the data are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the key IDs or the declared data do not fit in the payload, or an unsupported-version error
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let version = FullBoxHeader::read(&mut reader, "pssh", &[0, 1])?.version;
        let system_id = reader.array()?;
        let key_ids = if version == 1
        {
            let count = reader.u32()?;
            reader.records(count, 16)?.map(|mut record| record.array()).collect()
        }
        else
        {
            Vec::new()
        };
        let data_len = reader.u32()? as usize;
        reader.skip(data_len)?;
        check_no_trailing_bytes(&reader, problems);
        Ok(ProtectionSystemHeaderBox { version, system_id, key_ids, data_len })
    }
}

impl fmt::Display for ProtectionSystemHeaderBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Version: {}", self.version)?;
        writeln!(f, "System ID: {} ({})", format_uuid(&self.system_id), system_name(&self.system_id))?;
        for key_id in &self.key_ids
        {
            writeln!(f, "Key ID: {}", format_uuid(key_id))?;
        }
        writeln!(f, "Data: {} bytes", self.data_len)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::{diagnostic::Unsupported, test_fixtures::display_with_failures};

    const KEY_ID: [u8; 16] = [0x10, 0x77, 0xEF, 0xEC, 0xC0, 0xB2, 0x4D, 0x02, 0xAC, 0xE3, 0x3C, 0x1E, 0x52, 0xE2, 0xFB, 0x4B];

    #[test]
    fn test_frma_and_schm()
    {
        let mut problems = Vec::new();
        assert_eq!(OriginalFormatBox::parse(b"avc1", &mut problems).unwrap().data_format, b"avc1");
        let schm = SchemeTypeBox::parse(&[&[0, 0, 0, 0][..], b"cenc", &[0, 1, 0, 0]].concat(), &mut problems).unwrap();
        assert!(schm.to_string().contains("Scheme Type: 'cenc' (Common Encryption, AES-CTR full sample)\nScheme Version: 1.0"), "{}", schm);
        let with_uri = SchemeTypeBox::parse(&[&[0, 0, 0, 1][..], b"cbcs", &[0, 1, 0, 0], b"urn:x\0"].concat(), &mut problems).unwrap();
        assert_eq!(with_uri.scheme_uri.as_deref(), Some("urn:x"));
        assert!(problems.is_empty());

        SchemeTypeBox::parse(&[&[0, 0, 0, 2][..], b"cenc", &[0, 1, 0, 0, 9]].concat(), &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry", "undefined schm flags 0x000002 are set"]);
        assert!(OriginalFormatBox::parse(b"av", &mut Vec::new()).is_err());
    }

    #[test]
    fn test_tenc_versions_and_constant_iv()
    {
        let mut problems = Vec::new();
        let cenc = TrackEncryptionBox::parse(&[&[0, 0, 0, 0, 0, 0, 1, 8][..], &KEY_ID].concat(), &mut problems).unwrap();
        assert_eq!((cenc.pattern, cenc.is_protected, cenc.per_sample_iv_size, cenc.key_id), (None, 1, 8, KEY_ID));
        assert!(cenc.to_string().contains("Key ID: 1077efec-c0b2-4d02-ace3-3c1e52e2fb4b"));

        let cbcs = TrackEncryptionBox::parse(&[&[1, 0, 0, 0, 0, 0x19, 1, 0][..], &KEY_ID, &[16], &[0xAB; 16]].concat(), &mut problems).unwrap();
        assert_eq!((cbcs.pattern, cbcs.constant_iv.len()), (Some((1, 9)), 16));
        assert!(problems.is_empty());

        TrackEncryptionBox::parse(&[&[0, 0, 0, 0, 0, 0, 2, 4][..], &KEY_ID].concat(), &mut problems).unwrap();
        assert_eq!(problems.len(), 2, "{:?}", problems);
        assert!(TrackEncryptionBox::parse(&[&[1, 0, 0, 0, 0, 0x19, 1, 0][..], &KEY_ID, &[16], &[0xAB; 15]].concat(), &mut Vec::new()).is_err());
        assert!(TrackEncryptionBox::parse(&[2; 24], &mut Vec::new()).unwrap_err().is::<Unsupported>());
    }

    #[test]
    fn test_pssh_versions()
    {
        let mut problems = Vec::new();
        let v0 = ProtectionSystemHeaderBox::parse(&[&[0, 0, 0, 0][..], &KEY_ID, &[0, 0, 0, 2, 1, 2]].concat(), &mut problems).unwrap();
        assert!(v0.to_string().contains("(W3C Common PSSH (Clear Key))\nData: 2 bytes"), "{}", v0);

        let v1 = ProtectionSystemHeaderBox::parse(&[&[1, 0, 0, 0][..], &KEY_ID, &[0, 0, 0, 1], &KEY_ID, &[0, 0, 0, 0]].concat(), &mut problems).unwrap();
        assert_eq!(v1.key_ids, [KEY_ID]);
        assert!(problems.is_empty());

        assert!(ProtectionSystemHeaderBox::parse(&[&[1, 0, 0, 0][..], &KEY_ID, &[0xFF, 0xFF, 0xFF, 0xFF]].concat(), &mut Vec::new()).is_err());
        assert!(ProtectionSystemHeaderBox::parse(&[&[0, 0, 0, 0][..], &KEY_ID, &[0, 0, 0, 3, 1]].concat(), &mut Vec::new()).is_err());
    }

    #[test]
    fn test_scheme_and_system_names()
    {
        let schemes = [(b"cenc", "Common Encryption, AES-CTR full sample"), (b"cbc1", "Common Encryption, AES-CBC full sample")];
        let patterns = [(b"cens", "Common Encryption, AES-CTR subsample pattern"), (b"cbcs", "Common Encryption, AES-CBC subsample pattern")];
        for (code, name) in schemes.into_iter().chain(patterns).chain([(b"zzzz", "other")])
        {
            assert_eq!(scheme_name(&FourCc(*code)), name);
        }
        let systems = [
            ("edef8ba979d64acea3c827dcd51d21ed", "Widevine"),
            ("9a04f07998404286ab92e65be0885f95", "PlayReady"),
            ("94ce86fb07ff4f43adb893d2fa968ca2", "FairPlay"),
            ("1077efecc0b24d02ace33c1e52e2fb4b", "W3C Common PSSH (Clear Key)"),
            ("5e629af538da4063897797ffbd9902d4", "Marlin"),
            ("00000000000000000000000000000000", "unknown system")
        ];
        for (hex, name) in systems
        {
            let id: Vec<u8> = (0..32).step_by(2).map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap()).collect();
            assert_eq!(system_name(&id.try_into().unwrap()), name);
        }
    }

    #[test]
    fn test_schm_truncated_fields_are_errors()
    {
        let payload = [&[0, 0, 0, 1][..], b"cenc", &[0, 1, 0, 0]].concat();
        for len in 0..payload.len()
        {
            assert!(SchemeTypeBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_schm_bytes_after_uri_are_problems()
    {
        let mut problems = Vec::new();
        let schm = SchemeTypeBox::parse(&[&[0, 0, 0, 1][..], b"cbcs", &[0, 2, 0, 1], b"urn:x\0ab"].concat(), &mut problems).unwrap();
        assert_eq!(problems, ["2 bytes follow the scheme URI"]);
        assert_eq!(
            display_with_failures(&schm),
            "Version: 0\nScheme Type: 'cbcs' (Common Encryption, AES-CBC subsample pattern)\nScheme Version: 2.1 (0x00020001)\nScheme URI: \"urn:x\"\n"
        );
    }

    #[test]
    fn test_frma_display()
    {
        assert_eq!(display_with_failures(&OriginalFormatBox::parse(b"mp4a", &mut Vec::new()).unwrap()), "Original Format: 'mp4a'\n");
    }

    #[test]
    fn test_tenc_truncated_fields_are_errors()
    {
        let payload = [&[1, 0, 0, 0, 0, 0x19, 1, 0][..], &KEY_ID, &[8], &[0xAB; 8]].concat();
        for len in 0..payload.len()
        {
            assert!(TrackEncryptionBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_tenc_invalid_constant_iv_size_is_problem()
    {
        let mut problems = Vec::new();
        let tenc = TrackEncryptionBox::parse(&[&[0, 0, 0, 0, 0, 0, 1, 0][..], &KEY_ID, &[4, 1, 2, 3, 4]].concat(), &mut problems).unwrap();
        assert_eq!(tenc.constant_iv, [1, 2, 3, 4]);
        assert_eq!(problems, ["constant IV size 4 is invalid; 8 or 16 bytes are allowed"]);
    }

    #[test]
    fn test_tenc_display_with_pattern_and_constant_iv()
    {
        let tenc = TrackEncryptionBox::parse(&[&[1, 0, 0, 0, 0, 0x19, 1, 0][..], &KEY_ID, &[8], &[0xAB; 8]].concat(), &mut Vec::new()).unwrap();
        assert_eq!(
            display_with_failures(&tenc),
            "Version: 1\nPattern: 1 encrypted, 9 skipped blocks\nProtected: true\nPer-Sample IV Size: 0 bytes\nKey ID: \
             1077efec-c0b2-4d02-ace3-3c1e52e2fb4b\nConstant IV: ABABABABABABABAB\n"
        );
    }

    #[test]
    fn test_pssh_truncated_fields_are_errors()
    {
        let payload = [&[1, 0, 0, 0][..], &KEY_ID, &[0, 0, 0, 1], &KEY_ID, &[0, 0, 0, 1, 7]].concat();
        for len in 0..payload.len()
        {
            assert!(ProtectionSystemHeaderBox::parse(&payload[..len], &mut Vec::new()).is_err(), "{} bytes", len);
        }
    }

    #[test]
    fn test_pssh_display_with_key_ids()
    {
        let mut problems = Vec::new();
        let pssh = ProtectionSystemHeaderBox::parse(&[&[1, 0, 0, 0][..], &[0; 16], &[0, 0, 0, 1], &KEY_ID, &[0, 0, 0, 1, 7, 9]].concat(), &mut problems).unwrap();
        assert_eq!(problems, ["1 trailing bytes after the last entry"]);
        assert_eq!(
            display_with_failures(&pssh),
            "Version: 1\nSystem ID: 00000000-0000-0000-0000-000000000000 (unknown system)\nKey ID: 1077efec-c0b2-4d02-ace3-3c1e52e2fb4b\nData: 1 bytes\n"
        );
    }
}
