//! The Drill: diagnostic dissection of ID3v2 tags and ISO Base Media File Format containers

// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

mod byte_reader;
mod cli;
mod dissector_builder;
mod hexdump;
mod id3v2;
mod isobmff;
mod limits;
mod media_dissector;
mod unknown_dissector;

pub use anyhow::Result;
pub use cli::{Cli, Commands, DissectOptions};
pub use dissector_builder::DissectorBuilder;
pub use media_dissector::MediaDissector;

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
