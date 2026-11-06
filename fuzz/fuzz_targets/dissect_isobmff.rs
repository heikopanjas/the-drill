//! Fuzzes ISOBMFF dissection: the input follows a valid `ftyp` box, so detection always selects ISOBMFF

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
    let _ = dissect([fixtures::ftyp(), data.to_vec()].concat());
});
