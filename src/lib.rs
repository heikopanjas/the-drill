//! The Drill: diagnostic dissection of ID3v2 tags and ISO Base Media File Format containers

// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]
// Test modules are excluded from coverage measurement with `#[coverage(off)]`, which needs this nightly feature.
#![cfg_attr(test, feature(coverage_attribute))]

mod bit_reader;
mod byte_reader;
mod cli;
mod completions;
mod diagnostic;
mod dissect;
mod dissection;
mod dissector_builder;
mod hexdump;
mod id3v2;
mod indented;
mod isobmff;
mod limits;
mod media_dissector;
mod mpeg_audio_dissector;
mod printable;
mod record;
#[cfg(test)] mod test_fixtures;
mod unknown_dissector;

pub use anyhow::Result;
pub use cli::{Cli, ColorChoice, Commands, CompletionsArgs, DissectArgs, DissectOptions, FormatOverride};
pub use completions::write_completions;
pub use diagnostic::{Diagnostic, DiagnosticKind, DissectReport};
pub use dissect::{dissect_file, dissect_source};
pub use dissection::Dissection;
pub use media_dissector::ReadSeek;

/// Early-return guard macro for precondition checks
///
/// Returns the given expression when the condition is false.
/// Works with any return type: `Result`, `Option`, or bare values.
#[macro_export]
macro_rules! require {
    ($cond:expr, $ret:expr) => {
        if ($cond) == false
        {
            return $ret;
        }
    };
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::cell::Cell;

    /// Returns `value` through a guard, counting how often the condition and the return expression are evaluated
    fn guarded(condition: bool, value: i32, condition_calls: &Cell<u32>, return_calls: &Cell<u32>) -> i32
    {
        require!(
            {
                condition_calls.set(condition_calls.get() + 1);
                condition
            },
            {
                return_calls.set(return_calls.get() + 1);
                -1
            }
        );
        value
    }

    #[test]
    fn test_require_evaluates_condition_once_and_return_only_on_failure()
    {
        let (condition_calls, return_calls) = (Cell::new(0), Cell::new(0));

        assert_eq!(guarded(true, 7, &condition_calls, &return_calls), 7);
        assert_eq!((condition_calls.get(), return_calls.get()), (1, 0));

        assert_eq!(guarded(false, 7, &condition_calls, &return_calls), -1);
        assert_eq!((condition_calls.get(), return_calls.get()), (2, 1));
    }

    #[test]
    fn test_require_works_with_result_and_option()
    {
        fn checked(value: u8) -> crate::Result<u8>
        {
            require!(value > 0, Err(anyhow::anyhow!("zero")));
            Ok(value)
        }

        fn first(values: &[u8]) -> Option<u8>
        {
            require!(values.is_empty() == false, None);
            Some(values[0])
        }

        assert_eq!(checked(3).unwrap(), 3);
        assert!(checked(0).is_err());
        assert_eq!(first(&[5]), Some(5));
        assert_eq!(first(&[]), None);
    }
}
