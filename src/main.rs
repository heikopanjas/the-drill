// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use std::{
    io::{self, BufWriter, ErrorKind, Write},
    process::ExitCode
};

use clap::Parser;
use owo_colors::{OwoColorize, Stream};
use the_drill::{Cli, ColorChoice, Commands, DissectOptions, dissect_file};

/// Exit status when dissection completed but found malformed structures
const EXIT_MALFORMED: u8 = 2;

fn main() -> ExitCode
{
    let Commands::Dissect(args) = Cli::parse().command;
    match args.color
    {
        | ColorChoice::Always => owo_colors::set_override(true),
        | ColorChoice::Never => owo_colors::set_override(false),
        | ColorChoice::Auto =>
        {}
    }

    let mut out = BufWriter::new(io::stdout().lock());
    let result = dissect_file(&args.file, &DissectOptions::from(&args), &mut out);

    // Finish standard output before diagnostics so both streams read in order on a terminal
    let _ = out.flush();
    let mut err = io::stderr().lock();
    match result
    {
        | Ok(report) =>
        {
            let _ = report.write_to(&mut err);
            if report.has_malformed() == true
            {
                ExitCode::from(EXIT_MALFORMED)
            }
            else
            {
                ExitCode::SUCCESS
            }
        }
        // A reader that closed the output early, such as `head`, has all the output it wants
        | Err(error) if is_broken_pipe(&error) == true => ExitCode::SUCCESS,
        | Err(error) =>
        {
            let _ = writeln!(err, "{} Error: {:?}", "✗".if_supports_color(Stream::Stderr, |text| text.red()), error);
            ExitCode::FAILURE
        }
    }
}

/// Returns true if `error` was caused by writing to a closed pipe
fn is_broken_pipe(error: &anyhow::Error) -> bool
{
    error.chain().any(|cause| cause.downcast_ref::<io::Error>().is_some_and(|io_error| io_error.kind() == ErrorKind::BrokenPipe))
}
