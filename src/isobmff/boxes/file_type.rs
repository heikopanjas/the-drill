use std::fmt;

use crate::{Result, byte_reader::ByteReader, isobmff::fourcc::FourCc};

/// File Type Box (ftyp); `styp` uses the same layout
#[derive(Debug, Clone)]
pub struct FileTypeBox
{
    pub major_brand:       FourCc,
    pub minor_version:     u32,
    pub compatible_brands: Vec<FourCc>
}

impl FileTypeBox
{
    /// Parse ftyp (File Type) box
    ///
    /// Trailing bytes that do not form a whole compatible brand are recorded in `problems`.
    ///
    /// # Errors
    ///
    /// Returns an error if the major brand or minor version is truncated
    pub fn parse(data: &[u8], problems: &mut Vec<String>) -> Result<Self>
    {
        let mut reader = ByteReader::new(data);
        let major_brand = FourCc(reader.array()?);
        let minor_version = reader.u32()?;

        let (brands, remainder) = reader.rest().as_chunks::<4>();
        if remainder.is_empty() == false
        {
            problems.push(format!("{} trailing bytes do not form a whole compatible brand", remainder.len()));
        }

        Ok(FileTypeBox { major_brand, minor_version, compatible_brands: brands.iter().map(|&brand| FourCc(brand)).collect() })
    }
}

impl fmt::Display for FileTypeBox
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        writeln!(f, "Major Brand: '{}'", self.major_brand)?;
        writeln!(f, "Minor Version: {}", self.minor_version)?;
        if self.compatible_brands.is_empty() == false
        {
            let brands: Vec<String> = self.compatible_brands.iter().map(|brand| format!("'{}'", brand)).collect();
            writeln!(f, "Compatible Brands: {}", brands.join(", "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::display_with_failures;

    #[test]
    fn test_parse_brands_and_partial_brand()
    {
        let mut problems = Vec::new();
        let ftyp = FileTypeBox::parse(b"isom\0\0\x02\0isomiso2", &mut problems).unwrap();
        assert_eq!((ftyp.major_brand, ftyp.minor_version), (FourCc(*b"isom"), 512));
        assert_eq!(ftyp.compatible_brands, [FourCc(*b"isom"), FourCc(*b"iso2")]);
        assert!(problems.is_empty());

        for extra in 1..4
        {
            let payload = [&b"isom\0\0\0\0isom"[..], &b"abc"[..extra]].concat();
            FileTypeBox::parse(&payload, &mut problems).unwrap();
        }
        assert_eq!(problems.len(), 3);
        for len in 0..8
        {
            assert!(FileTypeBox::parse(&b"isom\0\0\0\0"[..len], &mut Vec::new()).is_err());
        }
    }

    #[test]
    fn test_display_lists_compatible_brands()
    {
        let ftyp = FileTypeBox::parse(b"isom\0\0\x02\0isomiso2", &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&ftyp), "Major Brand: 'isom'\nMinor Version: 512\nCompatible Brands: 'isom', 'iso2'\n");
    }

    #[test]
    fn test_display_without_compatible_brands_omits_line()
    {
        let ftyp = FileTypeBox::parse(b"qt  \0\0\0\x01", &mut Vec::new()).unwrap();
        assert_eq!(display_with_failures(&ftyp), "Major Brand: 'qt  '\nMinor Version: 1\n");
    }
}
