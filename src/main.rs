// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use std::{
    io::{self, BufWriter, Write},
    process::ExitCode
};

use clap::Parser;
use owo_colors::OwoColorize;
use the_drill::{Cli, Commands, DissectOptions, dissect_file};

/// Exit status when dissection completed but found malformed structures
const EXIT_MALFORMED: u8 = 2;

fn main() -> ExitCode
{
    let Commands::Dissect(args) = Cli::parse().command;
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
        | Err(error) =>
        {
            let _ = writeln!(err, "{} Error: {:?}", "✗".red(), error);
            ExitCode::FAILURE
        }
    }
}
