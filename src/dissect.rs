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
    let dissector = DissectorBuilder.build_for_file(source, options.format)?;
    let mut session = DissectSession::default();
    let format = dissector.dissect(source, options, &mut session)?;

    Ok(Dissection { media_type: dissector.media_type(), dissector_name: dissector.name(), format, report: session.report })
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use super::*;
    use crate::test_fixtures::{read_with_failures, sample_files, write_with_failures};

    #[test]
    fn test_every_sample_survives_each_failing_read_and_write()
    {
        for bytes in sample_files()
        {
            let dissection = read_with_failures(&bytes, |source| dissect_source(source, &DissectOptions::ALL));
            let output = write_with_failures(|out| dissection.render(&DissectOptions::ALL, out));
            assert!(output.starts_with("Detected format: "));
        }
    }

    #[test]
    fn test_dissect_file_names_the_path_of_a_failure()
    {
        let missing = std::env::temp_dir().join(format!("the-drill-missing-{}.mp4", std::process::id()));
        let error = dissect_file(&missing, &DissectOptions::ALL, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), format!("Failed to open {}", missing.display()));

        let path = std::env::temp_dir().join(format!("the-drill-forced-{}.mp4", std::process::id()));
        std::fs::write(&path, crate::test_fixtures::sample_isobmff_file()).unwrap();
        let options = DissectOptions { format: Some(crate::FormatOverride::Id3v24), ..DissectOptions::ALL };
        let error = dissect_file(&path, &options, &mut Vec::new()).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(error.to_string(), format!("Failed to dissect {}", path.display()));
    }

    #[test]
    fn test_dissect_file_writes_the_path_first_and_returns_the_report()
    {
        let path = std::env::temp_dir().join(format!("the-drill-dissect-{}.mp4", std::process::id()));
        std::fs::write(&path, crate::test_fixtures::sample_isobmff_file()).unwrap();
        let output = write_with_failures(|out| dissect_file(&path, &DissectOptions::ALL, out).map(|report| assert!(report.diagnostics().is_empty())));
        std::fs::remove_file(&path).unwrap();

        assert!(output.starts_with(&format!("Analyzing file: {}\nDetected format: ISOBMFF", path.display())), "{}", output);
    }
}
