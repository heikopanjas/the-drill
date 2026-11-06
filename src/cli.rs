use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "the-drill")]
#[command(about = "A versatile media file analysis tool")]
#[command(version)]
pub struct Cli
{
    #[command(subcommand)]
    pub command: Commands
}

#[derive(Subcommand)]
pub enum Commands
{
    /// Dissect and analyze media files
    Dissect(DissectArgs)
}

/// Command-line arguments of the `dissect` command
#[derive(Args, Debug, Clone, Default)]
pub struct DissectArgs
{
    /// Path to the media file to analyze
    pub file: PathBuf,

    /// Show only file header information
    #[arg(long)]
    pub header: bool,

    /// Show only data structures (ID3v2 frames, ISOBMFF boxes)
    #[arg(long)]
    pub data: bool,

    /// Show both header and data (default if no options specified)
    #[arg(long)]
    pub all: bool,

    /// Show verbose output including large technical boxes (mdat, free, stts, stsc, stsz, stco, ctts)
    #[arg(long, short)]
    pub verbose: bool,

    /// Show hexdump of frame/box data
    #[arg(long, short)]
    pub dump: bool
}

/// Options for controlling dissect output
#[derive(Debug, Clone, PartialEq)]
pub struct DissectOptions
{
    /// Show file header information
    pub show_header:  bool,
    /// Show data structures (ID3v2 frames, ISOBMFF boxes)
    pub show_data:    bool,
    /// Include technical boxes that are hidden by default
    pub show_verbose: bool,
    /// Show hexdumps of frame/box data
    pub show_dump:    bool
}

impl DissectOptions
{
    /// Options enabling every output section
    pub const ALL: Self = Self { show_header: true, show_data: true, show_verbose: true, show_dump: true };
}

impl From<&DissectArgs> for DissectOptions
{
    fn from(args: &DissectArgs) -> Self
    {
        // Without a selection, or with --all, show everything; otherwise show exactly the selected parts
        let show_everything = args.all == true || (args.header == false && args.data == false);

        DissectOptions {
            show_header:  show_everything || args.header,
            show_data:    show_everything || args.data,
            show_verbose: args.verbose,
            show_dump:    args.dump
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    /// Converts the given section selection into output options
    fn options(header: bool, data: bool, all: bool) -> (bool, bool)
    {
        let options = DissectOptions::from(&DissectArgs { header, data, all, ..DissectArgs::default() });
        (options.show_header, options.show_data)
    }

    #[test]
    fn test_section_selection_matches_documented_flags()
    {
        assert_eq!(options(false, false, false), (true, true));
        assert_eq!(options(true, false, false), (true, false));
        assert_eq!(options(false, true, false), (false, true));
        assert_eq!(options(true, true, false), (true, true));
        assert_eq!(options(true, false, true), (true, true));
        assert_eq!(options(false, false, true), (true, true));
    }

    #[test]
    fn test_verbose_and_dump_pass_through()
    {
        let options = DissectOptions::from(&DissectArgs { header: true, verbose: true, dump: true, ..DissectArgs::default() });
        assert_eq!(options, DissectOptions { show_header: true, show_data: false, show_verbose: true, show_dump: true });
    }
}
