//! Dissection entry points for files and in-memory sources

use std::{fs::File, path::Path};

use anyhow::Context;

use crate::{Result, cli::DissectOptions, dissector_builder::DissectorBuilder, media_dissector::ReadSeek};

/// Detects the format of the file at `path` and prints its dissection
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or if the dissection fails
pub fn dissect_file(path: &Path, options: &DissectOptions) -> Result<()>
{
    let mut file = File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;

    println!("Analyzing file: {}", path.display());
    dissect_source(&mut file, options).with_context(|| format!("Failed to dissect {}", path.display()))
}

/// Detects the format of `source` and prints its dissection
///
/// # Errors
///
/// Returns an error if reading fails, the source is too short for format detection, or the dissection fails
pub fn dissect_source(source: &mut dyn ReadSeek, options: &DissectOptions) -> Result<()>
{
    let dissector = DissectorBuilder::new().build_for_file(source)?;

    println!("Detected format: {} ({})", dissector.media_type(), dissector.name());
    dissector.dissect_with_options(source, options)
}
