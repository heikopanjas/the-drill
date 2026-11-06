//! Fuzzes ID3v2 dissection: the first input byte selects version and flags, the rest becomes the tag body

#![no_main]

use std::io::{Cursor, sink};

use libfuzzer_sys::fuzz_target;
use the_drill::{DissectOptions, Result, dissect_source};

#[path = "../../src/test_fixtures.rs"]
mod fixtures;

/// Dissects and renders `bytes` with every output section enabled, discarding the output
fn dissect(bytes: Vec<u8>) -> Result<()>
{
    dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL)?.render(&DissectOptions::ALL, &mut sink())
}

fuzz_target!(|data: &[u8]| {
    if let Some((&selector, body)) = data.split_first()
    {
        // Bit 0 selects ID3v2.3 or ID3v2.4; the high nibble becomes the tag flags
        let tag = fixtures::id3_tag(3 + (selector & 1), selector & 0xF0, body);
        let _ = dissect(tag);
    }
});
