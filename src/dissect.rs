//! Dissection entry points for files and in-memory sources

use std::{fs::File, io::Write, path::Path};

use anyhow::Context;

use crate::{
    Result,
    cli::DissectOptions,
    diagnostic::{DissectReport, DissectSession},
    dissection::Dissection,
    dissector_builder::DissectorBuilder,
    media_dissector::ReadSeek,
    printable::Printable
};

/// Dissects the file at `path` and writes the sections selected by `options` to `out`
///
/// Returns the diagnostics found, so the caller can report them and choose an exit status.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or if writing fails
pub fn dissect_file(path: &Path, options: &DissectOptions, out: &mut dyn Write) -> Result<DissectReport>
{
    let mut file = File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;

    writeln!(out, "Analyzing file: {}", Printable(&path.display().to_string()))?;
    let dissection = dissect_source(&mut file, options).with_context(|| format!("Failed to dissect {}", path.display()))?;
    dissection.render(options, out)?;
    out.flush()?;
    Ok(dissection.report)
}

/// Detects the format of `source`, unless `options` overrides it, and dissects it without producing output
///
/// `options` also lets dissectors skip reading data that will not be rendered.
///
/// # Errors
///
/// Returns an error if reading the source fails, or if the source does not hold an overridden format
pub fn dissect_source(source: &mut dyn ReadSeek, options: &DissectOptions) -> Result<Dissection>
{
    let dissector = DissectorBuilder::new().build_for_file(source, options.format)?;
    let mut session = DissectSession::default();
    let format = dissector.dissect(source, options, &mut session)?;

    Ok(Dissection { media_type: dissector.media_type(), dissector_name: dissector.name(), format, report: session.report })
}
