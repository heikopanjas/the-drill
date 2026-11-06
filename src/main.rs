// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use clap::Parser;
use the_drill::{Cli, Commands, DissectOptions, Result, dissect_file};

fn main() -> Result<()>
{
    match Cli::parse().command
    {
        | Commands::Dissect(args) => dissect_file(&args.file, &DissectOptions::from(&args))
    }
}
