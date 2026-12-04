use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

#[derive(Parser)]
#[command(name = "drill", bin_name = "drill")]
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
    Dissect(DissectArgs),
    /// Print a shell completion script for drill
    Completions(CompletionsArgs)
}

/// Command-line arguments of the `completions` command
#[derive(Args, Debug, Clone, Copy)]
pub struct CompletionsArgs
{
    /// Shell to complete drill commands in
    #[arg(value_enum)]
    pub shell: Shell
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

    /// Show verbose output including media data, free space and per-sample tables (sample tables, track runs, sample
    /// groups and encryption records)
    #[arg(long, short)]
    pub verbose: bool,

    /// Show hexdump of frame/box data
    #[arg(long, short)]
    pub dump: bool,

    /// Dissect as this format instead of detecting it
    #[arg(long, value_enum)]
    pub format: Option<FormatOverride>,

    /// When to color the output
    #[arg(long, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice
}

/// When output is colored
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorChoice
{
    /// Color streams that are terminals
    #[default]
    Auto,
    /// Always color
    Always,
    /// Never color
    Never
}

/// Format that `--format` selects instead of automatic detection
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatOverride
{
    /// ID3v2.3 tag
    #[value(name = "id3v2.3")]
    Id3v23,
    /// ID3v2.4 tag
    #[value(name = "id3v2.4")]
    Id3v24,
    /// ISO Base Media File Format (MP4, MOV, M4A, ...)
    Isobmff
}

/// Options for controlling dissection and its output
#[derive(Debug, Clone, PartialEq)]
pub struct DissectOptions
{
    /// Format to dissect as, instead of automatic detection
    pub format:       Option<FormatOverride>,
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
    pub const ALL: Self = Self { format: None, show_header: true, show_data: true, show_verbose: true, show_dump: true };
}

impl From<&DissectArgs> for DissectOptions
{
    fn from(args: &DissectArgs) -> Self
    {
        // Without a selection, or with --all, show everything; otherwise show exactly the selected parts
        let show_everything = args.all == true || (args.header == false && args.data == false);

        DissectOptions {
            format:       args.format,
            show_header:  show_everything || args.header,
            show_data:    show_everything || args.data,
            show_verbose: args.verbose,
            show_dump:    args.dump
        }
    }
}

#[cfg(test)]
#[coverage(off)]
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
        assert_eq!(options, DissectOptions { format: None, show_header: true, show_data: false, show_verbose: true, show_dump: true });
    }
}
