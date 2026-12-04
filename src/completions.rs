//! Shell completion scripts for the `drill` command

use std::io::Write;

use anyhow::Context;
use clap::CommandFactory;
use clap_complete::Shell;

use crate::{Cli, Result};

/// Writes the completion script of `shell` for the `drill` command to `out` and flushes it
///
/// # Errors
///
/// Returns an error if writing to or flushing `out` fails
pub fn write_completions(shell: Shell, out: &mut dyn Write) -> Result<()>
{
    let mut command = Cli::command();
    let name = command.get_name().to_owned();
    // The generators panic on write errors (fish even in `try_generate`), so the script is built in memory, where writes cannot fail
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut command, name, &mut script);
    out.write_all(&script).and_then(|()| out.flush()).with_context(|| format!("Failed to write the {} completion script", shell))
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use clap::ValueEnum;

    use super::*;
    use crate::test_fixtures::{FailingWriter, write_with_failures};

    #[test]
    fn test_every_shell_completes_commands_and_options()
    {
        for &shell in Shell::value_variants()
        {
            let script = write_with_failures(|writer| write_completions(shell, writer));
            // Long options without dashes (fish writes `-l format`) and no option values, which elvish does not complete
            for word in ["drill", "dissect", "completions", "format", "color", "verbose"]
            {
                assert!(script.contains(word) == true, "{} script lacks {}", shell, word);
            }
        }
    }

    #[test]
    fn test_write_failure_names_the_shell()
    {
        let mut writer = FailingWriter { writes_left: 0, refused: false, written: Vec::new() };
        let error = write_completions(Shell::Zsh, &mut writer).unwrap_err();
        assert_eq!(format!("{:#}", error), "Failed to write the zsh completion script: injected write failure");
    }
}
