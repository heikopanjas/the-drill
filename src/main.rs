// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use std::{
    io::{self, BufWriter, ErrorKind, Write},
    process::ExitCode
};

use clap::Parser;
use owo_colors::{OwoColorize, Stream};
use the_drill::{Cli, ColorChoice, Commands, DissectArgs, DissectOptions, Result, dissect_file, write_completions};

/// Exit status when dissection completed but found malformed structures
const EXIT_MALFORMED: u8 = 2;

fn main() -> ExitCode
{
    let result = match Cli::parse().command
    {
        | Commands::Dissect(args) => dissect(&args),
        | Commands::Completions(args) => write_completions(args.shell, &mut io::stdout().lock()).map(|()| ExitCode::SUCCESS)
    };
    match result
    {
        | Ok(status) => status,
        // A reader that closed the output early, such as `head`, has all the output it wants
        | Err(error) if is_broken_pipe(&error) == true => ExitCode::SUCCESS,
        | Err(error) =>
        {
            let _ = writeln!(io::stderr().lock(), "{} Error: {:?}", "✗".if_supports_color(Stream::Stderr, |text| text.red()), error);
            ExitCode::FAILURE
        }
    }
}

/// Dissects the file named in `args`, writes its diagnostics to standard error and returns the exit status
fn dissect(args: &DissectArgs) -> Result<ExitCode>
{
    match args.color
    {
        | ColorChoice::Always => owo_colors::set_override(true),
        | ColorChoice::Never => owo_colors::set_override(false),
        | ColorChoice::Auto =>
        {}
    }

    let mut out = BufWriter::new(io::stdout().lock());
    let result = dissect_file(&args.file, &DissectOptions::from(args), &mut out);

    // Finish standard output before diagnostics so both streams read in order on a terminal
    let _ = out.flush();
    let report = result?;
    let _ = report.write_to(&mut io::stderr().lock());
    if report.has_malformed() == true
    {
        Ok(ExitCode::from(EXIT_MALFORMED))
    }
    else
    {
        Ok(ExitCode::SUCCESS)
    }
}

/// Returns true if `error` was caused by writing to a closed pipe
fn is_broken_pipe(error: &anyhow::Error) -> bool
{
    error.chain().any(|cause| cause.downcast_ref::<io::Error>().is_some_and(|io_error| io_error.kind() == ErrorKind::BrokenPipe))
}
